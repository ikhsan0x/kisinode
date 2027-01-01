use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
};

use anyhow::Context;
use js_sys::{Array, Uint8Array};
use kisi_chain::{
    ChainView, Checkpoint, Device, Duty, Fault, Fee, MAX_LOGS, Node, OwnCalls, OwnTransaction,
    PoolError, Position, RecentStore, Storage, SubmitError, TOKEN_GAS, Token, TokenTransfer,
    Witness,
    explorer::{BlockSummary, Explorer, dispersal, gas_price, kind, paid_fee, receiver, signers},
    genesis_file, hex, hex_address, in_turns, revert_reason, sign, suggested_fee, transfer_gas,
    trusted_slots, unhex, unhex_vec,
};
use kisi_core::{
    Action, Address, Amount, ChainSpec, Rules, Transaction, TransactionBody,
    block::Block,
    crypto::{Hash, PublicKey, Signature},
    evm::{CallError, Log, MAX_CALL_GAS, MAX_INIT_CODE_LEN, NEW_ACCOUNT_GAS, Outcome},
    ledger::{
        InvalidTransaction, SYSTEM_SENDER, Simulation, check_stake, intrinsic_gas, required_gas,
        split_fees,
    },
    session::SessionError,
    staking::{MAX_ENTRIES, StakeAction, StakeError},
    wallet::{Account, SeedPhrase},
};
use kisi_net::{BATCH, DisconnectReason, Engine, Output, PeerId};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

mod sessions;

use crate::{exactly, fail, wallet, writes_to_js};
use sessions::SessionKeys;
pub(crate) use sessions::{Permissions, read_calls as action_of_calls};

/// A validator that neither built nor signed any of this many blocks is probably
/// offline. One of four that works misses them all in one of 300 cases, even if
/// its signatures always come too late.
const MISSING_AFTER: u64 = 20;

/// Without this, somebody who has delegated everything could not even pay for taking
/// it back.
const KEPT_FOR_FEES: Amount = Amount::from_units(Amount::ONE_KISI.units() / 10);
/// Encoded size of a delegation to as many validators as possible.
const MAX_TARGET_BYTES: u64 = (MAX_ENTRIES * (Address::LEN + 16)) as u64;

/// Tokens to show at most, since anybody can send some to anybody.
const MAX_TOKENS: usize = 30;
/// Gas for everything that one call of this node may read from tokens. Strangers can make
/// it meet as many of them as they like, and it has to go on with its work in between.
/// Enough for more than a hundred honest ones.
const READ_BUDGET: u64 = 12_000_000;

/// How many key changes to try when looking for the current key of an account.
const MAX_ROTATIONS: u32 = 32;

/// A node with its own copy of the state, which checks every block itself.
///
/// The page owns the connections and the disk. After each step it sends the
/// returned messages and stores [`WebNode::take_writes`] in one transaction.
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
    /// Descriptions of tokens, which never change. `None` if it is not a token.
    tokens: RefCell<BTreeMap<Address, Option<Token>>>,
    /// What is left of [`READ_BUDGET`].
    budget: Cell<u64>,
    /// Whether it was too small to describe all tokens since the history was last asked for.
    is_partial: Cell<bool>,
    /// Why it is no longer a validator, if it was one since the page was loaded.
    ended: Option<Ended>,
    /// Height of the block whose state it has started from, or zero.
    base: u64,
    session_keys: Option<SessionKeys>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Ended {
    /// It left, and nobody waits for its votes anymore.
    Safely,
    /// The user did not want to wait for that.
    Early,
    /// Another device votes with the same wallet.
    OtherDevice,
    /// The disk no longer accepts data.
    Storage,
}

/// Everything that `slots` depends on.
#[derive(Clone, Copy, PartialEq, Eq)]
struct SlotsInput {
    count: u32,
    current: u64,
    height: u64,
    syncing: bool,
}

/// The validator of this wallet.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ValidatorStatus {
    stake: String,
    /// Whether the stake is large enough to be elected.
    enough: bool,
    commission: u8,
    /// Has cheated, and can never vote again.
    banned: bool,
    /// Whether it decides on the next block. It may run on another device.
    elected: bool,
    state: ValidatorState,
    /// Whether it will belong to the validators of the next period.
    checked_in: bool,
    /// Unix time from which on nobody needs it anymore, if it is leaving.
    free_from: Option<u64>,
    /// Unix time at which the next validators are elected.
    next_period: u64,
    /// The same for the first election that can make this device vote.
    votes_from: u64,
    ended: Option<Ended>,
}

/// What this node does for the validator.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ValidatorState {
    Off,
    /// The same, but the others still count on its votes.
    Missed,
    /// Runs, but has to be elected first.
    Waits,
    Votes,
    Leaving,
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
    /// How much of a snapshot has arrived, from 0 to 1, while the node waits for one.
    snapshot: Option<f64>,
    /// Unix time of the block whose state this node has started from. It knows nothing
    /// about what happened before.
    known_from: Option<u64>,
    peers: usize,
    /// Peer and milliseconds until it answers.
    latencies: Vec<(PeerId, u64)>,
    syncing: bool,
    /// Whether the network follows rules that this version of the site does not
    /// know. It has to be loaded again then.
    outdated: bool,
    /// Whether contracts can be used, or the Unix time from which they can.
    contracts: bool,
    contracts_from: Option<u64>,
    /// The same for stakes.
    staking: bool,
    staking_from: Option<u64>,
    /// The same for sessions, batches and random numbers.
    sessions: bool,
    sessions_from: Option<u64>,
    /// The same for names, scheduled calls, random numbers on request and payments to
    /// many, see kips/kip-10.md.
    services: bool,
    services_from: Option<u64>,
    /// Price per gas that the next block asks for.
    base_fee: String,
    /// What the user has delegated, and what is on its way back.
    delegated: String,
    unbonding: String,
    /// Most that can be delegated, with something left for later fees.
    max_stake: String,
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
    validator: Option<ValidatorStatus>,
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
    /// See `kisi_chain::explorer::kind`.
    kind: &'static str,
    /// Names the function that is called. Missing if the input is too short for it.
    selector: Option<String>,
    from: String,
    /// The new contract, if this created one.
    to: Option<String>,
    value: String,
    /// Validators of a stake, and what each of them gets.
    targets: Vec<(String, String)>,
    /// What the sender got or took back from a stake, if that is known already.
    returned: Option<String>,
    /// The calls of a batch.
    steps: Vec<StepView>,
    /// Who pays the fee, if it is not the sender.
    sponsor: Option<String>,
    /// What a new session may do.
    permissions: Option<Permissions>,
    nonce: u64,
    /// Whether a contract has refused the transaction.
    failed: bool,
    /// Payments of tokens. Only those of the user, if the block is gone.
    tokens: Vec<TokenPayment>,
    /// Whether there may be more of them than are listed.
    more_tokens: bool,
    /// Both are only known once the transaction is in a block.
    fee: Option<String>,
    gas_price: Option<String>,
    /// Who a payment to many pays.
    dispersed: Option<DispersalView>,
}

#[derive(Serialize)]
struct DispersalView {
    /// Missing for KISI.
    token: Option<TokenView>,
    /// Who gets how much: KISI, or the units of the token in hexadecimal.
    payments: Vec<(String, String)>,
}

#[derive(Serialize)]
struct StepView {
    to: String,
    value: String,
    /// Names the function that is called. Missing if the input is too short for it.
    selector: Option<String>,
    input: String,
}

#[derive(Serialize)]
struct TokenPayment {
    #[serde(flatten)]
    token: TokenView,
    from: String,
    to: String,
    units: String,
}

#[derive(Clone, Serialize)]
struct TokenView {
    address: String,
    name: String,
    symbol: String,
    decimals: u8,
}

#[derive(Serialize)]
struct TokenBalance {
    #[serde(flatten)]
    token: TokenView,
    /// Hexadecimal, because it can be larger than any amount of KISI.
    units: String,
}

#[derive(Serialize)]
struct LogView {
    address: String,
    topics: Vec<String>,
    data: String,
}

/// What a contract says to a call that is only tried out.
#[derive(Serialize)]
struct Answer {
    success: bool,
    /// Hexadecimal. The error, if it is one.
    output: String,
    /// The error as text, if the contract wrote one.
    reason: Option<String>,
}

/// What a transaction would cost.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Quote {
    /// Missing if the contract refuses, as told in `answer`.
    gas_limit: Option<u64>,
    /// Expected fee.
    fee: String,
    answer: Answer,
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
    /// Before it is in a block, only what is needed at least.
    gas_used: u64,
    gas_limit: u64,
    /// Parts of the used gas: for every transaction of this kind, and for its size.
    /// The rest is what a contract did.
    gas_start: u64,
    gas_size: u64,
    /// Input of the contract, or its code.
    input: String,
    logs: Vec<LogView>,
    /// Why a contract has refused it, if it said so.
    reason: Option<String>,
    output: String,
    max_fee: String,
    max_tip: String,
    /// Of the block, like the next two.
    base_fee: Option<String>,
    slot: Option<u64>,
    /// Place in the block, counted from 1, and the number of transactions there.
    position: Option<(usize, usize)>,
    /// Whether a key of a session has signed. `false` if this device does not know.
    in_session: bool,
    /// Missing if the block is no longer on this device.
    signature: Option<String>,
    /// Only the first transaction of an account brings its key.
    public_key: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountView {
    address: String,
    /// The address as contracts and Ethereum tools write it.
    hex: String,
    /// Length of its code, if it is a contract.
    code_bytes: Option<usize>,
    token: Option<TokenView>,
    balance: String,
    nonce: u64,
    /// `validator`, `community` for the pool that gets a share of all fees, `faucet`
    /// for the account that gives some of it to new users, or nothing.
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

/// See `kisi_chain::Stakes`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StakesView {
    /// Unix time at which the next period can start, and the length of one.
    next_period: u64,
    period_seconds: u64,
    unbonding_seconds: u64,
    /// Unix time of the first election. Missing as long as there is too little stake.
    rewards_from: Option<u64>,
    emitted: String,
    /// What all validators and their delegators get together on the next day.
    daily_rewards: String,
    min_stake: String,
    min_total_stake: String,
    validators: Vec<StakedView>,
    own: OwnStakesView,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StakedView {
    address: String,
    stake: String,
    commission: u8,
    /// Percent of all votes on the next block.
    votes: f64,
    present: bool,
}

#[derive(Serialize)]
struct OwnStakesView {
    delegations: Vec<(String, String)>,
    unbonding: Vec<UnbondingView>,
}

#[derive(Serialize)]
struct UnbondingView {
    validator: String,
    amount: String,
    /// Unix time from which on it can be withdrawn. Missing if it can be already.
    ready: Option<u64>,
}

/// What the page can do about stakes.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum StakeRequest {
    /// Validators and amounts.
    Delegate(Vec<(String, String)>),
    /// Everything without an amount.
    Undelegate(String, Option<String>),
    Withdraw,
    /// Percent of the rewards to keep, and the own stake.
    Register(u8, String),
}

/// Where a transaction was included, and what it did there.
struct Place<'a> {
    height: u64,
    slot: u64,
    base_fee: Amount,
    outcome: Cow<'a, Outcome>,
}

#[wasm_bindgen]
impl WebNode {
    /// Continues from what is on the disk, given as an array of `[key, value]` in
    /// the order of the keys, see [`RecentStore::load`]. Fails with `damaged` if it
    /// is unusable, and the page has to start over.
    /// `genesis` and `upgrades` are the parts of `network.json` with these names.
    /// Needs 16 random bytes.
    #[wasm_bindgen(constructor)]
    pub fn new(
        genesis: &str,
        upgrades: &str,
        address: &str,
        stored: Vec<Array>,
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
        // Copied one by one, so that a large log is not in memory twice
        let stored = stored
            .into_iter()
            .map(|entry| (bytes(entry.get(0)), bytes(entry.get(1))));
        let store = RecentStore::load(address, RecentStore::MAX_BLOCKS, stored)
            .map_err(|_| fail("damaged"))?;
        let mut node = Node::with_store(spec, store).map_err(|_| fail("damaged"))?;
        send_again(&mut node)?;
        let base = base_of(&node).map_err(storage_error)?;
        let engine = Engine::new(exactly(random)?, false, &ChainView::at(&mut node, 0));
        Ok(Self {
            node,
            engine,
            explorer: Explorer::default(),
            address,
            slots: None,
            tokens: RefCell::default(),
            budget: Cell::new(READ_BUDGET),
            is_partial: Cell::new(false),
            ended: None,
            base,
            session_keys: None,
        })
    }

    /// Tells the node about a block that belongs to the chain for sure, as `height:id`.
    /// `seen` is the Unix time in seconds at which it was one of the newest. A node that
    /// lacks more than `most` blocks starts from there, if that was not too long ago. By
    /// default, that is what it would keep anyway. Fails with `damaged` if the stored
    /// chain is another one.
    pub fn trust(
        &mut self,
        checkpoint: &str,
        seen: f64,
        most: Option<u32>,
        unix: f64,
    ) -> Result<(), JsError> {
        let checkpoint: Checkpoint = checkpoint.parse().map_err(|_| fail("bad_input"))?;
        let now = (unix / 1_000.0) as u64;
        let genesis = self.node.genesis();
        let slot = genesis.slot_at(now).unwrap_or(0);
        let trusted = trusted_slots(self.node.spec(), slot);
        let trusted = trusted.saturating_mul(genesis.rules.slot_seconds);
        let is_fresh = now.saturating_sub(seen as u64) <= trusted;
        self.node
            .trust(checkpoint, is_fresh)
            .map_err(|_| fail("damaged"))?;
        let missing = checkpoint.height.saturating_sub(self.node.tip().height);
        let most = most.map_or(RecentStore::MAX_BLOCKS as u64, u64::from);
        if is_fresh && missing > most {
            self.node.start_from_checkpoint();
        }
        Ok(())
    }

    /// Makes this node a validator with the key of the wallet. From then on, no
    /// message may leave the device before the changes of the same step are on the
    /// disk. All peers have to connect again, because they only send votes to nodes
    /// that have asked for them. Needs 48 random bytes, and the number of the device from
    /// kips/kip-9.md.
    #[wasm_bindgen(js_name = startValidator)]
    pub fn start_validator(
        &mut self,
        vault: &[u8],
        password: String,
        device: u8,
        random: &[u8],
        unix: f64,
    ) -> Result<(), JsError> {
        let device = Device::from_code(device).ok_or_else(|| fail("bad_input"))?;
        let (seed, id) = random.split_at_checked(32).unwrap_or_default();
        let (seed, id) = (exactly(seed)?, exactly(id)?);
        let phrase = wallet::open(vault, password)?;
        let ledger = self.node.ledger();
        let key = ledger.public_key(self.address).map_err(storage_error)?;
        let key = self.account_with(&phrase, key.as_ref())?.into_key();
        self.node
            .vote_carefully(key, seed, device)
            .map_err(|_| fail("damaged_votes"))?;
        self.ended = None;
        self.introduce_again(id, true, unix);
        Ok(())
    }

    /// Ends in one of two ways: by itself once nobody needs the validator anymore, or
    /// at once with [`WebNode::stop_validator`]. `false` changes its mind.
    #[wasm_bindgen(js_name = leaveValidator)]
    pub fn leave_validator(&mut self, leave: bool) {
        if leave {
            self.node.leave();
        } else {
            self.node.stay();
        }
    }

    /// Forgets the key. `broken` tells that the disk is the reason.
    #[wasm_bindgen(js_name = stopValidator)]
    pub fn stop_validator(&mut self, broken: bool) -> Result<(), JsError> {
        self.end(if broken { Ended::Storage } else { Ended::Early })
    }

    /// Whether this node has the key of a validator.
    #[wasm_bindgen(js_name = isValidator)]
    pub fn is_validator(&self) -> Result<bool, JsError> {
        Ok(self.node.duty().map_err(storage_error)?.is_some())
    }

    /// Everything to write since the last call, as `[records, forgetBefore]`, or
    /// nothing if nothing has changed.
    #[wasm_bindgen(js_name = takeWrites)]
    pub fn take_writes(&mut self) -> Option<Array> {
        self.node.store_mut().take_writes().map(writes_to_js)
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
        let output = self.step(unix, |engine, chain| engine.tick(chain, now as u64))?;
        let duty = self.node.duty().map_err(storage_error)?;
        // Without the newest block, it cannot know whether somebody needs it
        let up_to_date = self.engine.peer_count() > 0 && !self.is_syncing();
        if up_to_date && duty.is_some_and(|duty| duty.leaving && duty.is_free()) {
            self.end(Ended::Safely)?;
        }
        Ok(output)
    }

    /// Like `send`, for stakes. `request` is a `StakeRequest` as JSON.
    pub fn stake(
        &mut self,
        vault: &[u8],
        password: String,
        request: &str,
        random: &[u8],
    ) -> Result<String, JsError> {
        self.sign_and_queue(vault, password, read_stake(request)?, random)
    }

    /// What `stake` would cost, or why it is not possible.
    #[wasm_bindgen(js_name = quoteStake)]
    pub fn quote_stake(&self, request: &str) -> Result<String, JsError> {
        let action = read_stake(request)?;
        let Action::Stake(stake) = &action else {
            return Err(fail("bad_input"));
        };
        self.check_balance(&action)?;
        let (node, pending) = (&self.node, self.pending()?);
        let sender = (self.address, pending.key.as_ref());
        let checked = check_stake(
            node.spec(),
            node.tip(),
            node.store(),
            node.next_slot(),
            sender,
            stake,
        );
        match checked.map_err(SubmitError::from) {
            Ok(()) => {}
            // The chain learns the key of an account from its first transaction, which
            // may be this one
            Err(SubmitError::Invalid(InvalidTransaction::Stake(StakeError::KeyReplaced)))
                if pending.key.is_none() => {}
            Err(error) => return Err(submit_error(error)),
        }
        let gas = node.gas_for(self.address, &action, witness(pending.key.is_none()));
        let gas = gas.map_err(call_error)?.map_err(|_| fail("refused"))?;
        json(
            &self
                .price()?
                .checked_mul(gas)
                .unwrap_or_default()
                .to_string(),
        )
    }

    /// `null` before the first block with stakes.
    pub fn stakes(&self) -> Result<String, JsError> {
        let Some(stakes) = self.node.stakes().map_err(storage_error)? else {
            return json(&None::<StakesView>);
        };
        let own = self.node.stakes_of(self.address).map_err(storage_error)?;
        let genesis = self.node.genesis();
        let time = |slot| genesis.slot_time(slot);
        let period_seconds = stakes.period_slots * genesis.rules.slot_seconds;
        let validators = stakes.validators.iter().map(|validator| StakedView {
            address: validator.address.to_string(),
            stake: validator.stake.to_string(),
            commission: validator.commission,
            votes: f64::from(validator.votes) / 100.0,
            present: validator.is_present,
        });
        let delegations = own.delegations.iter();
        let unbonding = own.unbonding.iter().map(|entry| UnbondingView {
            validator: entry.validator.to_string(),
            amount: entry.amount.to_string(),
            ready: entry.ready.map(time),
        });
        json(&StakesView {
            next_period: time(stakes.next_period),
            period_seconds,
            unbonding_seconds: stakes.unbonding_periods * period_seconds,
            rewards_from: stakes.rewards_from.map(time),
            emitted: stakes.emitted.to_string(),
            daily_rewards: stakes.daily_rewards.to_string(),
            min_stake: stakes.min_stake.to_string(),
            min_total_stake: stakes.min_total_stake.to_string(),
            validators: validators.collect(),
            own: OwnStakesView {
                delegations: delegations
                    .map(|(to, amount)| (to.to_string(), amount.to_string()))
                    .collect(),
                unbonding: unbonding.collect(),
            },
        })
    }

    /// Asks a contract something. Costs nothing, and nobody else notices.
    pub fn read(&self, to: &str, input: &str) -> Result<String, JsError> {
        let call = Simulation {
            sender: self.address,
            to: Some(wallet::parse_address(to)?),
            value: Amount::ZERO,
            input: unhex_vec(input).ok_or_else(|| fail("bad_input"))?,
            steps: Vec::new(),
            gas_limit: MAX_CALL_GAS,
            encoded_len: 0,
        };
        json(&Answer::of(&self.node.simulate(&call).map_err(call_error)?))
    }

    /// Balances of the user in the tokens that have paid to or from them. Those that the
    /// user has used come first, and then the newest, since strangers can add many others.
    pub fn tokens(&self) -> Result<String, JsError> {
        self.budget.set(READ_BUDGET);
        let store = self.node.store();
        let own = store.own_transactions().map_err(storage_error)?;
        let calls = store.own_calls().map_err(storage_error)?;
        let logs_of = |signed: bool| {
            let own = own.iter();
            let own = own.filter(move |own| (own.body.sender == self.address) == signed);
            let outcomes = own.filter_map(|own| own.outcome.as_ref());
            outcomes.flat_map(|outcome| &outcome.receipt.logs)
        };
        let logs = logs_of(true).chain(logs_of(false));
        let logs = logs.chain(calls.iter().flat_map(|calls| &calls.logs));
        let mut seen = BTreeSet::new();
        let mut balances = Vec::new();
        for transfer in logs.filter_map(TokenTransfer::read) {
            if balances.len() >= MAX_TOKENS || self.budget.get() < TOKEN_GAS {
                break;
            }
            if seen.insert(transfer.token) {
                balances.extend(self.balance_in(transfer.token, false)?);
            }
        }
        json(&balances)
    }

    /// The balance of the user in this token, even if it is not in [`WebNode::tokens`].
    /// `null` if there is no such token.
    pub fn token_balance(&self, address: &str) -> Result<String, JsError> {
        self.budget.set(READ_BUDGET);
        json(&self.balance_in(wallet::parse_address(address)?, true)?)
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
        // The receiver may not have an account yet
        let extra = if node.is_extended() {
            NEW_ACCOUNT_GAS
        } else {
            0
        };
        let highest_fee = max.checked_mul(gas + extra);
        let highest_fee = highest_fee.unwrap_or(Amount::TOTAL_SUPPLY);
        let own = node.stakes_of(self.address).map_err(storage_error)?;
        let unbonding = own.unbonding.iter().map(|entry| entry.amount.units());
        let stake_gas = gas + rules.gas_per_byte * MAX_TARGET_BYTES;
        let max_stake = max
            .checked_mul(stake_gas)
            .and_then(|fee| fee.checked_add(KEPT_FOR_FEES))
            .and_then(|kept| available.checked_sub(kept));
        let claimed = self.engine.claimed_height(tip.height);
        json(&Status {
            network: hex(&node.spec().hash()),
            chain_id: genesis.chain_id,
            height: tip.height,
            time: genesis.slot_time(tip.slot),
            first_block: node.store().first_block().map_err(storage_error)?,
            best_height: claimed
                .max(Some(self.engine.best_height()))
                .unwrap_or(0)
                .max(tip.height),
            snapshot: node.arrived(),
            known_from: self.known_from().map_err(storage_error)?,
            peers: self.engine.peer_count(),
            latencies: self.engine.latencies().collect(),
            syncing: self.is_syncing() || claimed.is_some(),
            outdated: node.is_outdated(),
            contracts: node.has_contracts(),
            contracts_from: node.spec().contracts_from().map(|s| genesis.slot_time(s)),
            staking: node.has_stakes(),
            staking_from: node.spec().staking_from().map(|s| genesis.slot_time(s)),
            sessions: node.is_extended(),
            sessions_from: node.spec().extended_from().map(|s| genesis.slot_time(s)),
            services: node.spec().services_at(node.next_slot()),
            services_from: node.spec().services_from().map(|s| genesis.slot_time(s)),
            base_fee: node.base_fee().to_string(),
            delegated: own.delegated().to_string(),
            unbonding: Amount::from_units(unbonding.sum()).to_string(),
            max_stake: max_stake.unwrap_or_default().to_string(),
            waiting: node.waiting(),
            history_version: node.store().own_version(),
            start_time: genesis.start_time,
            slot_seconds: genesis.rules.slot_seconds,
            max_block_len: rules.max_block_len,
            gas_limit: rules.gas_limit,
            community_percent: rules.community_percent,
            address: self.address.to_string(),
            validator: self.validator_status().map_err(storage_error)?,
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
            syncing: self.is_syncing()
                || self.engine.claimed_height(self.node.tip().height).is_some(),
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
        self.budget.set(READ_BUDGET);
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
            let transactions = block
                .map(|block| self.transactions_of(&block))
                .transpose()?;
            let transactions = transactions.into_iter().flatten().rev();
            let mentions = |view: &TransactionView, address: Address| {
                let address = address.to_string();
                let mut payments = view.tokens.iter();
                let mut many = view.dispersed.iter().flat_map(|many| &many.payments);
                view.from == address
                    || view.to.as_ref() == Some(&address)
                    || payments.any(|token| token.from == address || token.to == address)
                    || many.any(|(to, _)| *to == address)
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
        self.budget.set(READ_BUDGET);
        let block = self.node.store().block(height as u64);
        let Some(block) = block.map_err(storage_error)? else {
            return json(&None::<BlockDetails>);
        };
        let header = &block.header;
        let rules = self.node.spec().rules_at(header.slot);
        let automatic = self.node.automatic(header.height);
        let summary = BlockSummary::of(
            &block,
            &self.node.outcomes(&block).map_err(storage_error)?,
            automatic.map_err(storage_error)?.as_ref(),
            rules,
        );
        let (community, proposer) = split_fees(rules, summary.fees).unwrap_or_default();
        let values = block.transactions.iter().map(|tx| tx.body.action.value());
        let value = values.fold(Amount::ZERO, |sum, value| {
            sum.checked_add(value).unwrap_or(sum)
        });
        let signers = signers(&self.node, header).map_err(storage_error)?;
        let validators = self.node.electorate(header).map_err(storage_error)?;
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
            validators: validators.len(),
            proven_by,
            bytes: summary.bytes,
            gas_used: header.gas_used,
            base_fee: header.base_fee.to_string(),
            fees: summary.fees.to_string(),
            proposer_fees: proposer.to_string(),
            community_fees: community.to_string(),
            value: value.to_string(),
            transactions: self.transactions_of(&block)?,
        })
    }

    /// Whether the last history lacks tokens that it had no time to read. The next one will
    /// have more of them.
    pub fn is_history_partial(&self) -> bool {
        self.is_partial.get()
    }

    /// Transactions of the user, newest first. Waiting ones come at the top.
    pub fn history(&self) -> Result<String, JsError> {
        self.budget.set(READ_BUDGET);
        self.is_partial.set(false);
        let node = &self.node;
        let kept = node.store().kept_waiting().map_err(storage_error)?;
        let waiting = kept.iter().rev().map(|tx| &tx.body);
        let waiting = waiting.filter(|body| node.waiting_transaction(&body.id()).is_some());
        let waiting = waiting.map(|body| self.describe(body, None));
        let mut views = waiting.collect::<Result<Vec<_>, _>>()?;
        let calls = node.store().own_calls().map_err(storage_error)?;
        let mut calls = calls.iter().peekable();
        for own in node.store().own_transactions().map_err(storage_error)? {
            // The calls of a block run before its transactions, so they are older
            while let Some(made) = calls.next_if(|made| made.height > own.height) {
                views.extend(self.describe_calls(made)?);
            }
            views.push(self.describe(&own.body, Some(&self.place_of(&own)))?);
        }
        for made in calls {
            views.extend(self.describe_calls(made)?);
        }
        json(&views)
    }

    /// A transaction in a block that is still on this device, or one of the
    /// user. `null` if there is none.
    pub fn transaction(&self, id: &str) -> Result<String, JsError> {
        self.budget.set(READ_BUDGET);
        let Some(id) = unhex::<32>(id) else {
            return json(&None::<TransactionDetails>);
        };
        json(&self.find_transaction(&id)?)
    }

    pub fn account(&self, address: &str) -> Result<String, JsError> {
        self.budget.set(READ_BUDGET);
        let address = wallet::parse_address(address)?;
        let account = self.node.account(address).map_err(storage_error)?;
        let genesis = self.node.genesis();
        let ledger = self.node.ledger();
        let validator = ledger.validator(address).map_err(storage_error)?;
        let is_validator = validator.is_some_and(|validator| !validator.banned)
            || self.node.validators().addresses().any(|v| v == address);
        let rules = self.node.spec().staking_at(self.node.next_slot());
        let faucet = rules
            .and_then(|rules| rules.faucet)
            .map(|(faucet, _)| faucet);
        let code = self.node.ledger().code(address).map_err(storage_error)?;
        json(&AccountView {
            address: address.to_string(),
            hex: hex_address(address),
            token: match code {
                Some(_) => self.token(address)?,
                None => None,
            },
            code_bytes: code.map(|code| code.len()),
            balance: account.balance.to_string(),
            nonce: account.nonce,
            role: if is_validator {
                Some("validator")
            } else if faucet == Some(address) {
                Some("faucet")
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
        if self.node.take_faults().contains(&Fault::SameKey) {
            self.end(Ended::OtherDevice)?;
        }
        let base = base_of(&self.node).map_err(storage_error)?;
        if base != self.base {
            // Everything was replaced, except for what belongs to the user
            self.base = base;
            self.explorer = Explorer::default();
            send_again(&mut self.node)?;
        }
        Ok(output.into_iter().map(output_to_js).collect())
    }

    fn end(&mut self, reason: Ended) -> Result<(), JsError> {
        self.ended = Some(reason);
        self.node.stop_voting().map_err(storage_error)
    }

    fn introduce_again(&mut self, id: [u8; 16], votes: bool, unix: f64) {
        let chain = ChainView::at(&mut self.node, (unix / 1_000.0) as u64);
        self.engine = Engine::new(id, votes, &chain);
    }

    /// `None` if this wallet does not belong to a validator.
    fn validator_status(&self) -> anyhow::Result<Option<ValidatorStatus>> {
        let ledger = self.node.ledger();
        let Some(validator) = ledger.validator(self.address)? else {
            return Ok(None);
        };
        let Some(stakes) = self.node.stakes()? else {
            return Ok(None);
        };
        let mut listed = stakes.validators.iter();
        let own = listed.find(|other| other.address == self.address);
        if own.is_none() && !validator.banned {
            return Ok(None);
        }
        let stake = ledger.stake_of(self.address)?;
        let duty = self.node.duty()?;
        let leaving = duty.filter(|duty| duty.leaving);
        let elsewhere = duty.is_some_and(|duty| duty.elsewhere);
        let wait = if elsewhere { stakes.period_slots } else { 0 };
        let genesis = self.node.genesis();
        Ok(Some(ValidatorStatus {
            stake: stake.to_string(),
            enough: stake >= stakes.min_stake,
            commission: validator.commission,
            banned: validator.banned,
            elected: own.is_some_and(|own| own.votes > 0),
            state: match duty {
                None if self.node.is_missed()? => ValidatorState::Missed,
                None => ValidatorState::Off,
                Some(Duty { leaving: true, .. }) => ValidatorState::Leaving,
                Some(Duty { votes: true, .. }) => ValidatorState::Votes,
                Some(_) => ValidatorState::Waits,
            },
            checked_in: duty.is_some_and(|duty| duty.checked_in),
            free_from: leaving.map(|duty| {
                let more = if duty.checked_in {
                    stakes.period_slots
                } else {
                    0
                };
                genesis.slot_time(stakes.next_period + more)
            }),
            next_period: genesis.slot_time(stakes.next_period),
            votes_from: genesis.slot_time(stakes.next_period + wait),
            ended: self.ended,
        }))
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
        self.node.spec().rules_at(self.node.next_slot())
    }

    fn is_syncing(&self) -> bool {
        self.engine.best_height() > self.node.tip().height || !self.node.is_anchored()
    }

    fn known_from(&self) -> anyhow::Result<Option<u64>> {
        let base = self.node.store().base()?;
        Ok(base.map(|base| self.node.genesis().slot_time(base.slot)))
    }

    fn sign_and_queue(
        &mut self,
        vault: &[u8],
        password: String,
        action: Action,
        random: &[u8],
    ) -> Result<String, JsError> {
        let random = exactly(random)?;
        // Before the slow part, so that a hopeless attempt fails at once
        let pending = self.pending()?;
        let first = pending.key.is_none();
        let gas = self
            .node
            .gas_limit_for(self.address, &action, witness(first));
        let gas_limit = gas.map_err(call_error)?.map_err(|_| fail("refused"))?;
        let phrase = wallet::open(vault, password)?;
        let account = self.account_with(&phrase, pending.key.as_ref())?;
        let position = Position {
            chain_id: self.node.genesis().chain_id,
            nonce: pending.next_nonce,
            first,
        };
        self.queue(sign(
            &account,
            position,
            action,
            gas_limit,
            self.fee()?,
            &random,
        ))
    }

    fn queue(&mut self, tx: Transaction) -> Result<String, JsError> {
        let id = self.node.submit(tx.clone()).map_err(submit_error)?;
        self.node.store_mut().keep_waiting(&tx);
        Ok(hex(&id))
    }

    fn quote_action(&self, action: Action) -> Result<String, JsError> {
        if action.is_extended() && !self.node.is_extended() {
            return Err(fail("no_sessions"));
        }
        if action.needs_contracts() && !self.node.has_contracts() {
            return Err(fail("no_contracts"));
        }
        if matches!(&action, Action::Create { init_code, .. } if init_code.len() > MAX_INIT_CODE_LEN)
        {
            return Err(fail("code_too_large"));
        }
        self.check_balance(&action)?;
        let first = self.pending()?.key.is_none();
        let price = self.price()?;
        let gas = self.node.gas_for(self.address, &action, witness(first));
        json(&match gas.map_err(call_error)? {
            Ok(gas) => {
                let limit = self
                    .node
                    .gas_limit_for(self.address, &action, witness(first));
                Quote {
                    gas_limit: limit.map_err(call_error)?.ok(),
                    fee: price.checked_mul(gas).unwrap_or_default().to_string(),
                    answer: Answer::of(&Outcome::plain(gas)),
                }
            }
            Err(outcome) => Quote {
                gas_limit: None,
                fee: Amount::ZERO.to_string(),
                answer: Answer::of(&outcome),
            },
        })
    }

    /// Whether the user has what this takes, apart from the fee.
    fn check_balance(&self, action: &Action) -> Result<(), JsError> {
        let account = self.node.account(self.address).map_err(storage_error)?;
        let available = account.balance.checked_sub(self.pending()?.reserved);
        if available.unwrap_or_default() < action.value() {
            return Err(fail("insufficient_balance"));
        }
        Ok(())
    }

    /// Expected price per gas right now.
    fn price(&self) -> Result<Amount, JsError> {
        let Fee { max, tip } = self.fee()?;
        Ok(self.node.base_fee().checked_add(tip).unwrap_or(max))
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

    fn transactions_of(&self, block: &Block) -> Result<Vec<TransactionView>, JsError> {
        let outcomes = self.node.outcomes(block).map_err(storage_error)?;
        let transactions = block.transactions.iter().zip(&outcomes);
        transactions
            .map(|(tx, outcome)| self.describe(&tx.body, Some(&place_in(block, outcome))))
            .collect()
    }

    /// The description of a token, which takes a while to read. Also `None` if the budget
    /// for that is used up.
    fn token(&self, address: Address) -> Result<Option<TokenView>, JsError> {
        let mut tokens = self.tokens.borrow_mut();
        let token = match tokens.get(&address) {
            Some(token) => token,
            None => {
                let left = self.budget.get();
                if left < TOKEN_GAS {
                    self.is_partial.set(true);
                    return Ok(None);
                }
                let (token, gas) = self.node.token(address).map_err(storage_error)?;
                self.budget.set(left.saturating_sub(gas));
                tokens.entry(address).or_insert(token)
            }
        };
        Ok(token.as_ref().map(|token| TokenView {
            address: address.to_string(),
            name: token.name.clone(),
            symbol: token.symbol.clone(),
            decimals: token.decimals,
        }))
    }

    /// `None` also if the balance is zero and `or_zero` is not set.
    fn balance_in(&self, address: Address, or_zero: bool) -> Result<Option<TokenBalance>, JsError> {
        let units = self.node.token_balance(address, self.address);
        let (units, gas) = units.map_err(storage_error)?;
        self.budget.set(self.budget.get().saturating_sub(gas));
        let Some(units) = units.filter(|units| or_zero || *units != [0; 32]) else {
            return Ok(None);
        };
        let token = self.token(address)?;
        Ok(token.map(|token| TokenBalance {
            token,
            units: units_text(&units),
        }))
    }

    /// Payments of tokens in the order in which they have happened, and whether there are
    /// more. If there are too many, those of the user and of different tokens come first:
    /// any contract can write logs that look like payments.
    fn payments_in(&self, logs: &[Log]) -> Result<(Vec<TokenPayment>, bool), JsError> {
        let transfers: Vec<_> = logs.iter().filter_map(TokenTransfer::read).collect();
        let mut places = in_turns(transfers.iter().map(|transfer| &transfer.token));
        places.sort_by_key(|place| {
            let transfer = &transfers[*place];
            transfer.from != self.address && transfer.to != self.address
        });
        let mut payments = Vec::new();
        // Of old transactions, only so many logs are kept
        let mut is_cut = logs.len() == MAX_LOGS;
        for place in places {
            let transfer = &transfers[place];
            let Some(token) = self.token(transfer.token)? else {
                continue;
            };
            if payments.len() == MAX_TOKENS {
                is_cut = true;
                break;
            }
            let payment = TokenPayment {
                token,
                from: transfer.from.to_string(),
                to: transfer.to.to_string(),
                units: units_text(&transfer.units),
            };
            payments.push((place, payment));
        }
        payments.sort_by_key(|(place, _)| *place);
        let payments = payments.into_iter().map(|(_, payment)| payment);
        Ok((payments.collect(), is_cut))
    }

    fn describe(
        &self,
        body: &TransactionBody,
        place: Option<&Place<'_>>,
    ) -> Result<TransactionView, JsError> {
        let genesis = self.node.genesis();
        let receipt = place.map(|at| &at.outcome.receipt);
        let fee = place.and_then(|at| paid_fee(body, at.base_fee, at.outcome.receipt.gas_used));
        let price = place.and_then(|at| gas_price(body, at.base_fee));
        let to = receiver(body).or(place.and_then(|at| at.outcome.created));
        let (tokens, more_tokens) = receipt.map_or(Ok(Default::default()), |receipt| {
            self.payments_in(&receipt.logs)
        })?;
        Ok(TransactionView {
            id: hex(&body.id()),
            height: place.map(|at| at.height),
            time: place.map(|at| genesis.slot_time(at.slot)),
            kind: kind(body),
            selector: match &body.action {
                Action::Call { input, .. } => selector(input),
                _ => None,
            },
            from: body.sender.to_string(),
            to: to.map(|to| to.to_string()),
            value: body.action.value().to_string(),
            targets: match &body.action {
                Action::Stake(StakeAction::Delegate { targets }) => targets
                    .iter()
                    .map(|(to, amount)| (to.to_string(), amount.to_string()))
                    .collect(),
                _ => Vec::new(),
            },
            returned: match &body.action {
                Action::Stake(StakeAction::Undelegate { amount, .. }) if place.is_none() => *amount,
                Action::Stake(_) => place.and_then(|at| {
                    let units = at.outcome.output.as_slice().try_into().ok()?;
                    Some(Amount::from_units(u128::from_be_bytes(units)))
                }),
                _ => None,
            }
            .map(|amount| amount.to_string()),
            steps: (body.action.steps().unwrap_or_default().iter())
                .map(|step| StepView {
                    to: step.to.to_string(),
                    value: step.value.to_string(),
                    selector: selector(&step.input),
                    input: hex(&step.input),
                })
                .collect(),
            sponsor: body.action.sponsor().map(|sponsor| sponsor.to_string()),
            permissions: Permissions::of(&body.action),
            nonce: body.nonce,
            failed: receipt.is_some_and(|receipt| !receipt.success),
            tokens,
            more_tokens,
            fee: fee.map(|fee| fee.to_string()),
            gas_price: price.map(|price| price.to_string()),
            dispersed: self.dispersed(body)?,
        })
    }

    fn dispersed(&self, body: &TransactionBody) -> Result<Option<DispersalView>, JsError> {
        let Some(dispersal) = dispersal(body) else {
            return Ok(None);
        };
        let token = match dispersal.token {
            Some(address) => match self.token(address)? {
                Some(token) => Some(token),
                None => return Ok(None),
            },
            None => None,
        };
        let payments = dispersal.payments.iter().map(|(to, units)| {
            let amount = match (&token, units.split_last_chunk::<16>()) {
                (None, Some((_, low))) => Amount::from_units(u128::from_be_bytes(*low)).to_string(),
                _ => units_text(units),
            };
            (to.to_string(), amount)
        });
        Ok(Some(DispersalView {
            payments: payments.collect(),
            token,
        }))
    }

    /// The payments of the calls that a block has made by itself, one for each. If it
    /// has only moved tokens, one without KISI.
    fn describe_calls(&self, own: &OwnCalls) -> Result<Vec<TransactionView>, JsError> {
        let mut payments: Vec<_> = own.payments.iter().copied().map(Some).collect();
        if payments.is_empty() {
            payments.push(None);
        }
        let (mut tokens, more_tokens) = self.payments_in(&own.logs)?;
        let views = payments.into_iter().enumerate().map(|(place, payment)| {
            let (contract, amount) = payment.unwrap_or((SYSTEM_SENDER, Amount::ZERO));
            let id = hex(&own.id);
            TransactionView {
                // Every row of a list needs its own
                id: if place == 0 {
                    id
                } else {
                    format!("{id}-{place}")
                },
                height: Some(own.height),
                time: Some(self.node.genesis().slot_time(own.slot)),
                kind: "automatic",
                selector: None,
                from: contract.to_string(),
                to: payment.map(|_| self.address.to_string()),
                value: amount.to_string(),
                targets: Vec::new(),
                returned: None,
                steps: Vec::new(),
                sponsor: None,
                permissions: None,
                nonce: 0,
                failed: false,
                tokens: std::mem::take(&mut tokens),
                more_tokens: more_tokens && place == 0,
                fee: None,
                gas_price: None,
                dispersed: None,
            }
        });
        Ok(views.collect())
    }

    fn find_transaction(&self, id: &Hash) -> Result<Option<TransactionDetails>, JsError> {
        if let Some(tx) = self.node.waiting_transaction(id) {
            return Ok(Some(self.details(tx, None)?));
        }
        let store = self.node.store();
        let own = store.own_transactions().map_err(storage_error)?;
        let own = own.iter().find(|own| own.body.id() == *id);
        // Blocks on this device tell more than the notes about own transactions
        let heights = match own {
            Some(own) => own.height..=own.height,
            None => store.first_block().map_err(storage_error)?..=self.node.tip().height,
        };
        for height in heights.rev() {
            let Some(block) = store.block(height).map_err(storage_error)? else {
                break;
            };
            let position = block.transactions.iter().position(|tx| tx.body.id() == *id);
            if let Some(position) = position {
                let outcomes = self.node.outcomes(&block).map_err(storage_error)?;
                let place = place_in(&block, &outcomes[position]);
                let mut details = self.details(&block.transactions[position], Some(&place))?;
                details.position = Some((position + 1, block.transactions.len()));
                return Ok(Some(details));
            }
        }
        own.map(|own| self.body_details(&own.body, own.len as usize, Some(&self.place_of(own))))
            .transpose()
    }

    fn details(
        &self,
        tx: &Transaction,
        place: Option<&Place<'_>>,
    ) -> Result<TransactionDetails, JsError> {
        Ok(TransactionDetails {
            in_session: tx.signature.in_session().is_some(),
            signature: Some(signature_hex(&tx.signature)),
            public_key: tx.public_key.as_ref().map(key_hex),
            ..self.body_details(&tx.body, tx.encode().len(), place)?
        })
    }

    fn body_details(
        &self,
        body: &TransactionBody,
        len: usize,
        place: Option<&Place<'_>>,
    ) -> Result<TransactionDetails, JsError> {
        let input: &[u8] = match &body.action {
            Action::Call { input, .. } => input,
            Action::Create { init_code, .. } => init_code,
            _ => &[],
        };
        let outcome = place.map(|at| &at.outcome);
        let failed = outcome.filter(|outcome| !outcome.receipt.success);
        let logs = outcome.map_or(&[][..], |outcome| &outcome.receipt.logs);
        let logs = logs.iter().map(|log| LogView {
            address: log.address.to_string(),
            topics: log.topics.iter().map(|topic| hex(topic)).collect(),
            data: hex(&log.data),
        });
        let rules = place.map_or(self.next_rules(), |at| self.node.spec().rules_at(at.slot));
        let gas_size = rules.gas_per_byte * len as u64;
        let gas_start = required_gas(rules, &body.action, len).saturating_sub(gas_size);
        Ok(TransactionDetails {
            view: self.describe(body, place)?,
            chain_id: body.chain_id,
            bytes: len,
            gas_used: outcome.map_or_else(
                || intrinsic_gas(self.next_rules(), len),
                |outcome| outcome.receipt.gas_used,
            ),
            gas_limit: body.gas_limit,
            gas_start,
            gas_size,
            input: hex(input),
            logs: logs.collect(),
            reason: failed.and_then(|outcome| revert_reason(&outcome.output)),
            output: failed.map_or_else(String::new, |outcome| hex(&outcome.output)),
            max_fee: body.max_fee_per_gas.to_string(),
            max_tip: body.max_tip_per_gas.to_string(),
            base_fee: place.map(|at| at.base_fee.to_string()),
            slot: place.map(|at| at.slot),
            position: None,
            in_session: false,
            signature: None,
            public_key: None,
        })
    }

    fn place_of<'a>(&self, own: &'a OwnTransaction) -> Place<'a> {
        let rules = self.node.spec().rules_at(own.slot);
        let plain = || Outcome::plain(intrinsic_gas(rules, own.len as usize));
        Place {
            height: own.height,
            slot: own.slot,
            base_fee: own.base_fee,
            outcome: match &own.outcome {
                Some(outcome) => Cow::Borrowed(outcome),
                None => Cow::Owned(plain()),
            },
        }
    }
}

impl Answer {
    fn of(outcome: &Outcome) -> Self {
        let success = outcome.receipt.success;
        Self {
            success,
            output: hex(&outcome.output),
            reason: if success {
                None
            } else {
                revert_reason(&outcome.output)
            },
        }
    }
}

fn place_in<'a>(block: &Block, outcome: &'a Outcome) -> Place<'a> {
    Place {
        height: block.header.height,
        slot: block.header.slot,
        base_fee: block.header.base_fee,
        outcome: Cow::Borrowed(outcome),
    }
}

fn read_action(to: Option<String>, amount: &str, input: &str) -> Result<Action, JsError> {
    let value: Amount = amount.parse().map_err(|_| fail("bad_amount"))?;
    let input = unhex_vec(input).ok_or_else(|| fail("bad_input"))?;
    Ok(match to {
        Some(to) => Action::Call {
            to: wallet::parse_address(&to)?,
            value,
            input,
        },
        None => Action::Create {
            value,
            init_code: input,
        },
    })
}

fn read_stake(request: &str) -> Result<Action, JsError> {
    let request = serde_json::from_str(request).map_err(|_| fail("bad_input"))?;
    let amount = |text: String| text.parse::<Amount>().map_err(|_| fail("bad_amount"));
    Ok(Action::Stake(match request {
        StakeRequest::Delegate(targets) => {
            let targets = targets
                .into_iter()
                .map(|(validator, value)| Ok((wallet::parse_address(&validator)?, amount(value)?)));
            let mut targets = targets.collect::<Result<Vec<_>, JsError>>()?;
            targets.sort();
            StakeAction::Delegate { targets }
        }
        StakeRequest::Undelegate(validator, value) => StakeAction::Undelegate {
            validator: wallet::parse_address(&validator)?,
            amount: value.map(amount).transpose()?,
        },
        StakeRequest::Withdraw => StakeAction::Withdraw,
        StakeRequest::Register(commission, value) => StakeAction::Register {
            commission,
            amount: amount(value)?,
        },
    }))
}

fn selector(input: &[u8]) -> Option<String> {
    input.first_chunk::<4>().map(|name| hex(name))
}

fn units_text(units: &Hash) -> String {
    format!("0x{}", hex(units))
}

/// The EVM does not even try such a call.
fn call_error(error: CallError) -> JsError {
    match error {
        CallError::Rejected(_) => fail("rejected"),
        CallError::Storage(error) => storage_error(error),
    }
}

/// Without the byte that names the kind, which people compare with other tools.
fn signature_hex(signature: &Signature) -> String {
    match signature {
        Signature::MlDsa44(bytes) => hex(&bytes[..]),
        other => hex(&borsh::to_vec(other).expect("it fits into memory")),
    }
}

/// Transactions of this wallet are signed with the key of the account.
fn witness(first: bool) -> Witness {
    Witness::of_account(first)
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
        SubmitError::Invalid(Invalid::Stake(error)) => match error {
            StakeError::NotSupported => "no_stakes",
            StakeError::AmountTooSmall => "stake_too_small",
            StakeError::TooManyEntries => "too_many_stakes",
            StakeError::Banned => "validator_banned",
            StakeError::UnknownValidator => "unknown_validator",
            StakeError::NotDelegated => "not_delegated",
            StakeError::NothingToWithdraw => "nothing_to_withdraw",
            StakeError::AlreadyValidator => "already_validator",
            StakeError::StakeTooLow => "stake_too_low",
            StakeError::ListFull => "validators_full",
            StakeError::KeyReplaced => "key_replaced",
            StakeError::CommissionRaised => "commission_raised",
            _ => "rejected",
        },
        SubmitError::Invalid(Invalid::Session(error)) => match error {
            SessionError::NotSupported => "no_sessions",
            SessionError::NotOpen => "session_over",
            SessionError::WrongTime => "session_time",
            SessionError::TooMany => "too_many_sessions",
            SessionError::TooManyTargets => "rejected",
            SessionError::NotAllowed => "session_not_allowed",
            SessionError::LimitReached => "session_limit",
        },
        SubmitError::Pool(PoolError::TooManyFromSender) => "too_many_waiting",
        SubmitError::Pool(PoolError::Full) => "pool_full",
        SubmitError::Storage(error) => return storage_error(error),
        SubmitError::Invalid(_) | SubmitError::Pool(_) | SubmitError::TooLargeForBlock => {
            "rejected"
        }
    })
}

fn base_of(node: &Node<RecentStore>) -> anyhow::Result<u64> {
    Ok(node.store().base()?.map_or(0, |base| base.height))
}

/// Queues the transactions of the user that were not in a block yet.
fn send_again(node: &mut Node<RecentStore>) -> Result<(), JsError> {
    for tx in node.store().kept_waiting().map_err(storage_error)? {
        let id = tx.body.id();
        match node.submit(tx) {
            Ok(_) | Err(SubmitError::Invalid(InvalidTransaction::NonceTooHigh { .. })) => {}
            Err(SubmitError::Storage(error)) => return Err(storage_error(error)),
            // Replaced, or included while this node was not looking
            Err(_) => node.store_mut().drop_waiting(&id),
        }
    }
    Ok(())
}
