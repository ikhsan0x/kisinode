//! Local HTTP API for wallets and the explorer. Amounts are strings in KISI.

use std::sync::{Arc, Mutex, MutexGuard};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use kisi_core::{
    Action, Address, MAX_TRANSACTION_LEN, Transaction, TransactionBody, block::Header,
    crypto::Hash, ledger::InvalidTransaction,
};
use serde::{Deserialize, Serialize};

use crate::{Explain, Node, SubmitError, hex, unhex};

/// A node shared between the API and the block producer.
#[derive(Clone)]
pub struct SharedNode(Arc<Mutex<Node>>);

impl SharedNode {
    pub fn new(node: Node) -> Self {
        Self(Arc::new(Mutex::new(node)))
    }

    /// Waits for exclusive access. Do not hold it across an `await`.
    pub fn lock(&self) -> MutexGuard<'_, Node> {
        // A panic while locked may have left the chain half updated in memory.
        // Going on could produce invalid blocks, so stop instead
        self.0.lock().expect("the node crashed in another thread")
    }

    /// Runs `work` where it may block, since storage and signatures are slow.
    async fn run<T: Send + 'static>(
        self,
        work: impl FnOnce(&mut Node) -> Result<T, ApiError> + Send + 'static,
    ) -> Result<Json<T>, ApiError> {
        tokio::task::spawn_blocking(move || work(&mut self.lock()))
            .await
            .map_err(|_| ApiError::internal())?
            .map(Json)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Status {
    pub chain_id: u64,
    pub genesis: String,
    pub height: u64,
    pub slot: u64,
    pub block: String,
    pub state_root: String,
    /// Lowest base fee the next block can have, in KISI per gas.
    pub base_fee: String,
    pub gas_per_byte: u64,
    pub waiting_transactions: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AccountInfo {
    pub address: String,
    pub balance: String,
    pub nonce: u64,
    /// Nonce for the next transaction, after the ones that still wait.
    pub next_nonce: u64,
    /// Whether the next transaction has to include the public key.
    pub needs_public_key: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BlockInfo {
    pub id: String,
    pub height: u64,
    pub slot: u64,
    /// Unix time in seconds.
    pub time: u64,
    pub parent: String,
    pub state_root: String,
    pub proposer: String,
    pub gas_used: u64,
    pub base_fee: String,
    pub transactions: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TransactionInfo {
    pub id: String,
    /// Height of the block, or `None` while the transaction still waits.
    pub height: Option<u64>,
    /// Missing while the transaction still waits.
    pub details: Option<TransactionDetails>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TransactionDetails {
    pub from: String,
    pub nonce: u64,
    pub kind: String,
    pub to: Option<String>,
    pub value: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Submitted {
    pub id: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ApiError {
    #[serde(skip)]
    status: StatusCode,
    pub message: String,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    fn not_found(message: &str) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
    }

    fn internal() -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Kesalahan di dalam node.",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self)).into_response()
    }
}

/// Storage errors. The cause goes to the log of the node, not to the client.
impl From<anyhow::Error> for ApiError {
    fn from(error: anyhow::Error) -> Self {
        eprintln!("storage error: {error:?}");
        Self::internal()
    }
}

impl From<SubmitError> for ApiError {
    fn from(error: SubmitError) -> Self {
        match error {
            SubmitError::Storage(error) => error.into(),
            error => Self::new(StatusCode::UNPROCESSABLE_ENTITY, error.explain()),
        }
    }
}

pub fn router(node: SharedNode) -> Router {
    Router::new()
        .route("/status", get(status))
        .route("/accounts/{address}", get(account))
        .route("/blocks/{height}", get(block))
        .route("/transactions/{id}", get(transaction))
        .route("/transactions", post(submit))
        .layer(DefaultBodyLimit::max(MAX_TRANSACTION_LEN))
        .with_state(node)
}

type Reply<T> = Result<Json<T>, ApiError>;

async fn status(State(node): State<SharedNode>) -> Reply<Status> {
    node.run(|node| {
        let tip = node.tip();
        Ok(Status {
            chain_id: node.genesis().chain_id,
            genesis: hex(&node.genesis().hash()),
            height: tip.height,
            slot: tip.slot,
            block: hex(&tip.id()),
            state_root: hex(&tip.state_root),
            base_fee: node.base_fee().to_string(),
            gas_per_byte: node.genesis().rules.gas_per_byte,
            waiting_transactions: node.waiting(),
        })
    })
    .await
}

async fn account(
    State(node): State<SharedNode>,
    Path(address): Path<String>,
) -> Reply<AccountInfo> {
    let address: Address = address.parse().map_err(|error: kisi_core::AddressError| {
        ApiError::new(StatusCode::BAD_REQUEST, error.explain())
    })?;
    node.run(move |node| {
        let account = node.account(address)?;
        let pending = node.pending(address)?;
        Ok(AccountInfo {
            address: address.to_string(),
            balance: account.balance.to_string(),
            nonce: account.nonce,
            next_nonce: pending.next_nonce,
            needs_public_key: pending.key.is_none(),
        })
    })
    .await
}

async fn block(State(node): State<SharedNode>, Path(height): Path<String>) -> Reply<BlockInfo> {
    node.run(move |node| {
        let header: Option<Header> = match height.as_str() {
            "latest" => Some(node.tip().clone()),
            // Anything that is not a number, or too large for one, does not exist
            text => match text.parse::<u64>() {
                Ok(height) if height <= node.tip().height => node.store().header(height)?,
                _ => None,
            },
        };
        let header = header.ok_or_else(|| ApiError::not_found("Blok tidak ditemukan."))?;
        let ids = node.store().transaction_ids(header.height)?;
        Ok(BlockInfo {
            id: hex(&header.id()),
            height: header.height,
            slot: header.slot,
            time: node.genesis().slot_time(header.slot),
            parent: hex(&header.parent),
            state_root: hex(&header.state_root),
            proposer: header.proposer.to_string(),
            gas_used: header.gas_used,
            base_fee: header.base_fee.to_string(),
            transactions: ids.iter().map(|id| hex(id)).collect(),
        })
    })
    .await
}

async fn transaction(
    State(node): State<SharedNode>,
    Path(id): Path<String>,
) -> Reply<TransactionInfo> {
    node.run(move |node| {
        let not_found = || ApiError::not_found("Transaksi tidak ditemukan.");
        let hash: Hash = unhex(&id).ok_or_else(not_found)?;
        let (height, details) = match node.store().transaction(&hash)? {
            Some(included) => (Some(included.height), Some(details(&included.body))),
            None if node.is_waiting(&hash) => (None, None),
            None => return Err(not_found()),
        };
        Ok(TransactionInfo {
            id: hex(&hash),
            height,
            details,
        })
    })
    .await
}

fn details(body: &TransactionBody) -> TransactionDetails {
    let (kind, to) = match &body.action {
        Action::Call { to, .. } => ("transfer", Some(to.to_string())),
        Action::Create { .. } => ("create", None),
        Action::RotateKey { .. } => ("rotate_key", None),
    };
    TransactionDetails {
        from: body.sender.to_string(),
        nonce: body.nonce,
        kind: kind.into(),
        to,
        value: body.action.value().to_string(),
    }
}

/// Takes the encoded transaction as the raw request body.
async fn submit(State(node): State<SharedNode>, bytes: Bytes) -> Reply<Submitted> {
    node.run(move |node| {
        let tx = Transaction::decode(&bytes)
            .map_err(InvalidTransaction::from)
            .map_err(SubmitError::from)?;
        let id = node.submit(tx)?;
        Ok(Submitted { id: hex(&id) })
    })
    .await
}
