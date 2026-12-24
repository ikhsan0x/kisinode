use anyhow::Context;
use js_sys::{Array, Uint8Array};
use kisi_chain::{
    ChainView, Fee, Node, OwnTransaction, PoolError, Position, RecentStore, Storage, SubmitError,
    explorer::{BlockSummary, Explorer, gas_price, paid_fee, receiver, signers},
    genesis_file, hex, suggested_fee, transfer, transfer_gas, unhex,
};
use kisi_core::{
    Action, Address, Amount, ChainSpec, Rules, Transaction, TransactionBody,
    block::Block,
    crypto::{Hash, PublicKey, Signature},
    ledger::{InvalidTransaction, intrinsic_gas, split_fees},
    wallet::{Account, SeedPhrase},
};
use kisi_net::{BATCH, DisconnectReason, Engine, Output, PeerId};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::{exactly, fail, wallet};

/// A validator that neither built nor signed any of this many blocks is probably
/// offline. One of four that works misses them all in one of 300 cases, even if
/// its signatures always come too late.
const MISSING_AFTER: u64 = 20;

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
    explorer: Explorer,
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
    /// Peer and milliseconds until it answers.
    latencies: Vec<(PeerId, u64)>,
    syncing: bool,
    /// Whether the network follows rules that this version of the site does not
    /// know. It has to be loaded again then.
    outdated: bool,
    waiting: usize,
    /// Changes whenever `history` does.
    history_version: u64,
    /// Unix time of slot 0, in seconds.
    start_time: u64,
    slot_seconds: u64,
    max_block_len: u32,
    gas_limit: u64,
    /// Share of the fees that does not go to the proposer.
    community_percent: u8,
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
    proposer: String,
    bytes: usize,
    gas_used: u64,
    base_fee: String,
    /// Everything that the senders paid on top of the values.
    fees: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BlockDetails {
    height: u64,
    id: String,
    slot: u64,
    time: u64,
    parent: String,
    state_root: String,
    transactions_root: String,
    witness_root: String,
    /// Fingerprint of the list of validators.
    validators_root: String,
    /// Version of the rules.
    version: u32,
    proposer: String,
    /// Validators whose signatures arrived with the block, and how many decided.
    /// Nobody if this node learned from a later block that this one is final.
    signers: Vec<String>,
    validators: usize,
    /// The block whose signatures prove this one, usually itself.
    proven_by: u64,
    bytes: usize,
    gas_used: u64,
    base_fee: String,
    fees: String,
    /// Parts of the fees.
    proposer_fees: String,
    community_fees: String,
    /// Sum of what the transactions have moved.
    value: String,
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
    nonce: u64,
    /// Both are only known once the transaction is in a block.
    fee: Option<String>,
    gas_price: Option<String>,
}

/// Everything that is known about one transaction.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TransactionDetails {
    #[serde(flatten)]
    view: TransactionView,
    chain_id: u64,
    /// Encoded size.
    bytes: usize,
    gas_used: u64,
    gas_limit: u64,
    max_fee: String,
    max_tip: String,
    /// Of the block, like the next two.
    base_fee: Option<String>,
    slot: Option<u64>,
    /// Place in the block, counted from 1, and the number of transactions there.
    position: Option<(usize, usize)>,
    /// Missing if the block is no longer on this device.
    signature: Option<String>,
    /// Only the first transaction of an account brings its key.
    public_key: Option<String>,
}

#[derive(Serialize)]
struct AccountView {
    address: String,
    balance: String,
    nonce: u64,
    /// `validator`, `community` for the pool that gets a share of all fees, or
    /// nothing.
    role: Option<&'static str>,
}

/// See `kisi_chain::explorer::Activity`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ActivityView {
    transactions: usize,
    window: u64,
    peak: usize,
    median_gas_price: String,
    minutes: Vec<usize>,
    validators: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ValidatorView {
    address: String,
    blocks: usize,
    transactions: usize,
    earned: String,
    /// Height and Unix time of its newest block.
    newest: Option<(u64, u64)>,
    /// The same for the newest block that it built or signed.
    last_seen: Option<(u64, u64)>,
    /// Whether it had a chance to appear since then, and did not.
    missing: bool,
    /// Whether the current slot is its turn.
    turn: bool,
}

/// Where a transaction was included.
#[derive(Clone, Copy)]
struct Place {
    height: u64,
    slot: u64,
    base_fee: Amount,
    /// Encoded size of the transaction.
    len: usize,
}

#[wasm_bindgen]
impl WebNode {
    /// Continues from stored entries, given as an array of `[key, value]`. Fails
    /// with `damaged` if they are unusable, and the page has to start over.
    /// `genesis` and `upgrades` are the parts of `network.json` with these names.
    /// Needs 16 random bytes.
    #[wasm_bindgen(constructor)]
    pub fn new(
        genesis: &str,
        upgrades: &str,
        address: &str,
        entries: Vec<Array>,
        random: &[u8],
    ) -> Result<Self, JsError> {
        let spec = genesis_file::parse(genesis)
            .and_then(|genesis| {
                Ok(ChainSpec::new(
                    genesis,
                    genesis_file::parse_upgrades(upgrades)?,
                )?)
            })
            .map_err(|_| fail("bad_genesis"))?;
        let address = wallet::parse_address(address)?;
        let bytes = |value: JsValue| Uint8Array::from(value).to_vec();
        let entries = entries
            .into_iter()
            .map(|entry| (bytes(entry.get(0)), bytes(entry.get(1))));
        let store = RecentStore::load(address, RecentStore::MAX_BLOCKS, entries);
        let mut node = Node::with_store(spec, store).map_err(|_| fail("damaged"))?;
        for tx in node.store().kept_waiting().map_err(storage_error)? {
            let id = tx.body.id();
            match node.submit(tx) {
                Ok(_) | Err(SubmitError::Invalid(InvalidTransaction::NonceTooHigh { .. })) => {}
                Err(SubmitError::Storage(error)) => return Err(storage_error(error)),
                // Replaced, or included while this node was not looking
                Err(_) => node.store_mut().drop_waiting(&id),
            }
        }
        let engine = Engine::new(exactly(random)?, false, &ChainView::at(&mut node, 0));
        Ok(Self {
            node,
            engine,
            explorer: Explorer::default(),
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
        let rules = self.next_rules();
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
        let rules = self.next_rules();
        let gas = transfer_gas(rules, pending.key.is_none());
        let Fee { max, tip: extra } = self.fee()?;
        let price = node.base_fee().checked_add(extra).unwrap_or(max);
        let highest_fee = max.checked_mul(gas).unwrap_or(Amount::TOTAL_SUPPLY);
        json(&Status {
            network: hex(&node.spec().hash()),
            chain_id: genesis.chain_id,
            height: tip.height,
            time: genesis.slot_time(tip.slot),
            first_block: node.store().first_block().map_err(storage_error)?,
            best_height: self.engine.best_height().max(tip.height),
            peers: self.engine.peer_count(),
            latencies: self.engine.latencies().collect(),
            syncing: self.is_syncing(),
            outdated: node.is_outdated(),
            waiting: node.waiting(),
            history_version: node.store().own_version(),
            start_time: genesis.start_time,
            slot_seconds: genesis.rules.slot_seconds,
            max_block_len: rules.max_block_len,
            gas_limit: rules.gas_limit,
            community_percent: rules.community_percent,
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
        // The page asks several times per second
        if let Some((_, slots)) = self.slots.as_ref().filter(|(last, _)| *last == input) {
            return Ok(slots.clone());
        }
        self.explorer.update(&self.node).map_err(storage_error)?;
        let slots = self.read_slots(input);
        self.slots = Some((input, slots.clone()));
        Ok(slots)
    }

    /// Blocks below `before`, newest first. Only those still on this device.
    pub fn blocks(&mut self, before: f64, limit: usize) -> Result<String, JsError> {
        self.explorer.update(&self.node).map_err(storage_error)?;
        let blocks = self.explorer.blocks().range(..before as u64).rev();
        let blocks = blocks.take(limit).map(|(height, block)| BlockView {
            height: *height,
            id: hex(&block.id),
            time: self.node.genesis().slot_time(block.slot),
            transactions: block.transactions.len(),
            mine: block.involves(self.address),
            proposer: block.proposer.to_string(),
            bytes: block.bytes,
            gas_used: block.gas_used,
            base_fee: block.base_fee.to_string(),
            fees: block.fees.to_string(),
        });
        json(&blocks.collect::<Vec<_>>())
    }

    /// The newest transactions in the blocks on this device, newest first. Only
    /// those from or to `address`, if there is one.
    pub fn transactions(
        &mut self,
        address: Option<String>,
        limit: usize,
    ) -> Result<String, JsError> {
        let address = address.map(|text| wallet::parse_address(&text));
        let address = address.transpose()?;
        self.explorer.update(&self.node).map_err(storage_error)?;
        let wanted = |summary: &BlockSummary| address.is_none_or(|a| summary.involves(a));
        let blocks = self.explorer.blocks().iter().rev();
        let mut found = Vec::new();
        for (height, _) in blocks.filter(|(_, summary)| wanted(summary)) {
            if found.len() >= limit {
                break;
            }
            let block = self.node.store().block(*height).map_err(storage_error)?;
            let transactions = block.map(|block| self.transactions_of(&block));
            let transactions = transactions.into_iter().flatten().rev();
            let mentions = |view: &TransactionView, address: Address| {
                let address = address.to_string();
                view.from == address || view.to.as_ref() == Some(&address)
            };
            found.extend(transactions.filter(|view| address.is_none_or(|a| mentions(view, a))));
        }
        found.truncate(limit);
        json(&found)
    }

    /// How busy the network is. Counts the transactions of the last `minutes`.
    pub fn activity(&mut self, minutes: usize, unix: f64) -> Result<String, JsError> {
        self.explorer.update(&self.node).map_err(storage_error)?;
        let genesis = self.node.genesis();
        let now = (unix / 1_000.0) as u64;
        let activity = self.explorer.activity(genesis, now, minutes);
        let price = activity.median_gas_price;
        json(&ActivityView {
            transactions: activity.transactions,
            window: activity.window,
            peak: activity.peak,
            median_gas_price: price.unwrap_or(self.node.base_fee()).to_string(),
            minutes: activity.minutes,
            validators: self.node.validators().keys().len(),
        })
    }

    /// In the order in which they take turns. Counts the blocks on this device.
    pub fn validators(&mut self, unix: f64) -> Result<String, JsError> {
        self.explorer.update(&self.node).map_err(storage_error)?;
        let genesis = self.node.genesis();
        let slot = genesis.slot_at((unix / 1_000.0) as u64).unwrap_or(0);
        let turn = self.node.validators().proposer_address(slot);
        let blocks = self.explorer.blocks();
        let at = |height: Option<u64>| {
            let height = height?;
            Some((height, genesis.slot_time(blocks.get(&height)?.slot)))
        };
        let tip = self.node.tip().height;
        let validators = self.explorer.validators(self.node.validators());
        let validators = validators.into_iter().map(|validator| ValidatorView {
            address: validator.address.to_string(),
            blocks: validator.blocks,
            transactions: validator.transactions,
            earned: validator.earned.to_string(),
            newest: at(validator.newest),
            last_seen: at(validator.last_seen),
            missing: tip - validator.last_seen.unwrap_or(0) >= MISSING_AFTER,
            turn: validator.address == turn,
        });
        json(&validators.collect::<Vec<_>>())
    }

    /// `null` if the block is unknown or no longer on this device.
    pub fn block(&self, height: f64) -> Result<String, JsError> {
        let block = self.node.store().block(height as u64);
        let Some(block) = block.map_err(storage_error)? else {
            return json(&None::<BlockDetails>);
        };
        let header = &block.header;
        let rules = self.node.spec().rules_at(header.slot);
        let summary = BlockSummary::of(
            &block,
            &self.node.outcomes(&block).map_err(storage_error)?,
            rules,
        );
        let (community, proposer) = split_fees(rules, summary.fees).unwrap_or_default();
        let values = block.transactions.iter().map(|tx| tx.body.action.value());
        let value = values.fold(Amount::ZERO, |sum, value| {
            sum.checked_add(value).unwrap_or(sum)
        });
        let signers = signers(&self.node, header).map_err(storage_error)?;
        let validators = self
            .node
            .spec()
            .validators_with_root(&header.validators_root);
        let proven_by = if signers.is_empty() {
            let next = header.height.next_multiple_of(BATCH);
            next.min(self.node.tip().height)
        } else {
            header.height
        };
        json(&BlockDetails {
            height: header.height,
            id: hex(&header.id()),
            slot: header.slot,
            time: self.node.genesis().slot_time(header.slot),
            parent: hex(&header.parent),
            state_root: hex(&header.state_root),
            transactions_root: hex(&header.transactions_root),
            witness_root: hex(&header.witness_root),
            validators_root: hex(&header.validators_root),
            version: header.version,
            proposer: header.proposer.to_string(),
            signers: signers.iter().map(Address::to_string).collect(),
            validators: validators.map_or(0, |set| set.keys().len()),
            proven_by,
            bytes: summary.bytes,
            gas_used: header.gas_used,
            base_fee: header.base_fee.to_string(),
            fees: summary.fees.to_string(),
            proposer_fees: proposer.to_string(),
            community_fees: community.to_string(),
            value: value.to_string(),
            transactions: self.transactions_of(&block),
        })
    }

    /// Transactions of the user, newest first. Waiting ones come at the top.
    pub fn history(&self) -> Result<String, JsError> {
        let node = &self.node;
        let kept = node.store().kept_waiting().map_err(storage_error)?;
        let waiting = kept.iter().rev().map(|tx| &tx.body);
        let waiting = waiting.filter(|body| node.waiting_transaction(&body.id()).is_some());
        let own = node.store().own_transactions().map_err(storage_error)?;
        let included = own
            .iter()
            .map(|own| self.describe(&own.body, Some(place_of(own))));
        let waiting = waiting.map(|body| self.describe(body, None));
        json(&waiting.chain(included).collect::<Vec<_>>())
    }

    /// A transaction in a block that is still on this device, or one of the
    /// user. `null` if there is none.
    pub fn transaction(&self, id: &str) -> Result<String, JsError> {
        let Some(id) = unhex::<32>(id) else {
            return json(&None::<TransactionDetails>);
        };
        json(&self.find_transaction(&id).map_err(storage_error)?)
    }

    pub fn account(&self, address: &str) -> Result<String, JsError> {
        let address = wallet::parse_address(address)?;
        let account = self.node.account(address).map_err(storage_error)?;
        let genesis = self.node.genesis();
        let mut validators = self.node.validators().addresses();
        json(&AccountView {
            address: address.to_string(),
            balance: account.balance.to_string(),
            nonce: account.nonce,
            role: if validators.any(|validator| validator == address) {
                Some("validator")
            } else {
                (address == genesis.community_pool).then_some("community")
            },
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

    fn read_slots(&self, input: SlotsInput) -> String {
        let SlotsInput { count, current, .. } = input;
        let first = (current + 1).saturating_sub(count.into());
        let unknown = if input.syncing {
            self.node.tip().slot + 1
        } else {
            u64::MAX
        };
        let empty = |slot| if slot >= unknown { '?' } else { '-' };
        let mut letters: Vec<char> = (first..=current).map(empty).collect();
        for block in self.explorer.blocks().values().rev() {
            // A block may be one slot ahead of this device's clock
            let slot = block.slot.min(current);
            let Some(index) = slot.checked_sub(first) else {
                break;
            };
            let mine = block.involves(self.address);
            letters[index as usize] = if mine { 'm' } else { 'b' };
        }
        letters.into_iter().collect()
    }

    /// Rules for a transaction that is sent now.
    fn next_rules(&self) -> &Rules {
        self.node.spec().rules_at(self.node.tip().slot + 1)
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
        key: Option<&PublicKey>,
    ) -> Result<Account, JsError> {
        let mut accounts = (0..=MAX_ROTATIONS).map(|n| Account::new(phrase, 0, n));
        accounts
            .find(|account| key.is_none_or(|key| account.public_key() == *key))
            .filter(|account| account.address() == self.address)
            .ok_or_else(|| fail("other_wallet"))
    }

    fn transactions_of(&self, block: &Block) -> Vec<TransactionView> {
        let transactions = block
            .transactions
            .iter()
            .map(|tx| self.describe(&tx.body, Some(place_in(block, tx))));
        transactions.collect()
    }

    fn describe(&self, body: &TransactionBody, place: Option<Place>) -> TransactionView {
        let genesis = self.node.genesis();
        let fee = place.and_then(|at| {
            let rules = self.node.spec().rules_at(at.slot);
            paid_fee(body, at.base_fee, intrinsic_gas(rules, at.len))
        });
        let price = place.and_then(|at| gas_price(body, at.base_fee));
        TransactionView {
            id: hex(&body.id()),
            height: place.map(|at| at.height),
            time: place.map(|at| genesis.slot_time(at.slot)),
            kind: match &body.action {
                Action::Call { .. } => "transfer",
                Action::Create { .. } => "create",
                Action::RotateKey { .. } => "rotate_key",
            },
            from: body.sender.to_string(),
            to: receiver(body).map(|to| to.to_string()),
            value: body.action.value().to_string(),
            nonce: body.nonce,
            fee: fee.map(|fee| fee.to_string()),
            gas_price: price.map(|price| price.to_string()),
        }
    }

    fn find_transaction(&self, id: &Hash) -> anyhow::Result<Option<TransactionDetails>> {
        if let Some(tx) = self.node.waiting_transaction(id) {
            return Ok(Some(self.details(tx, None)));
        }
        let own = self.node.store().own_transactions()?;
        let own = own.iter().find(|own| own.body.id() == *id);
        // Blocks on this device tell more than the notes about own transactions
        let heights = match own {
            Some(own) => own.height..=own.height,
            None => self.node.store().first_block()?..=self.node.tip().height,
        };
        for height in heights.rev() {
            let Some(block) = self.node.store().block(height)? else {
                break;
            };
            let position = block.transactions.iter().position(|tx| tx.body.id() == *id);
            if let Some(position) = position {
                let tx = &block.transactions[position];
                let mut details = self.details(tx, Some(place_in(&block, tx)));
                details.position = Some((position + 1, block.transactions.len()));
                return Ok(Some(details));
            }
        }
        Ok(own.map(|own| self.body_details(&own.body, own.len as usize, Some(place_of(own)))))
    }

    fn details(&self, tx: &Transaction, place: Option<Place>) -> TransactionDetails {
        TransactionDetails {
            signature: Some(signature_hex(&tx.signature)),
            public_key: tx.public_key.as_ref().map(key_hex),
            ..self.body_details(&tx.body, tx.encode().len(), place)
        }
    }

    fn body_details(
        &self,
        body: &TransactionBody,
        len: usize,
        place: Option<Place>,
    ) -> TransactionDetails {
        let spec = self.node.spec();
        TransactionDetails {
            view: self.describe(body, place),
            chain_id: body.chain_id,
            bytes: len,
            gas_used: intrinsic_gas(
                place.map_or(self.next_rules(), |at| spec.rules_at(at.slot)),
                len,
            ),
            gas_limit: body.gas_limit,
            max_fee: body.max_fee_per_gas.to_string(),
            max_tip: body.max_tip_per_gas.to_string(),
            base_fee: place.map(|at| at.base_fee.to_string()),
            slot: place.map(|at| at.slot),
            position: None,
            signature: None,
            public_key: None,
        }
    }
}

fn place_in(block: &Block, tx: &Transaction) -> Place {
    Place {
        height: block.header.height,
        slot: block.header.slot,
        base_fee: block.header.base_fee,
        len: tx.encode().len(),
    }
}

fn place_of(own: &OwnTransaction) -> Place {
    Place {
        height: own.height,
        slot: own.slot,
        base_fee: own.base_fee,
        len: own.len as usize,
    }
}

fn signature_hex(Signature::MlDsa44(bytes): &Signature) -> String {
    hex(&bytes[..])
}

fn key_hex(PublicKey::MlDsa44(bytes): &PublicKey) -> String {
    hex(&bytes[..])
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
                DisconnectReason::OtherRules => "other_rules",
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
