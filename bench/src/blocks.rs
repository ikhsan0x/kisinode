//! How long whole blocks take that do as much of one thing as their gas allows.
//!
//! The slowest one decides how high the gas limit of the network can be. Every
//! round makes a new block, so storage slots are read and written for the first
//! time, as in a real block. See docs/BENCHMARK.md.

use anyhow::{Context, Result, ensure};
use kisi_chain::Storage;
use kisi_core::{
    Action, Address, Amount, ChainSpec, Genesis, Rules, Transaction, TransactionBody, Upgrade,
    block::Header,
    crypto::{Domain, Hash, MlDsa44, OneTimeKeys, SecretKey, SignatureScheme, sha3_256},
    evm::MAX_CALL_GAS,
    ledger::{build_block, genesis_block, verify_block},
    session::SessionAction,
};
use serde::Serialize;

/// Gas that results are given for: a full block from the next upgrade on.
pub const BLOCK_GAS: u64 = 60_000_000;
/// Payments with small signatures that fill a block of 100 KB.
const SESSION_PAYMENTS: u64 = 180;
/// Slots that exist before the first measurement.
const SLOTS: u64 = 20_000;
/// Places where a contract can start to work without meeting an earlier round.
const STEP: u64 = 1 << 32;
/// The new prices apply from here on. The first slots are cheaper to fill before.
const EXTENDED: u64 = 100;
/// Belongs to the only account, which is also the validator.
const KEY: [u8; 32] = [7; 32];
const MIN_ROUNDS: usize = 3;
const MAX_ROUNDS: usize = 30;

/// What one block does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Work {
    /// As many transfers as fit into the size of a block, whatever the gas.
    Transfers,
    /// The same with keys of a session, of which more fit.
    SessionPayments,
    Add,
    Mulmod,
    Divide,
    Exp,
    Jump,
    Copy,
    HashShort,
    HashLong,
    Log,
    TransientStore,
    ReadSlot,
    ReadAccount,
    ReadBlockId,
    NewSlot,
    ChangeSlot,
    ClearSlot,
    CallEmpty,
    CallContract,
    DeployLarge,
    DeployInit,
    Ecrecover,
    Sha256,
    Ripemd,
    Identity,
    ModexpShort,
    ModexpLong,
    Bn254Add,
    Bn254Multiply,
    Bn254Pairing,
    Blake2,
    MlDsa,
    AccountSignature,
}

impl Work {
    pub const ALL: [Self; 34] = [
        Self::Transfers,
        Self::SessionPayments,
        Self::Add,
        Self::Mulmod,
        Self::Divide,
        Self::Exp,
        Self::Jump,
        Self::Copy,
        Self::HashShort,
        Self::HashLong,
        Self::Log,
        Self::TransientStore,
        Self::ReadSlot,
        Self::ReadAccount,
        Self::ReadBlockId,
        Self::NewSlot,
        Self::ChangeSlot,
        Self::ClearSlot,
        Self::CallEmpty,
        Self::CallContract,
        Self::DeployLarge,
        Self::DeployInit,
        Self::Ecrecover,
        Self::Sha256,
        Self::Ripemd,
        Self::Identity,
        Self::ModexpShort,
        Self::ModexpLong,
        Self::Bn254Add,
        Self::Bn254Multiply,
        Self::Bn254Pairing,
        Self::Blake2,
        Self::MlDsa,
        Self::AccountSignature,
    ];

    /// Whether its size fills the block, and not its gas.
    pub fn is_large(self) -> bool {
        matches!(self, Self::Transfers | Self::SessionPayments)
    }
}

/// One kind of block. Times are in milliseconds.
#[derive(Clone, Debug, Serialize)]
pub struct BlockTimes {
    pub work: Work,
    /// Used by the block that was measured. Everything below belongs to it.
    pub gas: u64,
    /// Checking the block, which every node does. The fastest round, because other
    /// programs can only make it slower.
    pub check_ms: f64,
    pub check_median_ms: f64,
    /// Handing the result to the storage, and deleting the versions that nobody needs
    /// any more. In a browser, that is only its memory. The median of all rounds.
    pub store_ms: f64,
    /// The two votes that a validator saves before it stores a block. The second one
    /// holds the whole block. The median of all rounds.
    pub votes_ms: f64,
    /// Bytes that have to be written for the state, tree included.
    pub state_bytes: u64,
    /// Records that hold those bytes.
    pub state_entries: usize,
    /// How much larger the state is for good, once older versions of it are gone.
    /// Everybody keeps this.
    pub growth_bytes: i64,
    /// Bytes of results and events. Only servers keep them for good.
    pub result_bytes: u64,
    pub rounds: usize,
}

impl BlockTimes {
    /// Time to check a block with this much gas.
    pub fn check_for(&self, gas: u64) -> f64 {
        self.check_ms * gas as f64 / self.gas as f64
    }
}

/// A chain of its own with one contract for every kind of work.
pub struct Blocks<S> {
    spec: ChainSpec,
    store: S,
    tip: Header,
    key: SecretKey,
    sender: Address,
    nonce: u64,
    /// Different in every transaction, so that none touches what another one did.
    next_start: u64,
    /// The slots that were filled first and not cleared yet.
    next_clear: u64,
    filled: Address,
    /// Whether the old rules are over.
    is_ready: bool,
    /// Called after every measured block, for a caller that keeps the data elsewhere.
    pub after_round: Box<dyn FnMut(&mut S)>,
    /// See `keep_history`.
    history: u64,
}

impl<S: Storage> Blocks<S> {
    pub fn new(mut store: S) -> Result<Self> {
        let key = SecretKey::ml_dsa_44(&KEY);
        let sender = Address::from_first_key(&key.public_key());
        let genesis = Genesis {
            chain_id: 5_474,
            start_time: 0,
            // The transactions decide how much gas a block has, not the rules
            rules: Rules {
                gas_limit: 4_000_000_000,
                gas_target: 4_000_000_000,
                ..Rules::default()
            },
            community_pool: Address::from_bytes([0xcc; 20]),
            validators: vec![key.public_key()],
            balances: vec![(sender, "1000000".parse()?)],
            nonces: vec![],
        };
        let upgrades = vec![
            Upgrade {
                slot: 1,
                contracts: true,
                ..Upgrade::default()
            },
            Upgrade {
                slot: EXTENDED,
                extended: true,
                ..Upgrade::default()
            },
        ];
        let spec = ChainSpec::new(genesis, upgrades)?;
        let (tip, update) = genesis_block(&spec, &store)?;
        store.append_genesis(&tip, update)?;
        let mut blocks = Self {
            spec,
            store,
            tip,
            key,
            sender,
            nonce: 0,
            next_start: STEP,
            next_clear: 0,
            filled: Address::from_bytes([0; 20]),
            is_ready: false,
            after_round: Box::new(|_| ()),
            history: 0,
        };
        blocks.fill()?;
        ensure!(blocks.tip.slot < EXTENDED, "there were too many blocks");
        blocks.is_ready = true;
        Ok(blocks)
    }

    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    /// Keeps the old versions of this many blocks before they are deleted, as a node
    /// does for [`Storage::KEPT_STATES`] blocks. So every measured block deletes what
    /// a block of the same kind left long ago, and not what was written a moment
    /// before. Takes this many blocks more for every kind of work.
    pub fn keep_history(&mut self, blocks: u64) {
        self.history = blocks;
    }

    fn next_slot(&self) -> u64 {
        let first = if self.is_ready { EXTENDED } else { 0 };
        first.max(self.tip.slot + 1)
    }

    /// Runs blocks with about `gas` for `budget_ms`, but at least three. `now_ms` is
    /// any clock that only goes forward.
    pub fn measure(
        &mut self,
        work: Work,
        gas: u64,
        budget_ms: f64,
        now_ms: &impl Fn() -> f64,
    ) -> Result<BlockTimes> {
        let contract = match work {
            Work::Transfers | Work::SessionPayments => None,
            Work::ChangeSlot | Work::ClearSlot => Some(self.filled),
            _ => Some(self.deploy(&code(work))?),
        };
        let input = input(work);
        if self.history > 0 {
            self.store.prune_state(self.tip.height)?;
            // Clearing needs full slots, so changing them comes before
            let before = match work {
                Work::ClearSlot => Work::ChangeSlot,
                work => work,
            };
            let input = self::input(before);
            for _ in 0..self.history {
                let txs = self.txs(before, contract, gas, &input)?;
                self.add(txs)?;
            }
        }
        let started = now_ms();
        let mut checks = Vec::new();
        let mut best: Option<BlockTimes> = None;
        let (mut stores, mut votes) = (Vec::new(), Vec::new());
        // Every slot can be cleared only once
        let most = match work {
            Work::ClearSlot => ((SLOTS * 9_000 / gas.max(1)) as usize).min(MAX_ROUNDS),
            _ => MAX_ROUNDS,
        };
        while checks.len() < MIN_ROUNDS || (now_ms() - started < budget_ms && checks.len() < most) {
            let txs = self.txs(work, contract, gas, &input)?;
            let count = txs.len();
            let slot = self.next_slot();
            let new = build_block(&self.spec, &self.tip, &self.store, slot, txs)?;
            ensure!(new.block.transactions.len() == count, "{:?}", new.rejected);
            let block = new.block;

            let before = now_ms();
            let result = verify_block(&self.spec, &self.tip, &self.store, &block)?;
            let check_ms = now_ms() - before;

            for outcome in &result.outcomes {
                let reason = String::from_utf8_lossy(&outcome.output);
                ensure!(outcome.receipt.success, "{work:?} failed: {reason}");
            }
            let update = &result.update;
            let nodes = update
                .nodes
                .iter()
                .map(|(key, node)| key.len() + node.len());
            let values = update.values.iter();
            let values = values.map(|(_, value)| 40 + value.as_ref().map_or(0, Vec::len));
            let state_bytes = (nodes.sum::<usize>() + values.sum::<usize>()) as u64;
            let mut replaced = 0;
            for key in &update.stale_nodes {
                replaced += self
                    .store
                    .node(key)?
                    .map_or(0, |node| key.len() + node.len());
            }
            for (key, value) in &update.values {
                let old = self.store.value(key, self.tip.height)?;
                replaced += old.map_or(0, |old| 40 + old.len());
                // The mark of a deletion disappears together with the old value
                replaced += if value.is_none() { 40 } else { 0 };
            }
            let state_entries = update.nodes.len() + update.values.len();
            let growth_bytes = state_bytes as i64 - replaced as i64;
            let result_bytes = borsh::to_vec(&result.outcomes)?.len() as u64;
            let gas = result.outcomes.iter().map(|o| o.receipt.gas_used).sum();

            // As long as a real vote on a block, and then one with the block it locks on
            let ballot = borsh::to_vec(&block)?;
            let before = now_ms();
            self.store.save_ballot(&ballot[..ballot.len().min(200)])?;
            self.store.save_ballot(&ballot)?;
            votes.push(now_ms() - before);

            let oldest = block.header.height.saturating_sub(self.history);
            let before = now_ms();
            // Old states would pile up, which no real node does
            self.store
                .append_and_prune(&block, None, result, Some(oldest))?;
            stores.push(now_ms() - before);
            self.tip = block.header;
            self.nonce += count as u64;
            (self.after_round)(&mut self.store);

            checks.push(check_ms);
            if best.as_ref().is_none_or(|best| check_ms < best.check_ms) {
                best = Some(BlockTimes {
                    work,
                    gas,
                    check_ms,
                    check_median_ms: 0.0,
                    store_ms: 0.0,
                    votes_ms: 0.0,
                    state_bytes,
                    state_entries,
                    growth_bytes,
                    result_bytes,
                    rounds: 0,
                });
            }
        }
        let median = |times: &mut Vec<f64>| {
            times.sort_by(f64::total_cmp);
            times[times.len() / 2]
        };
        let mut best = best.context("no round has run")?;
        best.check_median_ms = median(&mut checks);
        best.store_ms = median(&mut stores);
        best.votes_ms = median(&mut votes);
        best.rounds = checks.len();
        Ok(best)
    }

    /// The transactions of one block of this kind.
    fn txs(
        &mut self,
        work: Work,
        contract: Option<Address>,
        gas: u64,
        input: &[u8],
    ) -> Result<Vec<Transaction>> {
        Ok(match contract {
            Some(contract) => self.calls(contract, work, gas, input),
            None if work == Work::SessionPayments => self.session_payments()?,
            None => self.transfers(),
        })
    }

    fn sign(&self, nonce: u64, gas_limit: u64, action: Action) -> Transaction {
        let body = self.body(nonce, gas_limit, action);
        Transaction::sign(body, &self.key, nonce == 0, &[0; 32])
    }

    fn body(&self, nonce: u64, gas_limit: u64, action: Action) -> TransactionBody {
        TransactionBody {
            chain_id: self.spec.genesis().chain_id,
            nonce,
            sender: self.sender,
            gas_limit,
            max_fee_per_gas: Amount::from_units(1_000_000_000),
            max_tip_per_gas: Amount::ZERO,
            action,
        }
    }

    fn transfers(&self) -> Vec<Transaction> {
        let one = |i: u64| {
            let mut to = [0x11; 20];
            to[..8].copy_from_slice(&(self.nonce + i).to_be_bytes());
            let action = Action::Call {
                to: Address::from_bytes(to),
                value: Amount::ONE_KISI,
                input: vec![],
            };
            self.sign(self.nonce + i, 2_000_000, action)
        };
        (0..38).map(one).collect()
    }

    /// A new session every time, since each of its keys works only once.
    fn session_payments(&mut self) -> Result<Vec<Transaction>> {
        let number = self.nonce;
        let seed = sha3_256(&[&number.to_le_bytes()]);
        let keys = OneTimeKeys::new(seed, self.sender.as_bytes(), number);
        let open = Action::Session(SessionAction::Open {
            root: keys.root(),
            expires: self.spec.genesis().slot_time(self.next_slot() + 1_000),
            limit: Amount::ONE_KISI,
            payments: true,
            targets: vec![],
        });
        self.add(vec![self.sign(number, 2_000_000, open)])?;
        let one = |i: u64| {
            let action = Action::Call {
                // Somebody who has an account already
                to: self.spec.genesis().community_pool,
                value: Amount::from_units(1),
                input: vec![],
            };
            let body = self.body(self.nonce + i, 200_000, action);
            Transaction::sign_in_session(body, &keys, number).context("no key is left")
        };
        (0..SESSION_PAYMENTS).map(one).collect()
    }

    /// Calls that use `gas` together. Each starts at a place of its own.
    fn calls(&mut self, to: Address, work: Work, gas: u64, input: &[u8]) -> Vec<Transaction> {
        let (gas, count) = match work {
            // One contract of the largest size needs more than a call may work, but most
            // of it is for new data
            Work::DeployLarge => (gas.max(30_000_000), 1),
            _ => (gas, gas.div_ceil(MAX_CALL_GAS)),
        };
        let limit = gas / count;
        (0..count)
            .map(|i| {
                let start = match work {
                    // Slots that are there already, and none twice
                    Work::ChangeSlot | Work::ClearSlot => {
                        let start = self.next_clear;
                        self.next_clear += limit / 9_000 + 1;
                        start % SLOTS + 1
                    }
                    _ => {
                        self.next_start += STEP;
                        self.next_start
                    }
                };
                let value = u64::from(work == Work::ChangeSlot) * (self.nonce + i + 2);
                let mut data = [word(start), word(value)].concat();
                data.extend_from_slice(input);
                let action = Action::Call {
                    to,
                    value: Amount::ZERO,
                    input: data,
                };
                self.sign(self.nonce + i, limit, action)
            })
            .collect()
    }

    fn add(&mut self, txs: Vec<Transaction>) -> Result<Vec<Option<Address>>> {
        let count = txs.len();
        let slot = self.next_slot();
        let new = build_block(&self.spec, &self.tip, &self.store, slot, txs)?;
        ensure!(new.block.transactions.len() == count, "{:?}", new.rejected);
        let outcomes = &new.result.outcomes;
        ensure!(outcomes.iter().all(|o| o.receipt.success), "setup failed");
        let created = outcomes.iter().map(|outcome| outcome.created).collect();
        self.store.append(&new.block, None, new.result)?;
        self.tip = new.block.header;
        self.nonce += count as u64;
        Ok(created)
    }

    fn deploy(&mut self, code: &[u8]) -> Result<Address> {
        let action = Action::Create {
            value: Amount::ZERO,
            init_code: init_code(code),
        };
        let tx = self.sign(self.nonce, MAX_CALL_GAS, action);
        self.add(vec![tx])?[0].context("no contract was created")
    }

    /// Makes a contract with many full slots. It writes the second word of its input
    /// into one slot after the other.
    fn fill(&mut self) -> Result<()> {
        let contract = self.deploy(&looped(&[0x60, 0x20, 0x35, 0x81, 0x55], 1, 30_000))?;
        let per_call = 700;
        let mut first = 1;
        while first <= SLOTS + SLOTS / 4 {
            let calls = (0..20)
                .map(|i| {
                    let action = Action::Call {
                        to: contract,
                        value: Amount::ZERO,
                        input: [word(first + i * per_call), word(1)].concat(),
                    };
                    self.sign(self.nonce + i, MAX_CALL_GAS, action)
                })
                .collect();
            self.add(calls)?;
            first += 20 * per_call;
        }
        self.filled = contract;
        Ok(())
    }
}

fn word(number: u64) -> Hash {
    let mut word = [0; 32];
    word[24..].copy_from_slice(&number.to_be_bytes());
    word
}

/// Code that returns `code` as the new contract.
fn init_code(code: &[u8]) -> Vec<u8> {
    let len = (code.len() as u16).to_be_bytes();
    let mut init = vec![0x61, len[0], len[1], 0x80, 0x60, 12, 0x5f, 0x39, 0x5f, 0xf3];
    init.extend([0, 0]);
    init.extend(code);
    init
}

/// A contract that repeats `body` until only `reserve` gas is left. `body` finds a
/// counter on the stack that starts with the first word of the input, and has to
/// leave it there. It goes up by one after each time.
///
/// The rest of the input, after two words, is at the start of the memory.
fn looped(body: &[u8], times: usize, reserve: u32) -> Vec<u8> {
    // CALLDATACOPY(0, 64, CALLDATASIZE - 64), then the counter
    let mut code = vec![0x60, 64, 0x36, 0x03, 0x60, 64, 0x5f, 0x37, 0x5f, 0x35];
    let start = code.len() as u8;
    code.push(0x5b);
    for _ in 0..times {
        code.extend_from_slice(body);
        // ADD(counter, 1)
        code.extend([0x60, 1, 0x01]);
    }
    let reserve = reserve.to_be_bytes();
    // JUMPI(start, GAS > reserve)
    code.extend([0x62, reserve[1], reserve[2], reserve[3]]);
    code.extend([0x5a, 0x11, 0x60, start, 0x57, 0x00]);
    code
}

/// STATICCALL of a built-in function with `len` bytes from the start of the memory.
fn calls_built_in(address: u16, len: usize, reserve: u32) -> Vec<u8> {
    let [_, a, b, c] = (len as u32).to_be_bytes();
    let [high, low] = address.to_be_bytes();
    let body = [
        0x5f, 0x5f, 0x62, a, b, c, 0x5f, 0x61, high, low, 0x5a, 0xfa, 0x50,
    ];
    // Fewer at once if they are expensive, so that little gas is left at the end
    let times = (400_000 / reserve).clamp(1, 20);
    looped(&body, times as usize, reserve * times + 20_000)
}

fn code(work: Work) -> Vec<u8> {
    let len = input(work).len();
    // Two large numbers, on top of the counter
    let numbers = |rest: &[u8]| {
        let mut body = vec![0x7f];
        body.extend([0xfd; 32]);
        body.push(0x7f);
        body.extend([0x9b; 32]);
        body.extend_from_slice(rest);
        body
    };
    match work {
        Work::Transfers | Work::SessionPayments => vec![],
        // DUP1 DUP1 ADD POP
        Work::Add => looped(&[0x80, 0x80, 0x01, 0x50], 200, 30_000),
        // MULMOD(counter, a, b)
        Work::Mulmod => looped(&numbers(&[0x82, 0x09, 0x50]), 100, 30_000),
        // SDIV(DUP2 is the counter)
        Work::Divide => looped(&numbers(&[0x05, 0x50]), 100, 30_000),
        Work::Exp => looped(&numbers(&[0x0a, 0x50]), 10, 60_000),
        // PUSH1 to a JUMPDEST right behind, over and over
        Work::Jump => looped(&[], 1, 30_000),
        // MCOPY(0, 32, 16384)
        Work::Copy => looped(&[0x61, 0x40, 0, 0x60, 32, 0x5f, 0x5e], 10, 60_000),
        // MSTORE(0, counter), then KECCAK256(0, 32)
        Work::HashShort => looped(&[0x80, 0x5f, 0x52, 0x60, 32, 0x5f, 0x20, 0x50], 100, 30_000),
        Work::HashLong => looped(&[0x61, 0x40, 0, 0x5f, 0x20, 0x50], 10, 80_000),
        // LOG0 with 8 KB
        Work::Log => looped(&[0x61, 0x20, 0, 0x5f, 0xa0], 1, 900_000),
        // TSTORE(counter, counter)
        Work::TransientStore => looped(&[0x80, 0x80, 0x5d], 50, 30_000),
        Work::ReadSlot => looped(&[0x80, 0x54, 0x50], 5, 40_000),
        Work::ReadAccount => looped(&[0x80, 0x31, 0x50], 5, 40_000),
        // BLOCKHASH(NUMBER - 2), since the last one needs no slot
        Work::ReadBlockId => looped(&[0x60, 2, 0x43, 0x03, 0x40, 0x50], 100, 30_000),
        Work::NewSlot => looped(&[0x80, 0x80, 0x55], 1, 260_000),
        // Both use the contract of `fill`
        Work::ChangeSlot | Work::ClearSlot => vec![],
        // STATICCALL of an address without code
        Work::CallEmpty => looped(
            &[0x5f, 0x5f, 0x5f, 0x5f, 0x61, 0xee, 0xee, 0x5a, 0xfa, 0x50],
            20,
            30_000,
        ),
        // The contract calls itself without any gas to speak of, which ends at once
        Work::CallContract => looped(
            &[0x5f, 0x5f, 0x5f, 0x5f, 0x30, 0x60, 50, 0xfa, 0x50],
            20,
            30_000,
        ),
        // CREATE of 24 KB of code, which starts with the counter and so is always new:
        // MSTORE(0, counter << 192), MSTORE8s of an init code behind it
        Work::DeployLarge => {
            let mut body = Vec::new();
            // Init code: RETURN(0, 24576), whose memory is empty except for GAS
            body.push(0x7f);
            let mut init = [0; 32];
            init[..8].copy_from_slice(&[0x5a, 0x5f, 0x52, 0x61, 0x60, 0x00, 0x5f, 0xf3]);
            body.extend(init);
            body.extend([0x5f, 0x52]);
            // POP(CREATE(0, 0, 32))
            body.extend([0x60, 32, 0x5f, 0x5f, 0xf0, 0x50]);
            looped(&body, 1, 5_100_000)
        }
        // CREATE with 48 KB of init code that stops at once
        Work::DeployInit => looped(&[0x62, 0, 0xc0, 0, 0x5f, 0x5f, 0xf0, 0x50], 1, 400_000),
        Work::Ecrecover => calls_built_in(1, len, 65_000),
        Work::Sha256 => calls_built_in(2, len, 9_000),
        Work::Ripemd => calls_built_in(3, len, 80_000),
        Work::Identity => calls_built_in(4, len, 2_000),
        Work::ModexpShort => calls_built_in(5, len, 5_000),
        Work::ModexpLong => calls_built_in(5, len, 270_000),
        Work::Bn254Add => calls_built_in(6, len, 2_000),
        Work::Bn254Multiply => calls_built_in(7, len, 31_000),
        Work::Bn254Pairing => calls_built_in(8, len, 345_000),
        Work::Blake2 => calls_built_in(9, len, 210_000),
        Work::MlDsa => calls_built_in(0x4b01, len, 36_000),
        Work::AccountSignature => calls_built_in(0x4b02, len, 39_000),
    }
}

/// What the contract finds in its memory.
fn input(work: Work) -> Vec<u8> {
    let modexp = |base: usize, exponent: usize, modulus: usize| {
        let lengths = [base, exponent, modulus].map(|len| word(len as u64));
        let numbers = [vec![0xfd; base], vec![0xff; exponent], vec![0xfb; modulus]];
        [lengths.concat(), numbers.concat()].concat()
    };
    let point = [word(1), word(2)].concat();
    match work {
        Work::Ecrecover => unhex(
            "456e9aea5e197a1f1af7a3e85a3212fa4049a3ba34c2289b4c860fc0b0c64ef3\
             000000000000000000000000000000000000000000000000000000000000001c\
             9242685bf161793cc25603c231bc2f568eb630ea16aa137d2664ac8038825608\
             4f8ae3bd7535248d0bd448298cc2e2071e56992d0774dc340c368ae950852ada",
        ),
        Work::Sha256 | Work::Ripemd | Work::Identity => vec![7; 10_000],
        Work::ModexpShort => modexp(32, 32, 32),
        Work::ModexpLong => modexp(256, 8, 256),
        Work::Bn254Add => point.repeat(2),
        Work::Bn254Multiply => [&point[..], &[0x5a; 32]].concat(),
        Work::Bn254Pairing => {
            let twist = unhex(
                "198e9393920d483a7260bfb731fb5d25f1aa493335a9e71297e485b7aef312c2\
                 1800deef121f1e76426a00665e5c4479674322d4f75edadd46debd5cd992f6ed\
                 090689d0585ff075ec9e99ad690c3395bc4b313370b38ef355acdadcd122975b\
                 12c85ea5db8c6deb4aab71808dcb408fe3d1e7690c43d37b4ce6cc0166fa7daa",
            );
            [point, twist].concat()
        }
        Work::Blake2 => [&100_000u32.to_be_bytes()[..], &[7; 208], &[1]].concat(),
        Work::MlDsa => {
            let message = [7; 32];
            let key = MlDsa44::secret_key_from_seed(&[5; 32]);
            let signature = MlDsa44::sign(&key, Domain::Contract, &message, &[0; 32]);
            [&message[..], &signature, &MlDsa44::public_key_bytes(&key)].concat()
        }
        Work::AccountSignature => {
            let (key, message) = (SecretKey::ml_dsa_44(&KEY), [7; 32]);
            let mut input = vec![0; 12];
            input.extend(Address::from_first_key(&key.public_key()).as_bytes());
            input.extend(message);
            let signature = key.sign(Domain::Contract, &message, &[0; 32]);
            // Without the byte that names its kind
            input.extend(&borsh::to_vec(&signature).expect("it fits into memory")[1..]);
            input
        }
        _ => vec![],
    }
}

fn unhex(text: &str) -> Vec<u8> {
    kisi_chain::unhex_vec(text).expect("a constant")
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use kisi_chain::RecentStore;

    use super::*;

    #[test]
    fn every_kind_of_work_uses_its_gas() {
        let store = RecentStore::new(Address::from_bytes([0; 20]), 10);
        let mut blocks = Blocks::new(store).unwrap();
        let start = Instant::now();
        let now = || start.elapsed().as_secs_f64() * 1_000.0;
        for work in Work::ALL {
            let times = blocks.measure(work, 12_000_000, 0.0, &now).unwrap();
            let least = match work {
                Work::DeployLarge => 5,
                // Gets a part of its gas back
                Work::ClearSlot => 9,
                _ => 10,
            };
            assert!(times.gas > least * 1_000_000, "{times:?}");
            assert_eq!(times.rounds, MIN_ROUNDS);
            // The bytes tell whether it really did what its name says
            let new = [
                Work::Transfers,
                Work::NewSlot,
                Work::DeployLarge,
                Work::DeployInit,
            ];
            let grows = new.contains(&work);
            let shrinks = work == Work::ClearSlot;
            assert_eq!(times.growth_bytes > 8_000, grows, "{times:?}");
            assert_eq!(times.growth_bytes < -20_000, shrinks, "{times:?}");
            let writes = grows || shrinks || work == Work::ChangeSlot;
            assert_eq!(times.state_bytes > 20_000, writes, "{times:?}");
            assert_eq!(times.result_bytes > 80_000, work == Work::Log, "{times:?}");
        }
    }
}
