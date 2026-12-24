//! JSON-RPC in the format of Ethereum nodes, so that its tools can read this chain.
//!
//! Transactions in the format of Ethereum are refused, because their signatures
//! are not safe from quantum computers. `kisi_sendTransaction` takes the native
//! ones instead. Messages are in English like those of all other nodes, since some
//! tools look for certain words in them.

mod limit;
mod methods;
mod views;

use std::{
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::Instant,
};

use anyhow::Result;
use axum::{
    Json, Router,
    body::Bytes,
    extract::{ConnectInfo, DefaultBodyLimit, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::Semaphore};

use crate::{SharedNode, network::address_in};
use limit::Limiter;

/// Room for a batch, or for the largest transaction as hexadecimal text.
const MAX_REQUEST_LEN: usize = 512 * 1024;
/// ethers sends up to this many at once.
const MAX_BATCH: usize = 100;
/// Requests of all visitors that may wait for the node at the same time.
const MAX_WAITING: usize = 32;

const PARSE_ERROR: i64 = -32_700;
const INVALID_REQUEST: i64 = -32_600;
const UNKNOWN_METHOD: i64 = -32_601;
const INVALID_PARAMS: i64 = -32_602;
const INTERNAL_ERROR: i64 = -32_603;
const SERVER_ERROR: i64 = -32_000;
const LIMIT_EXCEEDED: i64 = -32_005;
/// What geth answers if a contract refuses a call.
const REVERTED: i64 = 3;

#[derive(Debug)]
struct RpcError {
    code: i64,
    message: String,
    data: Option<Value>,
}

impl RpcError {
    fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
}

/// Storage errors. The cause goes to the log of the node, not to the client.
impl From<anyhow::Error> for RpcError {
    fn from(error: anyhow::Error) -> Self {
        eprintln!("storage error: {error:?}");
        Self::new(INTERNAL_ERROR, "internal error")
    }
}

#[derive(Clone)]
struct Server {
    node: SharedNode,
    /// Only for visitors from the internet.
    guard: Option<Arc<Guard>>,
}

struct Guard {
    limiter: Mutex<Limiter>,
    waiting: Semaphore,
    started: Instant,
    proxy_header: Option<HeaderName>,
}

/// For programs on the same machine, without any limits. Websites cannot read the
/// answers.
pub fn local_router(node: SharedNode) -> Router {
    Router::new()
        .route("/rpc", get(greet).post(answer_local))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_LEN))
        .with_state(Server { node, guard: None })
}

/// Answers everybody, websites included, until the listener fails. If a proxy names
/// the real address of its visitors, it does so in `proxy_header`.
pub async fn serve_public(
    node: SharedNode,
    listener: TcpListener,
    proxy_header: Option<HeaderName>,
) -> Result<()> {
    let guard = Guard {
        limiter: Mutex::new(Limiter::default()),
        waiting: Semaphore::new(MAX_WAITING),
        started: Instant::now(),
        proxy_header,
    };
    let server = Server {
        node,
        guard: Some(Arc::new(guard)),
    };
    let router = Router::new()
        .route("/", get(greet).post(answer_visitor).options(preflight))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_LEN))
        .with_state(server);
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    Ok(axum::serve(listener, service).await?)
}

async fn greet() -> &'static str {
    "Kisinode JSON-RPC. Kirim permintaan dengan POST. Petunjuk: https://github.com/ikhsan0x/kisinode\n"
}

async fn answer_local(State(server): State<Server>, body: Bytes) -> Response {
    let reply = tokio::task::spawn_blocking(move || answer(&server.node, &body, || Ok(()))).await;
    match reply {
        Ok(reply) => Json(reply).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Lets websites use this node.
fn allow_websites(mut response: Response) -> Response {
    let any = HeaderValue::from_static("*");
    let headers = response.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, any);
    response
}

async fn preflight() -> Response {
    let headers = [
        (header::ACCESS_CONTROL_ALLOW_METHODS, "POST, GET, OPTIONS"),
        (header::ACCESS_CONTROL_ALLOW_HEADERS, "*"),
        (header::ACCESS_CONTROL_MAX_AGE, "86400"),
    ];
    allow_websites((StatusCode::NO_CONTENT, headers).into_response())
}

async fn answer_visitor(
    State(server): State<Server>,
    ConnectInfo(address): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(guard) = server.guard else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let named = guard.proxy_header.as_ref();
    let visitor = match named {
        Some(name) => address_in(&headers, name).unwrap_or(address.ip()),
        None => address.ip(),
    };
    let too_much = |message: &str| {
        let reply = failure(&Value::Null, RpcError::new(LIMIT_EXCEEDED, message));
        allow_websites((StatusCode::TOO_MANY_REQUESTS, Json(reply)).into_response())
    };
    let Ok(_place) = guard.waiting.try_acquire() else {
        return too_much("the node is busy, try again later");
    };
    if !guard.may_ask(visitor) {
        return too_much("rate limit exceeded, try again later");
    }
    let (node, guard) = (server.node, guard.clone());
    let reply = tokio::task::spawn_blocking(move || {
        let mut before = Instant::now();
        // Called before every request of a batch, and pays for the one before it
        let pay = || {
            let spent = before.elapsed();
            before = Instant::now();
            guard.charge(visitor, spent);
            if guard.may_ask(visitor) {
                Ok(())
            } else {
                let message = "rate limit exceeded, try again later";
                Err(RpcError::new(LIMIT_EXCEEDED, message))
            }
        };
        let reply = answer(&node, &body, pay);
        guard.charge(visitor, before.elapsed());
        reply
    });
    match reply.await {
        Ok(reply) => allow_websites(Json(reply).into_response()),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

impl Guard {
    fn may_ask(&self, visitor: IpAddr) -> bool {
        self.limiter().may_ask(visitor, self.started.elapsed())
    }

    fn charge(&self, visitor: IpAddr, spent: std::time::Duration) {
        let now = self.started.elapsed();
        self.limiter().charge(visitor, spent, now);
    }

    fn limiter(&self) -> std::sync::MutexGuard<'_, Limiter> {
        self.limiter.lock().expect("the limiter does not panic")
    }
}

/// Answers one request or a batch. `may_go_on` decides before each request.
fn answer(
    node: &SharedNode,
    body: &[u8],
    mut may_go_on: impl FnMut() -> Result<(), RpcError>,
) -> Value {
    let Ok(request) = serde_json::from_slice(body) else {
        let error = RpcError::new(PARSE_ERROR, "the request is not JSON");
        return failure(&Value::Null, error);
    };
    let mut one = |request: &Value| {
        let id = &request["id"];
        let result = may_go_on().and_then(|()| {
            let method = request["method"].as_str();
            let method = method.ok_or(RpcError::new(INVALID_REQUEST, "the method is missing"))?;
            methods::call(node, method, &request["params"])
        });
        match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(error) => failure(id, error),
        }
    };
    match &request {
        Value::Array(batch) if batch.is_empty() || batch.len() > MAX_BATCH => {
            let message = format!("a batch must have 1 to {MAX_BATCH} requests");
            failure(&Value::Null, RpcError::new(INVALID_REQUEST, message))
        }
        Value::Array(batch) => batch.iter().map(one).collect(),
        request => one(request),
    }
}

fn failure(id: &Value, error: RpcError) -> Value {
    let mut details = json!({"code": error.code, "message": error.message});
    if let Some(data) = error.data {
        details["data"] = data;
    }
    json!({"jsonrpc": "2.0", "id": id, "error": details})
}
