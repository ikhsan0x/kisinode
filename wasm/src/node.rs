use anyhow::Context;
use js_sys::{Array, Uint8Array};
use kisi_chain::{
    ChainView, Fee, Node, PoolError, Position, RecentStore, Storage, SubmitError, genesis_file,
    hex, suggested_fee, transfer, transfer_gas, unhex,
};
use kisi_core::{
    Action, Address, Amount, Transaction, TransactionBody,
    block::Block,
    crypto::Hash,
    ledger::InvalidTransaction,
    wallet::{Account, SeedPhrase},
};
use kisi_net::{DisconnectReason, Engine, Output, PeerId};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::{exactly, fail, wallet};

/// How many key changes to try when looking for the current key of an account.
const MAX_ROTATIONS: u32 = 32;

/// A node with its own copy of the state, which checks every block itself.
///
/// The page owns the connections and the disk. After each step it sends the
/// returned messages and stores [`WebNode::take_changes`] in one transaction.
/// Times are in milliseconds: `now` from a clock that never jumps, `unix` since
/// 1970.
#[wasm_bindgen]
pub struct WebNode {
    node: Node<RecentStore>,
    engine: Engine,
    address: Address,
    /// Result of the last call of `slots` and what it was made from.
    slots: Option<(SlotsInput, String)>,
}

/// Everything that `slots` depends on.
#[derive(Clone, Copy, PartialEq, Eq)]
struct SlotsInput {
    count: u32,
    current: u64,
    height: u64,
    syncing: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    network: String,
    chain_id: u64,
    height: u64,
    /// Unix time of the newest block, in seconds.
    time: u64,
    first_block: u64,
    /// Highest block that a connected node has.
    best_height: u64,
    peers: usize,
    syncing: bool,
    waiting: usize,
    /// Changes whenever `history` does.
    history_version: u64,
    slot_seconds: u64,
    max_block_len: u32,
    gas_limit: u64,
    address: String,
    balance: String,
    /// Balance minus everything that waiting transactions may take.
    available: String,
    /// Price of a transfer right now.
    transfer_fee: String,
    /// Most that can be sent at once.
    max_transfer: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BlockView {
    height: u64,
    id: String,
    time: u64,
    transactions: usize,
    mine: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BlockDetails {
    height: u64,
    id: String,
    time: u64,
    parent: String,
    state_root: String,
    proposer: String,
    bytes: usize,
    gas_used: u64,
    base_fee: String,
    transactions: Vec<TransactionView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TransactionView {
    id: String,
    /// Missing while the transaction waits for a block.
    height: Option<u64>,
    time: Option<u64>,
    /// `transfer`, `create` or `rotate_key`.
    kind: &'static str,
    from: String,
    to: Option<String>,
    value: String,
    fee: Option<String>,
}

#[derive(Serialize)]
struct AccountView {
    address: String,
    balance: String,
    nonce: u64,
}

#[wasm_bindgen]
impl WebNode {
    /// Continues from stored entries, given as an array of `[key, value]`. Fails
    /// with `damaged` if they are unusable, and the page has to start over.
    /// Needs 16 random bytes.
    #[wasm_bindgen(constructor)]
    pub fn new(
        genesis: &str,
        address: &str,
        entries: Vec<Array>,
        random: &[u8],
    ) -> Result<Self, JsError> {
        let genesis = genesis_file::parse(genesis).map_err(|_| fail("bad_genesis"))?;
        let address = wallet::parse_address(address)?;
        let bytes = |value: JsValue| Uint8Array::from(value).to_vec();
        let entries = entries
            .into_iter()
            .map(|entry| (bytes(entry.get(0)), bytes(entry.get(1))));
        let store = RecentStore::load(address, RecentStore::MAX_BLOCKS, entries);
        let mut node = Node::with_store(genesis, store).map_err(|_| fail("damaged"))?;
        for tx in node.store().kept_waiting().map_err(storage_error)? {
            let id = tx.body.id();
            match node.submit(tx) {
                Ok(_) | Err(SubmitError::Invalid(InvalidTransaction::NonceTooHigh { .. })) => {}
                Err(SubmitError::Storage(error)) => return Err(storage_error(error)),
                // Replaced, or included while this node was not looking
                Err(_) => node.store_mut().drop_waiting(&id),
            }
        }
        let engine = Engine::new(exactly(random)?, &ChainView::at(&mut node, 0));
        Ok(Self {
            node,
            engine,
            address,
            slots: None,
        })
    }

    /// Everything to write since the last call, as an array of `[key, value]`. A
    /// missing value deletes the key.
    #[wasm_bindgen(js_name = takeChanges)]
    pub fn take_changes(&mut self) -> Array {
        let changes = self.node.store_mut().take_changes();
        let entries = changes.into_iter().map(|(key, value)| {
            let value = value.map_or(JsValue::UNDEFINED, |value| bytes_to_js(&value));
            Array::of2(&bytes_to_js(&key), &value)
        });
        entries.collect()
    }

    /// The following four return what to do as an array of `[peer, message]`. If
    /// the message is a string, the peer has to be disconnected for that reason.
    pub fn connected(
        &mut self,
        peer: u32,
        outgoing: bool,
        now: f64,
        unix: f64,
    ) -> Result<Array, JsError> {
        self.step(unix, |engine, chain| {
            engine.connected(peer.into(), outgoing, chain, now as u64)
        })
    }

    pub fn received(
        &mut self,
        peer: u32,
        message: &[u8],
        now: f64,
        unix: f64,
    ) -> Result<Array, JsError> {
        self.step(unix, |engine, chain| {
            engine.received(peer.into(), message, chain, now as u64)
        })
    }

    pub fn disconnected(&mut self, peer: u32, now: f64, unix: f64) -> Result<Array, JsError> {
        self.step(unix, |engine, chain| {
            engine.disconnected(peer.into(), chain, now as u64)
        })
    }

    pub fn tick(&mut self, now: f64, unix: f64) -> Result<Array, JsError> {
        self.step(unix, |engine, chain| engine.tick(chain, now as u64))
    }

    /// Signs and queues a transfer, and returns its id. The next step spreads it.
    /// Opening the vault takes about a second. Needs 32 random bytes.
    pub fn send(
        &mut self,
        vault: &[u8],
        password: String,
        to: &str,
        amount: &str,
        random: &[u8],
    ) -> Result<String, JsError> {
        let to = wallet::parse_address(to)?;
        let value: Amount = amount.parse().map_err(|_| fail("bad_amount"))?;
        let random = exactly(random)?;
        // Before the slow part, so that a hopeless attempt fails at once
        let pending = self.pending()?;
        let phrase = wallet::open(vault, password)?;
        let account = self.account_with(&phrase, pending.key.as_ref())?;
        let position = Position {
            chain_id: self.node.genesis().chain_id,
            nonce: pending.next_nonce,
            first: pending.key.is_none(),
        };
        let rules = &self.node.genesis().rules;
        let tx = transfer(&account, position, rules, (to, value), self.fee()?, &random);
        let id = self.node.submit(tx.clone()).map_err(submit_error)?;
        self.node.store_mut().keep_waiting(&tx);
        Ok(hex(&id))
    }

    pub fn status(&self) -> Result<String, JsError> {
        let node = &self.node;
        let genesis = node.genesis();
        let tip = node.tip();
        let pending = self.pending()?;
        let balance = node.account(self.address).map_err(storage_error)?.balance;
        let available = balance.checked_sub(pending.reserved).unwrap_or_default();
        let gas = transfer_gas(&genesis.rules, pending.key.is_none());
        let Fee { max, tip: extra } = self.fee()?;
        let price = node.base_fee().checked_add(extra).unwrap_or(max);
        let highest_fee = max.checked_mul(gas).unwrap_or(Amount::TOTAL_SUPPLY);
        json(&Status {
            network: hex(&genesis.hash()),
            chain_id: genesis.chain_id,
            height: tip.height,
            time: genesis.slot_time(tip.slot),
            first_block: node.store().first_block().map_err(storage_error)?,
            best_height: self.engine.best_height().max(tip.height),
            peers: self.engine.peer_count(),
            syncing: self.is_syncing(),
            waiting: node.waiting(),
            history_version: node.store().own_version(),
            slot_seconds: genesis.rules.slot_seconds,
            max_block_len: genesis.rules.max_block_len,
            gas_limit: genesis.rules.gas_limit,
            address: self.address.to_string(),
            balance: balance.to_string(),
            available: available.to_string(),
            transfer_fee: price.checked_mul(gas).unwrap_or(highest_fee).to_string(),
            max_transfer: available
                .checked_sub(highest_fee)
                .unwrap_or_default()
                .to_string(),
        })
    }

    /// One letter per slot up to now: `b` for a block, `m` for a block with a
    /// transaction of the user, `-` for an empty slot, `?` for one that this node
    /// has not reached yet.
    pub fn slots(&mut self, count: u32, unix: f64) -> Result<String, JsError> {
        let genesis = self.node.genesis();
        let input = SlotsInput {
            count,
            current: genesis.slot_at((unix / 1_000.0) as u64).unwrap_or(0),
            height: self.node.tip().height,
            syncing: self.is_syncing(),
        };
        // Reads whole blocks, while the page asks several times per second
        if let Some((_, slots)) = self.slots.as_ref().filter(|(last, _)| *last == input) {
            return Ok(slots.clone());
        }
        let slots = self.read_slots(input)?;
        self.slots = Some((input, slots.clone()));
        Ok(slots)
    }

    /// Blocks below `before`, newest first. Only those still on this device.
    pub fn blocks(&self, before: f64, limit: usize) -> Result<String, JsError> {
        let newest = self
            .node
            .tip()
            .height
            .min((before as u64).saturating_sub(1));
        let blocks = (1..=newest).rev().take(limit);
        let blocks = blocks.map_while(|height| self.node.store().block(height).transpose());
        let blocks = blocks.map(|block| {
            block.map(|block| BlockView {
                height: block.header.height,
                id: hex(&block.header.id()),
                time: self.node.genesis().slot_time(block.header.slot),
                transactions: block.transactions.len(),
                mine: self.is_mine(&block),
            })
        });
        json(
            &blocks
                .collect::<Result<Vec<_>, _>>()
                .map_err(storage_error)?,
        )
    }

    /// `null` if the block is unknown or no longer on this device.
    pub fn block(&self, height: f64) -> Result<String, JsError> {
        let block = self.node.store().block(height as u64);
        let block = block.map_err(storage_error)?;
        json(&block.map(|block| {
            let header = &block.header;
            BlockDetails {
                height: header.height,
                id: hex(&header.id()),
                time: self.node.genesis().slot_time(header.slot),
                parent: hex(&header.parent),
                state_root: hex(&header.state_root),
                proposer: header.proposer.to_string(),
                bytes: borsh_len(&block),
                gas_used: header.gas_used,
                base_fee: header.base_fee.to_string(),
                transactions: self.transactions_of(&block),
            }
        }))
    }

    /// Transactions of the user, newest first. Waiting ones come at the top.
    pub fn history(&self) -> Result<String, JsError> {
        let node = &self.node;
        let kept = node.store().kept_waiting().map_err(storage_error)?;
        let waiting = kept.iter().rev().map(|tx| &tx.body);
        let waiting = waiting.filter(|body| node.waiting_transaction(&body.id()).is_some());
        let own = node.store().own_transactions().map_err(storage_error)?;
        let included = own.iter().map(|own| {
            let fee = own.fee(&node.genesis().rules);
            let time = node.genesis().slot_time(own.slot);
            describe(&own.body, Some((own.height, time)), fee)
        });
        let waiting = waiting.map(|body| describe(body, None, None));
        json(&waiting.chain(included).collect::<Vec<_>>())
    }

    /// A transaction in a block that is still on this device, or one of the
    /// user. `null` if there is none.
    pub fn transaction(&self, id: &str) -> Result<String, JsError> {
        let Some(id) = unhex::<32>(id) else {
            return json(&None::<TransactionView>);
        };
        json(&self.find_transaction(&id).map_err(storage_error)?)
    }

    pub fn account(&self, address: &str) -> Result<String, JsError> {
        let address = wallet::parse_address(address)?;
        let account = self.node.account(address).map_err(storage_error)?;
        json(&AccountView {
            address: address.to_string(),
            balance: account.balance.to_string(),
            nonce: account.nonce,
        })
    }
}

impl WebNode {
    fn step(
        &mut self,
        unix: f64,
        action: impl FnOnce(&mut Engine, &mut ChainView<'_, RecentStore>) -> anyhow::Result<Vec<Output>>,
    ) -> Result<Array, JsError> {
        let mut chain = ChainView::at(&mut self.node, (unix / 1_000.0) as u64);
        let output = action(&mut self.engine, &mut chain).map_err(storage_error)?;
        Ok(output.into_iter().map(output_to_js).collect())
    }

    fn read_slots(&self, input: SlotsInput) -> Result<String, JsError> {
        let SlotsInput { count, current, .. } = input;
        let first = (current + 1).saturating_sub(count.into());
        let unknown = if input.syncing {
            self.node.tip().slot + 1
        } else {
            u64::MAX
        };
        let empty = |slot| if slot >= unknown { b'?' } else { b'-' };
        let mut letters: Vec<u8> = (first..=current).map(empty).collect();
        let mut height = input.height;
        while let Some(block) = self.node.store().block(height).map_err(storage_error)? {
            // A block may be one slot ahead of this device's clock
            let slot = block.header.slot.min(current);
            let Some(index) = slot.checked_sub(first) else {
                break;
            };
            let mine = self.is_mine(&block);
            letters[index as usize] = if mine { b'm' } else { b'b' };
            height -= 1;
        }
        Ok(String::from_utf8(letters).expect("only ASCII letters"))
    }

    fn is_syncing(&self) -> bool {
        self.engine.best_height() > self.node.tip().height
    }

    fn pending(&self) -> Result<kisi_chain::Pending, JsError> {
        self.node.pending(self.address).map_err(storage_error)
    }

    fn fee(&self) -> Result<Fee, JsError> {
        suggested_fee(self.node.base_fee()).ok_or_else(|| fail("fee_too_high"))
    }

    /// The user's account with the key that the ledger expects.
    fn account_with(
        &self,
        phrase: &SeedPhrase,
        key: Option<&kisi_core::crypto::PublicKey>,
    ) -> Result<Account, JsError> {
        let mut accounts = (0..=MAX_ROTATIONS).map(|n| Account::new(phrase, 0, n));
        accounts
            .find(|account| key.is_none_or(|key| account.public_key() == *key))
            .filter(|account| account.address() == self.address)
            .ok_or_else(|| fail("other_wallet"))
    }

    fn is_mine(&self, block: &Block) -> bool {
        let mut bodies = block.transactions.iter().map(|tx| &tx.body);
        bodies.any(|body| body.sender == self.address || receiver(body) == Some(self.address))
    }

    fn transactions_of(&self, block: &Block) -> Vec<TransactionView> {
        let place = (
            block.header.height,
            self.node.genesis().slot_time(block.header.slot),
        );
        let transactions = block.transactions.iter();
        transactions
            .map(|tx| describe(&tx.body, Some(place), None))
            .collect()
    }

    fn find_transaction(&self, id: &Hash) -> anyhow::Result<Option<TransactionView>> {
        let genesis = self.node.genesis();
        let own = self.node.store().own_transactions()?;
        if let Some(own) = own.iter().find(|own| own.body.id() == *id) {
            let place = (own.height, genesis.slot_time(own.slot));
            return Ok(Some(describe(
                &own.body,
                Some(place),
                own.fee(&genesis.rules),
            )));
        }
        if let Some(tx) = self.node.waiting_transaction(id) {
            return Ok(Some(describe(&tx.body, None, None)));
        }
        for height in (1..=self.node.tip().height).rev() {
            let Some(block) = self.node.store().block(height)? else {
                break;
            };
            let position = block.transactions.iter().position(|tx| tx.body.id() == *id);
            if let Some(position) = position {
                let mut transactions = self.transactions_of(&block);
                return Ok(Some(transactions.swap_remove(position)));
            }
        }
        Ok(None)
    }
}

fn receiver(body: &TransactionBody) -> Option<Address> {
    match &body.action {
        Action::Call { to, .. } => Some(*to),
        Action::Create { .. } | Action::RotateKey { .. } => None,
    }
}

/// `place` is the height of the block and its time.
fn describe(
    body: &TransactionBody,
    place: Option<(u64, u64)>,
    fee: Option<Amount>,
) -> TransactionView {
    TransactionView {
        id: hex(&body.id()),
        height: place.map(|(height, _)| height),
        time: place.map(|(_, time)| time),
        kind: match &body.action {
            Action::Call { .. } => "transfer",
            Action::Create { .. } => "create",
            Action::RotateKey { .. } => "rotate_key",
        },
        from: body.sender.to_string(),
        to: receiver(body).map(|to| to.to_string()),
        value: body.action.value().to_string(),
        fee: fee.map(|fee| fee.to_string()),
    }
}

fn borsh_len(block: &Block) -> usize {
    let transactions = block.transactions.iter().map(Transaction::encode);
    kisi_core::block::BLOCK_OVERHEAD + transactions.map(|bytes| bytes.len()).sum::<usize>()
}

fn output_to_js(output: Output) -> Array {
    let peer = |id: PeerId| JsValue::from(id as u32);
    match output {
        Output::Send(id, message) => Array::of2(&peer(id), &bytes_to_js(&message.encode())),
        Output::Disconnect(id, reason) => {
            let reason = match reason {
                DisconnectReason::OtherNetwork => "other_network",
                DisconnectReason::OtherVersion => "other_version",
                DisconnectReason::Duplicate => "duplicate",
                DisconnectReason::Timeout => "timeout",
                DisconnectReason::OtherBranch => "other_branch",
                DisconnectReason::Misbehaved(_) => "misbehaved",
            };
            Array::of2(&peer(id), &reason.into())
        }
    }
}

fn bytes_to_js(bytes: &[u8]) -> JsValue {
    Uint8Array::from(bytes).into()
}

fn json(value: &impl Serialize) -> Result<String, JsError> {
    let text = serde_json::to_string(value).context("not representable as JSON");
    text.map_err(storage_error)
}

/// The node cannot go on after this.
fn storage_error(_: anyhow::Error) -> JsError {
    fail("damaged")
}

fn submit_error(error: SubmitError) -> JsError {
    use InvalidTransaction as Invalid;
    fail(match error {
        SubmitError::Invalid(Invalid::InsufficientBalance) => "insufficient_balance",
        SubmitError::Invalid(Invalid::FeeTooLow) => "fee_too_low",
        SubmitError::Pool(PoolError::TooManyFromSender) => "too_many_waiting",
        SubmitError::Pool(PoolError::Full) => "pool_full",
        SubmitError::Storage(error) => return storage_error(error),
        SubmitError::Invalid(_) | SubmitError::Pool(_) | SubmitError::TooLargeForBlock => {
            "rejected"
        }
    })
}
