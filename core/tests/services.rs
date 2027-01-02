//! The contracts that every network has and the calls that blocks make by themselves,
//! kips/kip-10.md to kip-14.md, with the real gas prices. All money is counted after every
//! block. Runs natively; what is pinned also runs on wasm32.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

use kisi_core::{
    Action, Address, Amount, CREATEX, ChainSpec, Genesis, GenesisError, KISI_NAMES,
    KISI_RANDOM_HEIGHT, KISI_SCHEDULER, KISI_VRF, MULTI_SEND, Rules, Step, Transaction,
    TransactionBody, Upgrade,
    block::{Block, Header},
    crypto::{Hash, SecretKey, sha3_256},
    evm::{Log, Outcome, Trace, Tracer, keccak},
    ledger::{
        BlockOverride, BlockResult, Ledger, Override, SYSTEM_SENDER, Sandbox, Simulation,
        automatic_id, build_block_with, genesis_block, has_due_calls, next_base_fee, trace_block,
        validators_after, verify_block,
    },
    randomness::Links,
    staking::{StakeAction, StakingRules},
    state::MemoryStore,
    wallet::{Account, SeedPhrase},
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const CHAIN_ID: u64 = 5_474;
const START: u64 = 1_800_000_000;
const POOL: Address = Address::from_bytes([0xcc; 20]);
/// The upgrade with batches and random numbers, and the one with the services.
const EXTENDED: u64 = 10;
const SERVICES: u64 = 20;
/// The one with KIP-20, in `revised.rs`.
const REVISED: u64 = 25;
/// The first block of every test.
const ACTIVE: u64 = 30;
const PERIOD: u64 = 1_000;
/// Accounts 0 to 3 are appointed validators, the others have money.
const VALIDATORS: [u32; 4] = [0, 1, 2, 3];
const USER: u32 = 4;
const USERS: u32 = 36;
const YEAR_SLOTS: u64 = 365 * 14_400;

/// Whether this file runs as a part of `revised.rs`, with the rules of kips/kip-20.md.
fn is_revised() -> bool {
    module_path!().contains("revised")
}

/// The smallest gas limit that a network can have.
fn smallest_block() -> u64 {
    if is_revised() { 45_000_000 } else { 30_000_000 }
}

fn kisi(text: &str) -> Amount {
    text.parse().unwrap()
}

fn account(index: u32) -> &'static Account {
    static ACCOUNTS: OnceLock<Vec<Account>> = OnceLock::new();
    let accounts = ACCOUNTS.get_or_init(|| {
        let phrase = SeedPhrase::from_entropy(&[5; 32]);
        (0..USER + USERS)
            .map(|i| Account::new(&phrase, i, 0))
            .collect()
    });
    &accounts[index as usize]
}

fn secret(index: u32) -> SecretKey {
    Account::new(&SeedPhrase::from_entropy(&[5; 32]), index, 0).into_key()
}

fn address(index: u32) -> Address {
    account(index).address()
}

fn word(number: u128) -> Hash {
    let mut word = [0; 32];
    word[16..].copy_from_slice(&number.to_be_bytes());
    word
}

fn address_word(address: Address) -> Hash {
    let mut word = [0; 32];
    word[12..].copy_from_slice(address.as_bytes());
    word
}

/// A `bytes32` of up to 32 characters, padded with zeros.
fn name(text: &str) -> Hash {
    let mut word = [0; 32];
    word[..text.len()].copy_from_slice(text.as_bytes());
    word
}

fn number(word: &[u8]) -> u128 {
    assert!(word[..16].iter().all(|b| *b == 0), "too large");
    u128::from_be_bytes(word[16..32].try_into().unwrap())
}

fn selector(signature: &str) -> Vec<u8> {
    keccak(signature.as_bytes())[..4].to_vec()
}

fn call(signature: &str, arguments: &[Hash]) -> Vec<u8> {
    let mut input = selector(signature);
    arguments.iter().for_each(|word| input.extend(word));
    input
}

fn padded(input: &mut Vec<u8>, bytes: &[u8]) {
    input.extend(word(bytes.len() as u128));
    input.extend(bytes);
    input.resize(input.len() + (32 - bytes.len() % 32) % 32, 0);
}

/// Init code for a contract with this code.
fn deployed(code: &[u8]) -> Vec<u8> {
    let len = (code.len() as u16).to_be_bytes();
    let mut init = vec![0x61, len[0], len[1], 0x80, 0x60, 10, 0x5f, 0x39, 0x5f, 0xf3];
    init.extend(code);
    init
}

/// What a requester does when it gets its numbers, or a target when it is called.
const QUIET: &[u8] = &[0x00];
/// Uses all the gas that it gets.
const BURN: &[u8] = &[0xfe];
/// Logs the gas that it has at the start.
const RECORD: &[u8] = &[0x5a, 0x5f, 0x52, 0x60, 0x20, 0x5f, 0xa0, 0x00];
const FAIL: &[u8] = &[0x5f, 0x5f, 0xfd];
/// What RECORD has used before it asks: the dispatch of the forwarder.
const BEFORE_RECORD: u64 = 120;

/// A contract that passes everything on to `system`, so that it can ask for numbers and
/// claim refunds. When `system` calls it, it does `behaviour`, unless that is only money.
fn forwarder(system: Address, behaviour: &[u8]) -> Vec<u8> {
    fn jump(code: &mut Vec<u8>, to: &mut Vec<usize>) {
        code.extend([0x60, 0, 0x57]);
        to.push(code.len() - 2);
    }
    // Money without data, which `system` also sends as change
    let mut code = vec![0x36, 0x15, 0x34, 0x15, 0x15, 0x16];
    let (mut stops, mut calls, mut fails) = (Vec::new(), Vec::new(), Vec::new());
    jump(&mut code, &mut stops);
    code.extend([0x33, 0x73]);
    code.extend(system.as_bytes());
    code.push(0x14);
    jump(&mut code, &mut calls);
    code.extend([0x36, 0x5f, 0x5f, 0x37, 0x5f, 0x5f, 0x36, 0x5f, 0x34, 0x73]);
    code.extend(system.as_bytes());
    code.extend([0x5a, 0xf1, 0x15]);
    jump(&mut code, &mut fails);
    code.extend([0x3d, 0x5f, 0x5f, 0x3e, 0x3d, 0x5f, 0xf3]);
    let fail = code.len();
    code.extend([0x5b, 0x3d, 0x5f, 0x5f, 0x3e, 0x3d, 0x5f, 0xfd]);
    let stop = code.len();
    code.extend([0x5b, 0x00]);
    let callback = code.len();
    code.push(0x5b);
    code.extend(behaviour);
    for (places, target) in [(stops, stop), (calls, callback), (fails, fail)] {
        places.iter().for_each(|place| code[*place] = target as u8);
    }
    code
}

fn request(words: u32, gas: u64, validators: u8) -> Vec<u8> {
    call(
        "requestRandomWords(uint32,uint32,uint8)",
        &[
            word(words.into()),
            word(gas.into()),
            word(validators.into()),
        ],
    )
}

struct Job {
    target: Address,
    data: Vec<u8>,
    value: u128,
    gas: u64,
    start: u64,
    interval: u64,
    runs: u64,
}

impl Job {
    fn once(target: Address, start: u64) -> Self {
        Self {
            target,
            data: vec![],
            value: 0,
            gas: 50_000,
            start,
            interval: 0,
            runs: 0,
        }
    }

    fn input(&self) -> Vec<u8> {
        let mut input = call(
            "schedule(address,bytes,uint96,uint32,uint64,uint32,uint32)",
            &[
                address_word(self.target),
                word(7 * 32),
                word(self.value),
                word(self.gas.into()),
                word(self.start.into()),
                word(self.interval.into()),
                word(self.runs.into()),
            ],
        );
        padded(&mut input, &self.data);
        input
    }
}

struct Chain {
    spec: ChainSpec,
    store: MemoryStore,
    tip: Header,
    known: BTreeSet<Address>,
    supply: u128,
    /// Whether the four validators have stake, are elected and show links.
    elected: bool,
    checked_in: u64,
    /// A validator that checks in without links, so it never has one to show.
    silent: Option<u32>,
    /// The random number of every block, by height.
    mixes: BTreeMap<u64, Hash>,
}

fn spec(rules_gas: u64, elected: bool) -> Result<ChainSpec, GenesisError> {
    spec_with(rules_gas, elected, is_revised().then_some(REVISED))
}

fn spec_with(
    rules_gas: u64,
    elected: bool,
    revised: Option<u64>,
) -> Result<ChainSpec, GenesisError> {
    let genesis = Genesis {
        chain_id: CHAIN_ID,
        start_time: START,
        rules: Rules::default(),
        community_pool: POOL,
        validators: VALIDATORS.map(|i| account(i).public_key()).to_vec(),
        balances: (USER..USER + USERS)
            .map(|i| (address(i), kisi("1000000")))
            .collect(),
        nonces: vec![],
    };
    let staking = StakingRules {
        period_slots: PERIOD,
        max_validators: 4,
        min_stake: kisi("1"),
        unbonding_periods: 3,
        min_total_stake: kisi(if elected { "1000" } else { "100000000" }),
        min_validators: 4,
        faucet: None,
    };
    let mut upgrades = vec![
        Upgrade {
            slot: 1,
            contracts: true,
            staking: Some(staking),
            ..Upgrade::default()
        },
        Upgrade {
            slot: EXTENDED,
            rules: Some(Rules {
                gas_limit: rules_gas,
                gas_target: rules_gas / 4,
                ..Rules::default()
            }),
            extended: true,
            ..Upgrade::default()
        },
        Upgrade {
            slot: SERVICES,
            services: true,
            ..Upgrade::default()
        },
    ];
    upgrades.extend(revised.map(|slot| Upgrade {
        slot,
        revised: true,
        ..Upgrade::default()
    }));
    ChainSpec::new(genesis, upgrades)
}

impl Chain {
    fn new() -> Self {
        Self::start(60_000_000, false)
    }

    /// Four elected validators, each of which shows a link in its blocks.
    fn elected() -> Self {
        Self::elected_with(None)
    }

    fn elected_with(silent: Option<u32>) -> Self {
        Self::elected_on(spec(60_000_000, true).unwrap(), silent)
    }

    fn elected_on(spec: ChainSpec, silent: Option<u32>) -> Self {
        let mut chain = Self::start_on(spec, true);
        chain.silent = silent;
        let mut targets = VALIDATORS.map(|i| (address(i), kisi("10000"))).to_vec();
        targets.sort();
        chain.send(USER, Action::Stake(StakeAction::Delegate { targets }));
        chain.add_in(PERIOD + 1, vec![]);
        chain.add_in(2 * PERIOD + 1, vec![]);
        chain.add_in(2 * PERIOD + 2, vec![]);
        assert!(chain.validators().is_elected());
        chain
    }

    fn start(rules_gas: u64, elected: bool) -> Self {
        Self::start_on(spec(rules_gas, elected).unwrap(), elected)
    }

    fn start_on(spec: ChainSpec, elected: bool) -> Self {
        let mut store = MemoryStore::default();
        let (tip, update) = genesis_block(&spec, &store).unwrap();
        store.write(update);
        let supply = spec.genesis().balances.iter();
        let supply = supply.map(|(_, amount)| amount.units()).sum();
        let known = (0..USER + USERS).map(address).chain([POOL]).collect();
        let mut chain = Self {
            spec,
            store,
            tip,
            known,
            supply,
            elected,
            checked_in: 0,
            silent: None,
            mixes: BTreeMap::new(),
        };
        // Everybody has sent something, so their keys are known
        let users: Vec<u32> = (USER..USER + USERS).collect();
        for (round, part) in users.chunks(18).enumerate() {
            let hello = |i: &u32| chain.pay(*i, POOL, "0.001");
            let txs = part.iter().map(hello).collect();
            chain.add_in(ACTIVE + round as u64, txs);
        }
        chain
    }

    fn ledger(&self) -> Ledger<'_, MemoryStore> {
        Ledger::at(&self.tip, &self.store)
    }

    fn balance(&self, address: Address) -> u128 {
        self.ledger().account(address).unwrap().balance.units()
    }

    fn validators(&self) -> kisi_core::ValidatorSet {
        validators_after(&self.spec, &self.tip, &self.store).unwrap()
    }

    fn time(&self, slot: u64) -> u64 {
        self.spec.genesis().slot_time(slot)
    }

    fn now(&self) -> u64 {
        self.time(self.tip.slot)
    }

    fn base_fee(&self) -> u128 {
        next_base_fee(&self.spec, &self.tip, self.tip.slot + 1).units()
    }

    fn proposer(&self, slot: u64) -> u32 {
        let proposer = self.validators().proposer_address(slot);
        VALIDATORS
            .into_iter()
            .find(|i| address(*i) == proposer)
            .unwrap()
    }

    fn link(&self, slot: u64) -> Option<Hash> {
        let proposer = self.proposer(slot);
        let links = self.ledger().links(address(proposer)).unwrap()?;
        let key = secret(proposer);
        let own = Links::new(&key, &self.spec.hash(), links.period);
        Some(own.reveal(links.left))
    }

    fn sign(&self, sender: u32, nonce: u64, gas_limit: u64, action: Action) -> Transaction {
        let free = action.is_free();
        let body = TransactionBody {
            chain_id: CHAIN_ID,
            nonce,
            sender: address(sender),
            gas_limit,
            max_fee_per_gas: if free {
                Amount::ZERO
            } else {
                Amount::from_units(1_000_000_000_000)
            },
            max_tip_per_gas: Amount::ZERO,
            action,
        };
        let first = self.ledger().public_key(address(sender)).unwrap().is_none();
        account(sender).sign(body, first && nonce == 0, &[0; 32])
    }

    fn nonce(&self, sender: u32) -> u64 {
        self.ledger().account(address(sender)).unwrap().nonce
    }

    fn tx(&self, sender: u32, action: Action) -> Transaction {
        self.sign(sender, self.nonce(sender), 15_000_000, action)
    }

    fn pay(&self, sender: u32, to: Address, value: &str) -> Transaction {
        self.tx(
            sender,
            Action::Call {
                to,
                value: kisi(value),
                input: vec![],
            },
        )
    }

    fn invoke(&self, sender: u32, to: Address, value: u128, input: Vec<u8>) -> Transaction {
        self.tx(
            sender,
            Action::Call {
                to,
                value: Amount::from_units(value),
                input,
            },
        )
    }

    /// Check-ins with links of all validators, at the start of each period.
    fn check_ins(&mut self, slot: u64) -> Vec<Transaction> {
        let Some(overview) = self.ledger().staking().unwrap() else {
            return vec![];
        };
        let starts =
            slot / PERIOD > overview.started / PERIOD && slot >= overview.started + PERIOD / 2;
        let period = overview.period + u64::from(starts);
        if !self.elected || period == self.checked_in {
            return vec![];
        }
        // Appointed validators can check in once somebody has delegated to them
        let first = self.ledger().validator(address(0)).unwrap();
        let new = self.ledger().newcomers(address(0)).unwrap();
        if first.is_none_or(|first| first.stake.money == Amount::ZERO) && new.shares == 0 {
            return vec![];
        }
        self.checked_in = period;
        let network = self.spec.hash();
        let one = |i: u32| {
            let key = secret(i);
            let link = Links::new(&key, &network, period).commitment();
            let action = Action::Stake(if self.silent == Some(i) {
                StakeAction::CheckIn
            } else {
                StakeAction::CheckInWithLink { period, link }
            });
            self.sign(i, self.nonce(i), 2_000_000, action)
        };
        VALIDATORS.map(one).to_vec()
    }

    /// Builds a block, checks it like one of somebody else, and counts all money.
    fn add_in(&mut self, slot: u64, txs: Vec<Transaction>) -> (Block, BlockResult) {
        let mut all = self.check_ins(slot);
        all.extend(txs);
        let count = all.len();
        let link = self.link(slot);
        let new = build_block_with(&self.spec, &self.tip, &self.store, slot, link, all).unwrap();
        assert_eq!(new.rejected, []);
        assert_eq!(new.block.transactions.len(), count, "not all fit");
        let block: Block = borsh::from_slice(&borsh::to_vec(&new.block).unwrap()).unwrap();
        let result = verify_block(&self.spec, &self.tip, &self.store, &block).unwrap();
        assert_eq!(result.outcomes, new.result.outcomes);
        assert_eq!(result.automatic, new.result.automatic);
        // Neither call may ever run out of gas, or its queue would be stuck for good
        if let Some(automatic) = &result.automatic {
            for call in &automatic.calls {
                assert!(call.success, "block {}: {call:?}", block.header.height);
            }
            assert!(block.header.gas_used >= automatic.receipt.gas_used);
        }
        // The sender of the automatic calls has no account, unless somebody pays it
        for (owner, account) in &result.accounts {
            assert!(*owner != SYSTEM_SENDER || account.balance > Amount::ZERO);
        }
        self.known.extend(result.accounts.iter().map(|(a, _)| *a));
        self.store.write(result.update.clone());
        self.tip = block.header.clone();
        self.mixes.insert(self.tip.height, self.tip.random.mix);
        self.count_money();
        (block, result)
    }

    fn add(&mut self, txs: Vec<Transaction>) -> (Block, BlockResult) {
        self.add_in(self.tip.slot + 1, txs)
    }

    /// From KIP-20 on, a name has to wait between its two steps.
    fn wait_a_minute(&mut self) {
        if is_revised() {
            self.add_in(self.tip.slot + 9, vec![]);
        }
    }

    /// A block whose builder is this validator.
    fn add_by(&mut self, builder: u32, txs: Vec<Transaction>) -> (Block, BlockResult) {
        let slot = (self.tip.slot + 1..)
            .find(|slot| self.proposer(*slot) == builder)
            .unwrap();
        self.add_in(slot, txs)
    }

    fn count_money(&self) {
        let ledger = self.ledger();
        let Some(overview) = ledger.staking().unwrap() else {
            return;
        };
        let balances: u128 = self.known.iter().map(|a| self.balance(*a)).sum();
        let stakes: u128 = VALIDATORS
            .iter()
            .filter_map(|i| ledger.validator(address(*i)).unwrap())
            .map(|validator| validator.stake.money.units())
            .sum();
        let waiting: u128 = VALIDATORS
            .iter()
            .map(|i| ledger.newcomers(address(*i)).unwrap().money.units())
            .sum();
        assert_eq!(
            balances + stakes + waiting,
            self.supply + overview.emitted.units()
        );
    }

    fn send(&mut self, sender: u32, action: Action) -> Outcome {
        let tx = self.tx(sender, action);
        let outcome = self.add(vec![tx]).1.outcomes.pop().unwrap();
        assert!(outcome.receipt.success, "{:?}", outcome.output);
        outcome
    }

    fn run_tx(&mut self, sender: u32, to: Address, value: u128, input: Vec<u8>) -> Outcome {
        let tx = self.invoke(sender, to, value, input);
        self.add(vec![tx]).1.outcomes.pop().unwrap()
    }

    fn ok(&mut self, sender: u32, to: Address, value: u128, input: Vec<u8>) -> Outcome {
        let outcome = self.run_tx(sender, to, value, input);
        assert!(outcome.receipt.success, "{:?}", outcome.output);
        outcome
    }

    fn deploy(&mut self, code: &[u8]) -> Address {
        self.deploy_all(&[code])[0]
    }

    fn deploy_all(&mut self, codes: &[&[u8]]) -> Vec<Address> {
        let nonce = self.nonce(USER);
        let txs = codes.iter().zip(nonce..).map(|(code, nonce)| {
            let action = Action::Create {
                value: Amount::ZERO,
                init_code: deployed(code),
            };
            self.sign(USER, nonce, 5_000_000, action)
        });
        let txs = txs.collect();
        let outcomes = self.add(txs).1.outcomes;
        let start = outcomes.len() - codes.len();
        outcomes[start..]
            .iter()
            .map(|o| o.created.expect("the contract was created"))
            .collect()
    }

    fn read(&self, to: Address, input: Vec<u8>) -> Vec<u8> {
        let slot = self.tip.slot + 1;
        let simulation = Simulation {
            sender: address(USER),
            to: Some(to),
            value: Amount::ZERO,
            input,
            steps: vec![],
            gas_limit: 16_000_000,
            encoded_len: 0,
        };
        let outcome = simulation.run(&self.spec, &self.tip, &self.store, slot);
        let outcome = outcome.unwrap();
        assert!(outcome.receipt.success, "{:?}", outcome.output);
        outcome.output
    }

    fn waiting(&self) -> u128 {
        number(&self.read(KISI_VRF, call("waiting()", &[])))
    }

    fn refund(&self, system: Address, owner: Address) -> u128 {
        number(&self.read(system, call("refunds(address)", &[address_word(owner)])))
    }

    /// Price and requester of a waiting request, or `None`.
    fn request_of(&self, id: u128) -> Option<(Address, u128)> {
        let out = self.read(KISI_VRF, call("getRequest(uint256)", &[word(id)]));
        let requester = Address::from_bytes(out[12..32].try_into().unwrap());
        (requester != Address::from_bytes([0; 20])).then(|| (requester, number(&out[128..160])))
    }

    /// The deposit of a job, or `None` if it is over.
    fn job(&self, id: u128) -> Option<JobState> {
        let input = call("job(uint256)", &[word(id)]);
        let slot = self.tip.slot + 1;
        let simulation = Simulation {
            sender: address(USER),
            to: Some(KISI_SCHEDULER),
            value: Amount::ZERO,
            input,
            steps: vec![],
            gas_limit: 16_000_000,
            encoded_len: 0,
        };
        let outcome = simulation.run(&self.spec, &self.tip, &self.store, slot);
        let outcome = outcome.unwrap();
        if !outcome.receipt.success {
            return None;
        }
        // A struct with a dynamic member comes behind an offset
        let part = |i: usize| number(&outcome.output[32 + 32 * i..64 + 32 * i]);
        Some(JobState {
            next_time: part(7) as u64,
            deposit: part(8),
            failures: part(9) as u64,
            paused: part(10) != 0,
            runs: part(6) as u64,
        })
    }

    /// Runs one automatic call as the system, without a block, with this much gas.
    fn attempt(&self, to: Address, input: &[u8], gas: u64, tracer: Option<&mut Tracer>) -> Outcome {
        let slot = self.tip.slot + 1;
        let mut sandbox = Sandbox::new(&self.spec, &self.tip, &self.store, slot).unwrap();
        sandbox.change_block(&BlockOverride {
            base_fee: Some(Amount::from_units(self.base_fee())),
            proposer: Some(address(self.proposer(slot))),
            ..BlockOverride::default()
        });
        let simulation = Simulation {
            sender: SYSTEM_SENDER,
            to: Some(to),
            value: Amount::ZERO,
            input: input.to_vec(),
            steps: vec![],
            // The sandbox charges what a transaction without bytes costs
            gas_limit: gas + 21_000,
            encoded_len: 0,
        };
        sandbox.run(&simulation, tracer).unwrap()
    }

    /// The call succeeds with every gas limit in this range, whatever it gets done.
    fn never_fails(&self, to: Address, input: &[u8], from: u64, until: u64, step: usize) {
        for gas in (from..until).step_by(step) {
            let outcome = self.attempt(to, input, gas, None);
            assert!(outcome.receipt.success, "failed with {gas} gas");
        }
    }

    /// What the call uses when it has all the gas it could want, and the calls inside.
    fn traced(&self, to: Address, input: &[u8], gas: u64) -> (u64, Vec<Trace>) {
        let mut tracer = Tracer::default();
        let outcome = self.attempt(to, input, gas, Some(&mut tracer));
        assert!(outcome.receipt.success);
        let mut calls = tracer.take().unwrap();
        let root = calls.remove(0);
        (outcome.receipt.gas_used - 21_000, root.calls)
    }
}

struct JobState {
    next_time: u64,
    deposit: u128,
    failures: u64,
    paused: bool,
    runs: u64,
}

fn vrf_run() -> Vec<u8> {
    call("run(bool,uint256)", &[word(1), word(0)])
}

/// The same in a network with four elected validators, without a new link, so that
/// nothing gets decided by trying it out.
fn vrf_run_elected() -> Vec<u8> {
    call("run(bool,uint256)", &[word(0), word(4)])
}

fn scheduler_run() -> Vec<u8> {
    call("run()", &[])
}

fn logs_of<'a>(result: &'a BlockResult, contract: Address, event: &str) -> Vec<&'a Log> {
    let topic = keccak(event.as_bytes());
    let logs = result.automatic.iter().flat_map(|a| &a.receipt.logs);
    logs.filter(|log| log.address == contract && log.topics[0] == topic)
        .collect()
}

const FULFILLED: &str = "Fulfilled(uint256,uint256,bytes32,bool)";
const EXPIRED: &str = "Expired(uint256,address,uint256)";
const RAN: &str = "Ran(uint256,bool,uint256)";

fn id_of(log: &Log) -> u128 {
    number(&log.topics[1])
}

fn paid_to(result: &BlockResult, contract: Address) -> u128 {
    let calls = result.automatic.iter().flat_map(|a| &a.calls);
    let calls = calls.filter(|call| call.to == contract);
    calls.map(|call| call.paid.units()).sum()
}

#[test]
fn the_upgrade_needs_the_earlier_ones_and_room_for_the_largest_jobs() {
    let least = smallest_block();
    assert!(spec(least, false).is_ok());
    assert_eq!(
        spec(least - 1, false).err(),
        Some(GenesisError::InvalidRules)
    );
    let base = spec(60_000_000, false).unwrap();
    let with = |upgrades: Vec<Upgrade>| ChainSpec::new(base.genesis().clone(), upgrades).err();
    let services = Upgrade {
        slot: 5,
        services: true,
        ..Upgrade::default()
    };
    assert_eq!(with(vec![services]), Some(GenesisError::InvalidUpgrades));
    // The version counts it, but the header looks as before
    assert_eq!(base.version_at(SERVICES), base.version_at(EXTENDED) + 1);
    let revised = Upgrade {
        slot: 5,
        revised: true,
        ..Upgrade::default()
    };
    assert_eq!(with(vec![revised]), Some(GenesisError::InvalidUpgrades));
    assert_eq!(base.services_from(), Some(SERVICES));
    assert!(!base.services_at(SERVICES - 1) && base.services_at(SERVICES));
}

/// A node that does not know the upgrade must refuse one that does, from its slot on.
#[test]
fn older_nodes_recognize_the_upgrade() {
    let spec = spec(60_000_000, false).unwrap();
    let mut without = spec.upgrades().to_vec();
    without.truncate(3);
    without[2].services = false;
    let without = ChainSpec::new(spec.genesis().clone(), without).unwrap();
    assert_eq!(
        spec.fingerprint(SERVICES - 1),
        without.fingerprint(SERVICES - 1)
    );
    assert_ne!(spec.fingerprint(SERVICES), without.fingerprint(SERVICES));
    let hex = |hash: Hash| hash.map(|byte| format!("{byte:02x}")).concat();
    // The first two are what programs without the upgrade calculate as well
    for (slot, expected) in [
        (
            1,
            "c4d930d43bd25b713ceb12eb327c310228860d1574c74a4c4795d234a6983219",
        ),
        (
            EXTENDED,
            "c1868c223ecb6e578db45ea5fad3e5e8936c91839a0df349113cc4886746ef52",
        ),
        (
            SERVICES,
            "ba8595c1db948d154431dae965c2dc6422b861bdaa9a8bb34da2a89f2d541ae3",
        ),
    ] {
        assert_eq!(hex(spec.fingerprint(slot)), expected, "slot {slot}");
    }

    // KIP-20 changes nothing before its slot
    let old = spec_with(60_000_000, false, None).unwrap();
    let new = spec_with(60_000_000, false, Some(REVISED)).unwrap();
    for slot in 0..REVISED {
        assert_eq!(old.fingerprint(slot), new.fingerprint(slot));
        assert_eq!(old.version_at(slot), new.version_at(slot));
    }
    // And is recognized from then on, also by programs that know it
    let mut upgrades = new.upgrades().to_vec();
    upgrades[3].revised = false;
    let other = ChainSpec::new(new.genesis().clone(), upgrades).unwrap();
    assert_ne!(other.fingerprint(REVISED), new.fingerprint(REVISED));
    assert_eq!(
        hex(new.fingerprint(REVISED)),
        "ef209ffa94179a41d794538f31162d8b7532b8a9808c4f207e26731083bfca1f"
    );
}

#[test]
fn the_first_block_after_the_upgrade_installs_the_contracts() {
    let spec = spec(60_000_000, false).unwrap();
    let mut store = MemoryStore::default();
    let (genesis, update) = genesis_block(&spec, &store).unwrap();
    store.write(update);
    let system = [MULTI_SEND, KISI_VRF, KISI_SCHEDULER, KISI_NAMES, CREATEX];
    let link = None;
    let before = build_block_with(&spec, &genesis, &store, SERVICES - 1, link, []).unwrap();
    store.write(before.result.update);
    let tip = before.block.header;
    for address in system {
        assert_eq!(Ledger::at(&tip, &store).code(address).unwrap(), None);
    }
    let first = build_block_with(&spec, &tip, &store, SERVICES + 3, link, []).unwrap();
    // Nothing waits yet, so nothing is called
    assert_eq!(first.result.automatic, None);
    store.write(first.result.update);
    let tip = first.block.header;
    let ledger = Ledger::at(&tip, &store);
    let hashes = [
        "2357f3288b466dcd7e03d95854115667ee46bd6903bbf0c33b6c7c98edeac063",
        "0968466ebd701ff0a622b276c964407f6c0c19861c1635d8e99c51c2779a6d34",
        "c8f5c0c777798f6b05422a8b8d6767214507a21b422af2e186bed77478f9f9f2",
        "b159fcd470fddd925616754555e2aa47c86799ba572dd937c6694b1bb14b1d37",
        "bd8a7ea8cfca7b4e5f5041d7d4b17bc317c5ce42cfbc42066a00cf26b43eb53f",
    ];
    for (address, expected) in system.into_iter().zip(hashes) {
        let code = ledger.code(address).unwrap().unwrap();
        let hash = keccak(&code).map(|b| format!("{b:02x}")).concat();
        assert_eq!(hash, expected);
        assert_eq!(ledger.account(address).unwrap().nonce, 1);
    }
    let pool = ledger.storage(KISI_NAMES, [0; 32]).unwrap();
    assert_eq!(pool, address_word(POOL));
    assert_eq!(ledger.account(SYSTEM_SENDER).unwrap(), Default::default());
}

/// A block with both calls, whose header every program has to reproduce.
#[test]
fn a_block_with_automatic_calls_never_changes() {
    let mut chain = Chain::new();
    let target = chain.deploy(&forwarder(KISI_SCHEDULER, RECORD));
    let price = chain.base_fee() * 1_000_000;
    let ask = chain.invoke(USER, KISI_VRF, price * 2, request(2, 100_000, 2));
    let job = Job::once(target, chain.now() + 12).input();
    let schedule = chain.invoke(USER + 1, KISI_SCHEDULER, price * 3, job);
    chain.add(vec![ask, schedule]);
    let held = chain.request_of(2 << 64).unwrap().1;
    let (block, result) = chain.add(vec![]);
    let automatic = result.automatic.clone().unwrap();
    assert_eq!(automatic.calls.len(), 2);
    assert_eq!(block.transactions.len(), 0);
    assert_eq!(block.header.gas_used, automatic.receipt.gas_used);
    let hex = |hash: Hash| hash.map(|byte| format!("{byte:02x}")).concat();
    assert_eq!(
        [
            hex(block.header.id()),
            hex(block.header.results_root),
            hex(block.header.state_root),
            hex(automatic_id(&block.header)),
        ],
        if is_revised() {
            [
                "cdf5ddcd815b8ad91d0a1b6c6aa7fa48c26cc333d73f952d80cba3659b4108f4",
                "b1a4cf9df4237dbf386fec23c647e794fe3777752e9cdfee52b4692e28c7eac9",
                "6aeb52f743c93dcd79168e88ea004a9a1686a25138a16c4baa5598fa260944f3",
                "ae4c01c3f39ae2c3e48f4c62f891a999ee75b0e3b0ecb11e7b59bd751f06e8d6",
            ]
        } else {
            [
                "af0449f03b73c97e9b40b4dd8205e729210a01954658a1a4eefafe40f97d02a5",
                "be307911d8dc0a628fc14d4a5104efb28a2b24f99873e248b9648b34595825e2",
                "48e15a67fe2e3df9a0971b200cca3bc33a5bb741010cf30ef64dee1c87838bb8",
                "d7fb4e30533542712220fcb5182edec23c3123c5b94d317e7d0fc1093851dd94",
            ]
        }
    );
    // Both contracts got the gas that they asked for
    let recorded = automatic.receipt.logs.iter().find(|l| l.topics.is_empty());
    let got = number(&recorded.unwrap().data) as u64;
    assert!((50_000 - BEFORE_RECORD..=52_300).contains(&got), "{got}");
    assert_eq!(automatic.calls[0].to, KISI_VRF);
    assert_eq!(automatic.calls[1].to, KISI_SCHEDULER);
    assert_eq!(paid_to(&result, KISI_VRF), held);
}

/// A proposer that leaves out a due call, or makes one too early, gets another block than
/// everybody else, and nobody votes for it.
#[test]
fn a_block_with_other_calls_is_refused() {
    let mut chain = Chain::new();
    let target = chain.deploy(&forwarder(KISI_SCHEDULER, QUIET));
    let job = Job::once(target, chain.now() + 12).input();
    let value = chain.base_fee() * 4_000_000;
    chain.ok(USER, KISI_SCHEDULER, value, job);
    let slot = chain.tip.slot + 1;
    let build = |spec: &ChainSpec| {
        let link = chain.link(slot);
        build_block_with(spec, &chain.tip, &chain.store, slot, link, []).unwrap()
    };
    // The same version of the rules, without the services
    let mut upgrades = chain.spec.upgrades().to_vec();
    upgrades[2].services = false;
    // The number of upgrades is part of the version
    for upgrade in &mut upgrades {
        upgrade.revised = false;
    }
    let cheater = ChainSpec::new(chain.spec.genesis().clone(), upgrades).unwrap();
    let honest = build(&chain.spec);
    let left_out = build(&cheater);
    assert!(honest.result.automatic.is_some());
    assert_eq!(left_out.result.automatic, None);
    assert_ne!(
        honest.block.header.state_root,
        left_out.block.header.state_root
    );
    assert_ne!(
        honest.block.header.results_root,
        left_out.block.header.results_root
    );
    assert!(matches!(
        verify_block(&chain.spec, &chain.tip, &chain.store, &left_out.block),
        Err(kisi_core::ledger::BlockError::WrongResult)
    ));
    // The other way round: a call that the network does not know
    assert!(matches!(
        verify_block(&cheater, &chain.tip, &chain.store, &honest.block),
        Err(kisi_core::ledger::BlockError::WrongResult)
    ));
    for field in 0..3 {
        let mut forged = honest.block.clone();
        match field {
            0 => forged.header.gas_used -= 1,
            1 => forged.header.results_root = left_out.block.header.results_root,
            _ => forged.header.state_root = left_out.block.header.state_root,
        }
        assert!(verify_block(&chain.spec, &chain.tip, &chain.store, &forged).is_err());
    }
}

/// Nothing is due in a quiet network, and a validator can ask cheaply whether it is.
#[test]
fn only_waiting_requests_and_due_jobs_are_due() {
    let mut chain = Chain::new();
    let due =
        |chain: &Chain, slot| has_due_calls(&chain.spec, &chain.tip, &chain.store, slot).unwrap();
    assert!(!due(&chain, chain.tip.slot + 1));
    let target = chain.deploy(&forwarder(KISI_SCHEDULER, QUIET));
    let start = chain.now() + 60;
    let value = chain.base_fee() * 4_000_000;
    chain.ok(
        USER,
        KISI_SCHEDULER,
        value,
        Job::once(target, start).input(),
    );
    // Due from the slot whose time has come, not a second before
    let first = chain.spec.genesis().slot_at(start - 1).unwrap() + 1;
    assert!(!due(&chain, first - 1));
    assert!(due(&chain, first));
    let (_, result) = chain.add_in(first - 1, vec![]);
    assert_eq!(result.automatic, None);
    let (_, result) = chain.add_in(first, vec![]);
    assert_eq!(result.automatic.unwrap().calls.len(), 1);
    assert!(!due(&chain, chain.tip.slot + 100));
    let price = chain.base_fee() * 2_000_000;
    chain.ok(USER, KISI_VRF, price, request(1, 20_000, 2));
    assert!(due(&chain, chain.tip.slot + 1));
    let spec = spec(60_000_000, false).unwrap();
    assert!(!has_due_calls(&spec, &chain.tip, &chain.store, SERVICES - 1).unwrap());
}

/// Trying out a call, or what a stake would do, must not run what is due: it has not
/// happened yet.
#[test]
fn trying_out_runs_no_automatic_calls() {
    let mut chain = Chain::new();
    let target = chain.deploy(&forwarder(KISI_SCHEDULER, QUIET));
    let value = chain.base_fee() * 4_000_000;
    let job = Job::once(target, chain.now() + 12).input();
    chain.ok(USER, KISI_SCHEDULER, value, job);
    assert!(has_due_calls(&chain.spec, &chain.tip, &chain.store, chain.tip.slot + 2).unwrap());
    let slot = chain.tip.slot + 2;
    let simulation = Simulation {
        sender: address(USER),
        to: Some(KISI_SCHEDULER),
        value: Amount::ZERO,
        input: call("job(uint256)", &[word(1)]),
        steps: vec![],
        gas_limit: 1_000_000,
        encoded_len: 0,
    };
    let outcome = simulation.run(&chain.spec, &chain.tip, &chain.store, slot);
    assert!(outcome.unwrap().receipt.success, "the job is still there");
}

/// Paying the sender of automatic calls must not make money disappear.
#[test]
fn money_that_an_automatic_call_sends_to_the_system_stays() {
    let mut chain = Chain::new();
    let mut job = Job::once(SYSTEM_SENDER, chain.now() + 12);
    job.value = 12_345;
    let value = chain.base_fee() * 4_000_000 + 12_345;
    chain.ok(USER, KISI_SCHEDULER, value, job.input());
    let (_, result) = chain.add(vec![]);
    let [call] = &result.automatic.unwrap().calls[..] else {
        panic!("there was one call");
    };
    assert_eq!(call.received, [(SYSTEM_SENDER, Amount::from_units(12_345))]);
    assert_eq!(chain.balance(SYSTEM_SENDER), 12_345);
    assert_eq!(chain.ledger().account(SYSTEM_SENDER).unwrap().nonce, 0);
}

/// A block that replays automatic calls must give the same traces as one without them.
#[test]
fn traces_replay_the_automatic_calls_first() {
    let mut chain = Chain::new();
    let target = chain.deploy(&forwarder(KISI_SCHEDULER, QUIET));
    let value = chain.base_fee() * 4_000_000;
    let job = Job::once(target, chain.now() + 12).input();
    chain.ok(USER, KISI_SCHEDULER, value, job.clone());
    // Cancels what the automatic call has just ended, so it fails only if that ran
    let cancel = chain.invoke(USER, KISI_SCHEDULER, 0, call("cancel(uint256)", &[word(1)]));
    let parent = chain.tip.clone();
    let store = chain.store.clone();
    let (block, result) = chain.add(vec![cancel]);
    assert!(!result.outcomes[0].receipt.success);
    let traces = trace_block(&chain.spec, &parent, &store, &block, None).unwrap();
    let traces = traces[0].as_ref().unwrap();
    assert!(traces[0].error.is_some());
}

/// The transactions of a block share its room with the automatic calls.
#[test]
fn the_calls_take_room_from_the_transactions() {
    let mut chain = Chain::new();
    // Many requests that use all the gas of their callback
    let burner = chain.deploy(&forwarder(KISI_VRF, BURN));
    let price = chain.base_fee() * 4_000_000;
    for _ in 0..3 {
        let asks = (USER..USER + 6)
            .map(|i| chain.invoke(i, burner, price, request(1, 2_500_000, 2)))
            .collect();
        chain.add(asks);
    }
    assert!(chain.waiting() > 4);
    let hog = chain.deploy(&[0x5b, 0x5f, 0x56]);
    let tx = |chain: &Chain, i: u32| {
        chain.sign(
            i,
            chain.nonce(i),
            16_000_000,
            Action::Call {
                to: hog,
                value: Amount::ZERO,
                input: vec![],
            },
        )
    };
    let txs: Vec<_> = (USER..USER + 6).map(|i| tx(&chain, i)).collect();
    let slot = chain.tip.slot + 1;
    let link = chain.link(slot);
    let new = build_block_with(&chain.spec, &chain.tip, &chain.store, slot, link, txs).unwrap();
    let limit = chain.spec.rules_at(slot).gas_limit;
    let calls = new.result.automatic.unwrap().receipt.gas_used;
    assert!(calls > limit / 20);
    assert!(new.block.header.gas_used <= limit);
    assert_eq!(
        new.block.transactions.len() as u64,
        (limit - calls) / 16_000_000
    );
}

#[test]
fn requests_wait_for_different_builders() {
    let mut chain = Chain::elected();
    let recorder = chain.deploy(&forwarder(KISI_VRF, RECORD));
    let price = chain.base_fee() * 4_000_000;
    // The same builder over and over decides nothing
    let ask: Vec<_> = (2..=4)
        .map(|k| {
            let i = USER + u32::from(k);
            chain.invoke(i, recorder, price, request(3, 40_000, k))
        })
        .collect();
    chain.add_by(0, ask);
    let paid: Vec<u128> = (2..=4u128)
        .map(|k| chain.request_of(k << 64).unwrap().1)
        .collect();
    assert_eq!(chain.waiting(), 3);
    for _ in 0..3 {
        let (_, result) = chain.add_by(1, vec![]);
        assert_eq!(logs_of(&result, KISI_VRF, FULFILLED), Vec::<&Log>::new());
    }
    // Builder 2 is the second, 3 the third, 0 the fourth
    let order = [(2, 2), (3, 3), (0, 4)];
    for (builder, k) in order {
        let (block, result) = chain.add_by(builder, vec![]);
        let done = logs_of(&result, KISI_VRF, FULFILLED);
        assert_eq!(done.len(), 1, "k = {k}");
        assert_eq!(id_of(done[0]), k << 64);
        assert_eq!(number(&done[0].data[..32]), block.header.height.into());
        assert_eq!(done[0].data[32..64], block.header.random.mix);
        // The callback got its gas, and the words follow from the number
        let recorded = result.automatic.as_ref().unwrap().receipt.logs.clone();
        let gas = recorded.iter().find(|l| l.topics.is_empty()).unwrap();
        let got = number(&gas.data) as u64;
        assert!((40_000 - BEFORE_RECORD..=40_000).contains(&got), "{got}");
        assert_eq!(paid_to(&result, KISI_VRF), paid[k as usize - 2]);
    }
    assert_eq!(chain.waiting(), 0);
}

/// A block whose builder has shown no link adds nothing unknown.
#[test]
fn a_builder_without_a_link_does_not_count() {
    let mut chain = Chain::elected_with(Some(1));
    assert_eq!(
        chain.link(chain.tip.slot + 1).is_some(),
        chain.proposer(chain.tip.slot + 1) != 1
    );
    let price = chain.base_fee() * 4_000_000;
    let ask = chain.invoke(USER, KISI_VRF, price, request(1, 20_000, 2));
    chain.add_by(0, vec![ask]);
    for builder in [0, 1, 0, 1] {
        let (_, result) = chain.add_by(builder, vec![]);
        assert_eq!(logs_of(&result, KISI_VRF, FULFILLED).len(), 0);
    }
    let (_, result) = chain.add_by(2, vec![]);
    assert_eq!(logs_of(&result, KISI_VRF, FULFILLED).len(), 1);
}

/// The example for others, with the real prices. Its first round is the most expensive one,
/// because it fills slots that were never used.
#[test]
fn the_lottery_of_the_guide_pays_out_in_every_round() {
    let mut chain = Chain::elected();
    let built = include_str!("../../contracts/build/VrfLottery.json");
    let built: serde_json::Value = serde_json::from_str(built).unwrap();
    let init_code = unhex(built["bytecode"].as_str().unwrap().trim_start_matches("0x"));
    let create = Action::Create {
        value: Amount::ZERO,
        init_code,
    };
    let tx = chain.sign(USER, chain.nonce(USER), 10_000_000, create);
    let lottery = chain.add(vec![tx]).1.outcomes[0].created.unwrap();
    let price = kisi("0.1").units();
    for _ in 0..2 {
        for player in USER..USER + 3 {
            chain.ok(player, lottery, price, call("join()", &[]));
        }
        let paid = chain.base_fee() * 4_000_000;
        chain.ok(USER, lottery, paid, call("draw()", &[]));
        let mut answers = Vec::new();
        for builder in 0..3 {
            let (_, result) = chain.add_by(builder, vec![]);
            let logs = logs_of(&result, KISI_VRF, FULFILLED);
            answers.extend(logs.iter().map(|log| number(&log.data[64..96])));
        }
        assert_eq!(answers, [1], "the callback failed");
    }
    // Whoever has won, all the money is still there
    assert_eq!(chain.balance(lottery), 6 * price);
}

/// Whoever tries out a call must see the prices that the real one will have to pay. Else a
/// wallet would send a transaction that fails.
#[test]
fn prices_are_right_while_a_call_is_only_tried_out() {
    let mut chain = Chain::new();
    // Far above the lowest base fee
    for _ in 0..3 {
        let burn = chain.deploy(BURN);
        let txs = (USER..USER + 3).map(|user| {
            let action = Action::Call {
                to: burn,
                value: Amount::ZERO,
                input: Vec::new(),
            };
            chain.sign(user, chain.nonce(user), 16_000_000, action)
        });
        let txs = txs.collect();
        chain.add(txs);
    }
    let slot = chain.tip.slot + 1;
    let base_fee = next_base_fee(&chain.spec, &chain.tip, slot).units();
    assert!(base_fee > chain.spec.genesis().rules.min_base_fee.units());
    let mut sandbox = Sandbox::new(&chain.spec, &chain.tip, &chain.store, slot).unwrap();
    assert_eq!(sandbox.base_fee().units(), base_fee);
    let mut try_out = |to: Address, value: u128, input: Vec<u8>| {
        let call = Simulation {
            sender: address(USER),
            to: Some(to),
            value: Amount::from_units(value),
            input,
            steps: Vec::new(),
            gas_limit: 5_000_000,
            encoded_len: 0,
        };
        sandbox.run(&call, None).unwrap()
    };
    let words = [word(1), word(500_000)];
    let price = try_out(KISI_VRF, 0, call("requestPrice(uint32,uint32)", &words));
    assert_eq!(number(&price.output), 1_301_000 * base_fee);
    // One unit too little, and then just enough
    let job = Job::once(address(USER), chain.now() + 60);
    let gas = u128::from(job.gas);
    let needed = (gas + gas / 63 + 2_000_000 + 400 * job.data.len() as u128) * base_fee;
    let mut works = |value| try_out(KISI_SCHEDULER, value, job.input()).receipt.success;
    assert!(!works(needed - 1));
    assert!(works(needed));
}

/// Without elected validators one builder is enough, and the next block answers.
#[test]
fn without_elected_validators_the_next_block_answers() {
    let mut chain = Chain::new();
    let price = chain.base_fee() * 4_000_000;
    chain.ok(USER, KISI_VRF, price, request(16, 20_000, 4));
    let (block, result) = chain.add(vec![]);
    let done = logs_of(&result, KISI_VRF, FULFILLED);
    assert_eq!(done.len(), 1);
    assert_eq!(number(&done[0].data[..32]), block.header.height.into());
}

#[test]
fn requests_without_an_answer_are_refunded_after_255_blocks() {
    let mut chain = Chain::elected();
    let users: Vec<u32> = (USER..USER + USERS).collect();
    let mut ids = Vec::new();
    let mut heights = Vec::new();
    let price = chain.base_fee() * 4_000_000;
    // Only one builder shows links, so that nothing is ever decided
    for part in users.chunks(12) {
        let asks = part
            .iter()
            .map(|i| chain.invoke(*i, KISI_VRF, price, request(1, 20_000, 2)));
        let asks = asks.collect();
        chain.add_by(1, asks);
        let first = ids.len() as u128;
        ids.extend((0..part.len() as u128).map(|i| (2u128 << 64) | (first + i)));
        heights.push(chain.tip.height);
    }
    let paid: Vec<u128> = ids
        .iter()
        .map(|id| chain.request_of(*id).unwrap().1)
        .collect();
    let mut expired = BTreeMap::new();
    while chain.tip.height < heights[2] + 260 {
        let (block, result) = chain.add_by(1, vec![]);
        for log in logs_of(&result, KISI_VRF, EXPIRED) {
            expired.insert(id_of(log), block.header.height);
        }
    }
    assert_eq!(expired.len(), users.len());
    for (place, id) in ids.iter().enumerate() {
        assert_eq!(expired[id], heights[place / 12] + 256, "request {place}");
        assert_eq!(chain.refund(KISI_VRF, address(users[place])), paid[place]);
    }
    assert_eq!(chain.waiting(), 0);
    assert_eq!(chain.balance(KISI_VRF), paid.iter().sum::<u128>());
    // The money can be taken out
    let claim = call("claim(address)", &[address_word(address(USER + 1))]);
    let before = chain.balance(address(USER + 1));
    chain.ok(USER, KISI_VRF, 0, claim);
    assert_eq!(chain.balance(address(USER + 1)), before + paid[0]);
    assert_eq!(chain.refund(KISI_VRF, address(USER)), 0);
}

#[test]
fn jobs_keep_their_rhythm_and_pay_for_each_call() {
    let mut chain = Chain::new();
    let quiet = chain.deploy(&forwarder(KISI_SCHEDULER, RECORD));
    let failing = chain.deploy(&forwarder(KISI_SCHEDULER, FAIL));
    let start = chain.now() + 60;
    let deposit = kisi("10").units();
    let job = Job {
        target: quiet,
        data: vec![1],
        value: 7,
        interval: 60,
        runs: 3,
        ..Job::once(quiet, start)
    };
    let bad = Job {
        target: failing,
        data: vec![1],
        value: 1_000,
        interval: 60,
        ..Job::once(failing, start)
    };
    chain.ok(USER, KISI_SCHEDULER, deposit, job.input());
    chain.ok(USER + 1, KISI_SCHEDULER, deposit, bad.input());
    let mut fees = 0;
    let mut calls = 0;
    // The network is busy only when a job is due
    for round in 0..3 {
        let planned = start + 60 * round;
        let slot = chain.spec.genesis().slot_at(planned).unwrap();
        let slot = if chain.time(slot) < planned {
            slot + 1
        } else {
            slot
        };
        let (_, result) = chain.add_in(slot, vec![]);
        let ran = logs_of(&result, KISI_SCHEDULER, RAN);
        assert_eq!(ran.len(), 2);
        assert_eq!((id_of(ran[0]), id_of(ran[1])), (1, 2));
        // The failed one has given its value back
        let made = &result.automatic.as_ref().unwrap().calls;
        assert_eq!(made[0].received, [(quiet, Amount::from_units(7))]);
        let fee: u128 = ran.iter().map(|log| number(&log.data[32..64])).sum();
        assert_eq!(paid_to(&result, KISI_SCHEDULER), fee);
        let base = next_fee_of(&chain);
        for log in ran {
            let fee = number(&log.data[32..64]);
            assert!(fee >= 800_000 * base && fee < 2_100_000 * base, "{fee}");
        }
        fees += fee;
        calls += 1;
    }
    assert_eq!(chain.job(1).map(|j| j.runs), None, "over after three");
    let bad = chain.job(2).unwrap();
    assert!(bad.paused && bad.failures == 3);
    assert_eq!(chain.balance(quiet), 3 * 7);
    assert_eq!(chain.balance(failing), 0);
    let owed = chain.refund(KISI_SCHEDULER, address(USER));
    assert!(owed > 0 && owed < deposit);
    assert_eq!(chain.balance(KISI_SCHEDULER), owed + bad.deposit);
    assert_eq!(calls, 3);
    assert_eq!(fees, 2 * deposit - 21 - chain.balance(KISI_SCHEDULER));
    // Somebody else cannot make it go on, its owner can
    chain.ok(USER, KISI_SCHEDULER, 1, call("topUp(uint256)", &[word(2)]));
    assert!(chain.job(2).unwrap().paused);
    chain.ok(
        USER + 1,
        KISI_SCHEDULER,
        1,
        call("topUp(uint256)", &[word(2)]),
    );
    let bad = chain.job(2).unwrap();
    assert!(!bad.paused && bad.failures == 0 && bad.next_time > chain.now());
}

/// The base fee of the newest block.
fn next_fee_of(chain: &Chain) -> u128 {
    chain.tip.base_fee.units()
}

/// What one owner may have at most, all of which are over in the same moment. Their
/// values go to accounts that do not exist yet, which costs the scheduler the most.
#[test]
fn a_hundred_jobs_of_one_owner_end_in_the_same_second() {
    let mut chain = Chain::new();
    let start = chain.now() + 600;
    let deposit = kisi("5").units();
    for batch in 0..100u128 / 16 + 1 {
        let steps: Vec<Step> = (batch * 16..100.min(batch * 16 + 16))
            .map(|i| {
                let mut target = [0x77; 20];
                target[19] = i as u8;
                let job = Job {
                    value: 1,
                    ..Job::once(Address::from_bytes(target), start)
                };
                Step {
                    to: KISI_SCHEDULER,
                    value: Amount::from_units(deposit),
                    input: job.input(),
                }
            })
            .collect();
        let tx = chain.sign(USER, chain.nonce(USER), 45_000_000, Action::Batch { steps });
        let outcome = chain.add(vec![tx]).1.outcomes.pop().unwrap();
        assert!(outcome.receipt.success);
    }
    let more = chain.run_tx(
        USER,
        KISI_SCHEDULER,
        deposit,
        Job::once(POOL, start).input(),
    );
    assert!(!more.receipt.success, "one job too many");
    let mut slot = chain.spec.genesis().slot_at(start).unwrap() + 1;
    let mut ran = Vec::new();
    while ran.len() < 100 {
        let (_, result) = chain.add_in(slot, vec![]);
        let done = logs_of(&result, KISI_SCHEDULER, RAN);
        assert!(!done.is_empty(), "nothing moves");
        ran.extend(done.iter().map(|log| id_of(log)));
        slot += 1;
    }
    assert_eq!(ran, (1..=100).collect::<Vec<u128>>(), "by their numbers");
    assert_eq!(chain.waiting_jobs(), 0);
    assert_eq!(
        chain.balance(KISI_SCHEDULER),
        chain.refund(KISI_SCHEDULER, address(USER))
    );
}

impl Chain {
    fn waiting_jobs(&self) -> u128 {
        number(&self.read(KISI_SCHEDULER, call("nextTime()", &[])))
    }
}

/// Every gas limit between the ones that blocks can have, with the worst queues.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn random_numbers_never_run_out_of_gas() {
    // A tenth of the smallest block. It has to be enough for what is written down
    let least = if is_revised() { 1_700_000 } else { 800_000 };
    // The first block with a request writes three new slots
    let mut chain = Chain::new();
    let price = chain.base_fee() * 8_000_000;
    let ask = chain.invoke(USER, KISI_VRF, price, request(16, 2_500_000, 4));
    chain.add(vec![ask]);
    chain.never_fails(KISI_VRF, &vrf_run(), least, 6_000_000, 1_999);

    // Many large and small callbacks that use everything, in all queues
    let burner = chain.deploy(&forwarder(KISI_VRF, BURN));
    for round in 0..3u32 {
        let asks = (0..12u32)
            .map(|i| {
                let gas = [20_000, 100_000, 2_500_000][(i % 3) as usize];
                let k = 2 + ((i + round) % 3) as u8;
                chain.invoke(USER + i, burner, price, request(16, gas, k))
            })
            .collect();
        chain.add(asks);
    }
    assert!(chain.waiting() > 20);
    chain.never_fails(KISI_VRF, &vrf_run(), least, 6_100_000, 997);
    while chain.waiting() > 0 {
        chain.add(vec![]);
    }

    // Small ones only, so that the loop stops after many rounds and at many places
    let asks = (0..30u32)
        .map(|i| chain.invoke(USER + i, burner, price, request(1, 20_000, 2)))
        .collect();
    chain.add(asks);
    chain.never_fails(KISI_VRF, &vrf_run(), least, 6_000_000, 499);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn expiring_requests_never_runs_out_of_gas() {
    let mut chain = Chain::elected();
    let price = chain.base_fee() * 4_000_000;
    let users: Vec<u32> = (USER..USER + USERS).collect();
    for part in users.chunks(18) {
        let asks = part
            .iter()
            .map(|i| chain.invoke(*i, KISI_VRF, price, request(1, 20_000, 2)));
        let asks = asks.collect();
        chain.add_by(1, asks);
    }
    // The newest block that knows nothing of their fate, before they are over
    let last = chain.tip.height + 250;
    while chain.tip.height < last {
        chain.add_by(1, vec![]);
    }
    // Every expiry writes a slot for a new refund, and the scan has to look at 250 blocks
    for _ in 0..8 {
        chain.never_fails(KISI_VRF, &vrf_run_elected(), 800_000, 6_100_000, 1_999);
        chain.add_by(1, vec![]);
    }
}

/// A queue of jobs with the largest data, the largest gas and new accounts for values.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn scheduled_calls_never_run_out_of_gas() {
    let mut chain = Chain::new();
    let burner = chain.deploy(&forwarder(KISI_SCHEDULER, BURN));
    let start = chain.now() + 600;
    let deposit = kisi("30").units();
    let jobs: Vec<Job> = (0..12u64)
        .map(|i| {
            let mut fresh = [0x66; 20];
            fresh[19] = i as u8;
            Job {
                target: if i % 2 == 0 {
                    Address::from_bytes(fresh)
                } else {
                    burner
                },
                data: vec![1; if i % 3 == 0 { 0 } else { 1_024 }],
                value: u128::from(i % 2 == 0),
                gas: if i % 4 == 0 { 2_500_000 } else { 20_000 },
                interval: if i % 5 == 0 { 60 } else { 0 },
                ..Job::once(burner, start)
            }
        })
        .collect();
    for (i, job) in jobs.iter().enumerate() {
        chain.ok(USER + i as u32, KISI_SCHEDULER, deposit, job.input());
    }
    // Some entries only have to be thrown away
    for i in 0..4u32 {
        let extra = Job::once(burner, start);
        chain.ok(USER + 20 + i, KISI_SCHEDULER, deposit, extra.input());
        let id = 13 + u128::from(i);
        chain.ok(
            USER + 20 + i,
            KISI_SCHEDULER,
            0,
            call("cancel(uint256)", &[word(id)]),
        );
    }
    let slot = chain.spec.genesis().slot_at(start).unwrap() + 1;
    chain.add_in(slot - 1, vec![]);
    // Now it is due, but nothing has run yet
    chain.tip.slot = slot;
    chain.never_fails(KISI_SCHEDULER, &scheduler_run(), 100_000, 9_100_000, 1_499);
}

/// A gas limit of 30 million is the smallest that the rules allow. Even the largest job
/// runs then, and so does the largest callback.
#[test]
fn the_largest_job_fits_into_the_smallest_block() {
    let mut chain = Chain::start(smallest_block(), false);
    let burner = chain.deploy(&forwarder(KISI_SCHEDULER, BURN));
    let asker = chain.deploy(&forwarder(KISI_VRF, BURN));
    let job = Job {
        data: vec![1; 1_024],
        gas: 2_500_000,
        ..Job::once(burner, chain.now() + 60)
    };
    chain.ok(USER, KISI_SCHEDULER, kisi("30").units(), job.input());
    let price = chain.base_fee() * 8_000_000;
    chain.ok(USER, asker, price, request(16, 2_500_000, 4));
    let mut ran = false;
    let mut answered = false;
    for _ in 0..12 {
        let (_, result) = chain.add(vec![]);
        ran |= !logs_of(&result, KISI_SCHEDULER, RAN).is_empty();
        answered |= !logs_of(&result, KISI_VRF, FULFILLED).is_empty();
    }
    assert!(ran && answered, "{ran} {answered}");
}

/// The bounds that the contracts rely on, measured with the real prices. The numbers are
/// printed, see `cargo test -- --nocapture`.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_bounds_of_the_contracts_hold() {
    const ALL: u64 = 16_000_000;
    let mut chain = Chain::new();
    let burner = chain.deploy(&forwarder(KISI_VRF, BURN));
    let price = chain.base_fee() * 4_000_000;
    let used = |chain: &Chain| chain.traced(KISI_VRF, &vrf_run(), ALL).0;
    let used_elected = |chain: &Chain| chain.traced(KISI_VRF, &vrf_run_elected(), ALL).0;

    // The first call of all writes three new slots and the ring
    chain.ok(USER, burner, price, request(1, 100_000, 2));
    let first = used(&chain);
    println!("first run, one delivery of 100000: {first}");
    chain.add(vec![]);

    // Serving one more request, on top of its callback
    let ask = |chain: &Chain, count: u32| -> Vec<Transaction> {
        (0..count)
            .map(|i| chain.invoke(USER + i, burner, price, request(16, 100_000, 2)))
            .collect()
    };
    let txs = ask(&chain, 1);
    chain.add(txs);
    let one = used(&chain);
    chain.add(vec![]);
    let txs = ask(&chain, 2);
    chain.add(txs);
    let two = used(&chain);
    chain.add(vec![]);
    let serve = two - one - 100_000;
    println!("SERVE_GAS 150000: one more delivery costs {serve} besides its callback");
    assert!(serve < 150_000);

    // Looking at one more block. The queue remembers how far it has looked, so the
    // test makes it forget, as after blocks in which the gas was used up
    let mut chain = Chain::elected();
    let ask = chain.invoke(USER, KISI_VRF, price, request(1, 20_000, 2));
    chain.add_by(1, vec![ask]);
    let scan = |chain: &mut Chain, blocks: u64| {
        for _ in 0..blocks {
            chain.add_by(1, vec![]);
        }
        // head, tail and cursor of the queue for two validators
        let mut key = word(2).to_vec();
        key.extend(word(4));
        let slot = keccak(&key);
        let mut queue = chain.ledger().storage(KISI_VRF, slot).unwrap();
        let remembered = used_elected(chain);
        queue[8..16].fill(0);
        let forgotten = Override {
            storage: [(slot, queue)].into(),
            ..Override::default()
        };
        let next = chain.tip.slot + 1;
        let mut sandbox = Sandbox::new(&chain.spec, &chain.tip, &chain.store, next).unwrap();
        sandbox.change(KISI_VRF, &forgotten).unwrap();
        let simulation = Simulation {
            sender: SYSTEM_SENDER,
            to: Some(KISI_VRF),
            value: Amount::ZERO,
            input: vrf_run_elected(),
            steps: vec![],
            gas_limit: ALL,
            encoded_len: 0,
        };
        let outcome = sandbox.run(&simulation, None).unwrap();
        assert!(outcome.receipt.success);
        outcome.receipt.gas_used - 21_000 - remembered
    };
    let near = scan(&mut chain, 10);
    let far = scan(&mut chain, 200);
    let step = (far - near) / 200;
    println!("SCAN_GAS 50000: one more block to look at costs {step}, 210 of them {far}");
    assert!(step < 40_000);

    // Ending one more request, with a new slot for its refund
    let mut chain = Chain::elected();
    let ask: Vec<_> = (0..3u32)
        .map(|i| chain.invoke(USER + i, KISI_VRF, price, request(1, 20_000, 2)))
        .collect();
    chain.add_by(1, ask);
    let asked = chain.tip.height;
    let extra = chain.invoke(USER + 3, KISI_VRF, price, request(1, 20_000, 2));
    chain.add_by(1, vec![extra]);
    while chain.tip.height < asked + 255 {
        chain.add_by(1, vec![]);
    }
    let three = used_elected(&chain);
    let mut tracer = Tracer::default();
    let outcome = chain.attempt(KISI_VRF, &vrf_run_elected(), ALL, Some(&mut tracer));
    let expired = outcome.receipt.logs.len() as u64;
    assert_eq!(expired, 3, "three are over");
    let expire = three / expired;
    println!("EXPIRE_GAS 350000: ending a request costs at most {expire} (run of {three})");
    assert!(expire < 350_000);

    // The most that a job can use: the largest data, a new account for its value, a
    // new refund slot, over in one call
    let mut chain = Chain::new();
    let burner = chain.deploy(&forwarder(KISI_SCHEDULER, BURN));
    let start = chain.now() + 600;
    let mut fresh = [0x55; 20];
    let mut run_with = |chain: &mut Chain, user: u32, value: u128, data: usize| {
        fresh[19] += 1;
        let job = Job {
            target: Address::from_bytes(fresh),
            data: vec![1; data],
            value,
            gas: 20_000,
            ..Job::once(burner, start)
        };
        chain.ok(user, KISI_SCHEDULER, kisi("30").units(), job.input());
    };
    run_with(&mut chain, USER, 1, 1_024);
    let slot = chain.spec.genesis().slot_at(start).unwrap() + 1;
    let at = |chain: &Chain| {
        let mut chain = Chain {
            spec: chain.spec.clone(),
            store: chain.store.clone(),
            tip: chain.tip.clone(),
            known: chain.known.clone(),
            supply: chain.supply,
            elected: false,
            checked_in: 0,
            silent: None,
            mixes: BTreeMap::new(),
        };
        chain.tip.slot = slot;
        chain.traced(KISI_SCHEDULER, &scheduler_run(), ALL)
    };
    let (one, calls) = at(&chain);
    let inner: u64 = calls.iter().map(|c| c.gas_used).sum();
    let job_gas = one - inner;
    println!("JOB_GAS 1200000 + 400 per byte: the largest job costs {job_gas} besides its call");
    assert!(job_gas < 1_200_000 + 400 * 1_024);

    // A second job like it, to find what one job costs without the start of the call
    run_with(&mut chain, USER + 1, 1, 1_024);
    let (two, calls) = at(&chain);
    let inner: u64 = calls.iter().map(|c| c.gas_used).sum();
    let per_job = two - one - (inner - calls[0].gas_used);
    println!("one more job of that size: {per_job}");
    assert!(per_job < 1_200_000 + 400 * 1_024);

    // Throwing away a cancelled entry from a queue of 200
    let mut chain = Chain::new();
    let target = chain.deploy(&forwarder(KISI_SCHEDULER, QUIET));
    let start = chain.now() + 3_000;
    let mut id = 0;
    for round in 0..13u32 {
        let user = USER + round;
        let steps: Vec<Step> = (0..16)
            .map(|_| Step {
                to: KISI_SCHEDULER,
                value: kisi("5"),
                input: Job::once(target, start).input(),
            })
            .collect();
        let tx = chain.sign(user, chain.nonce(user), 45_000_000, Action::Batch { steps });
        assert!(
            chain
                .add(vec![tx])
                .1
                .outcomes
                .pop()
                .unwrap()
                .receipt
                .success
        );
        let cancels: Vec<Step> = (0..16)
            .map(|_| {
                id += 1;
                Step {
                    to: KISI_SCHEDULER,
                    value: Amount::ZERO,
                    input: call("cancel(uint256)", &[word(id)]),
                }
            })
            .collect();
        let tx = chain.sign(
            user,
            chain.nonce(user),
            45_000_000,
            Action::Batch { steps: cancels },
        );
        assert!(
            chain
                .add(vec![tx])
                .1
                .outcomes
                .pop()
                .unwrap()
                .receipt
                .success
        );
    }
    chain.tip.slot = chain.spec.genesis().slot_at(start).unwrap() + 1;
    let (all, _) = chain.traced(KISI_SCHEDULER, &scheduler_run(), ALL);
    let take = all / 208;
    println!("TAKE_GAS 600000: throwing away one of 208 entries costs about {take}");
    assert!(all / 208 < 600_000);
    // With little gas it throws away some and stops in time
    chain.never_fails(KISI_SCHEDULER, &scheduler_run(), 100_000, 2_000_000, 997);
}

/// The fee is measured with `TAIL_GAS` for what is written after it.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_job_is_charged_about_what_it_uses() {
    let mut chain = Chain::new();
    let target = chain.deploy(&forwarder(KISI_SCHEDULER, QUIET));
    let start = chain.now() + 600;
    let job = Job {
        value: 1,
        interval: 60,
        ..Job::once(target, start)
    };
    let value = kisi("30").units();
    chain.ok(USER, KISI_SCHEDULER, value, job.input());
    chain.ok(
        USER + 1,
        KISI_SCHEDULER,
        value,
        Job::once(target, start).input(),
    );
    let slot = chain.spec.genesis().slot_at(start).unwrap() + 1;
    let (_, result) = chain.add_in(slot, vec![]);
    let automatic = result.automatic.clone().unwrap();
    let base = chain.tip.base_fee.units();
    let fees: Vec<u128> = logs_of(&result, KISI_SCHEDULER, RAN)
        .iter()
        .map(|log| number(&log.data[32..64]) / base)
        .collect();
    let charged: u128 = fees.iter().map(|fee| fee - 800_000).sum();
    let used = u128::from(automatic.receipt.gas_used);
    println!("two jobs use {used} gas, of which {charged} are charged: {fees:?}");
    // Whatever is not measured is covered by the 800,000 that every call pays
    assert!(used < charged + 2 * 800_000);
}

fn kisi_units(text: &str) -> u128 {
    kisi(text).units()
}

#[test]
fn names_are_rented_and_pay_the_community_pool() {
    let mut chain = Chain::new();
    let owner = address(USER);
    let secret = [7; 32];
    let register = |who: &str, years: u128| {
        call(
            "register(bytes32,address,uint8,bytes32)",
            &[name(who), address_word(owner), word(years), secret],
        )
    };
    let commit = |chain: &Chain, who: &str| {
        let parts = [name(who), address_word(owner), secret].concat();
        chain.invoke(
            USER,
            KISI_NAMES,
            0,
            call("commit(bytes32)", &[keccak(&parts)]),
        )
    };
    let resolve =
        |chain: &Chain, who: &str| chain.read(KISI_NAMES, call("resolve(bytes32)", &[name(who)]));
    let tx = commit(&chain, "budiman");
    chain.add(vec![tx]);
    let pool = chain.balance(POOL);
    chain.wait_a_minute();
    let cheap = chain.run_tx(USER, KISI_NAMES, kisi_units("4"), register("budiman", 1));
    assert!(!cheap.receipt.success);
    let fees = |chain: &Chain, gas: u64| u128::from(gas) * chain.tip.base_fee.units() * 30 / 100;
    assert_eq!(
        chain.balance(POOL),
        pool + fees(&chain, cheap.receipt.gas_used)
    );
    // Too much comes back
    let pool = chain.balance(POOL);
    let outcome = chain.ok(USER, KISI_NAMES, kisi_units("9"), register("budiman", 1));
    let rent = kisi_units("5");
    assert_eq!(
        chain.balance(POOL),
        pool + rent + fees(&chain, outcome.receipt.gas_used)
    );
    assert_eq!(chain.balance(KISI_NAMES), 0);
    assert_eq!(resolve(&chain, "budiman"), address_word(owner));
    // The owner picks the name that others see, and gives it away again
    let primary = call("setPrimary(bytes32)", &[name("budiman")]);
    chain.ok(USER, KISI_NAMES, 0, primary);
    let name_of = call("nameOf(address)", &[address_word(owner)]);
    assert_eq!(chain.read(KISI_NAMES, name_of.clone()), name("budiman"));
    let transfer = call(
        "transfer(bytes32,address)",
        &[name("budiman"), address_word(address(USER + 1))],
    );
    chain.ok(USER, KISI_NAMES, 0, transfer);
    assert_eq!(chain.read(KISI_NAMES, name_of), [0; 32]);
    assert_eq!(resolve(&chain, "budiman"), address_word(address(USER + 1)));
    // Short names cost more, and some are for nobody
    for (who, price) in [("abc", "500"), ("abcd", "100")] {
        let tx = commit(&chain, who);
        chain.add(vec![tx]);
        chain.wait_a_minute();
        let less = kisi_units(price) - 1;
        assert!(
            !chain
                .run_tx(USER, KISI_NAMES, less, register(who, 1))
                .receipt
                .success
        );
        chain.ok(USER, KISI_NAMES, kisi_units(price), register(who, 1));
    }
    let tx = commit(&chain, "faucet");
    chain.add(vec![tx]);
    chain.wait_a_minute();
    let stolen = chain.run_tx(USER, KISI_NAMES, kisi_units("5"), register("faucet", 1));
    assert!(!stolen.receipt.success);
    // After its year it leads nowhere, and after 30 more days it is free
    chain.add_in(chain.tip.slot + YEAR_SLOTS, vec![]);
    assert_eq!(resolve(&chain, "budiman"), [0; 32]);
    let available = call("available(bytes32)", &[name("budiman")]);
    assert_eq!(chain.read(KISI_NAMES, available.clone()), word(0));
    chain.add_in(chain.tip.slot + 30 * 14_400, vec![]);
    assert_eq!(chain.read(KISI_NAMES, available), word(1));
}

/// The wallet checks names with the same rules, see web/src/lib/names.test.ts.
#[test]
fn names_have_the_form_that_wallets_expect() {
    let chain = Chain::new();
    let takes = |text: &str| {
        let simulation = Simulation {
            sender: address(USER),
            to: Some(KISI_NAMES),
            value: Amount::ZERO,
            input: call("price(bytes32,uint8)", &[name(text), word(1)]),
            steps: vec![],
            gas_limit: 16_000_000,
            encoded_len: 0,
        };
        let slot = chain.tip.slot + 1;
        let outcome = simulation.run(&chain.spec, &chain.tip, &chain.store, slot);
        outcome.unwrap().receipt.success
    };
    for good in ["abc", "abcd", "budiman", "a1-b", "007", &"x".repeat(32)] {
        assert!(takes(good), "{good}");
    }
    // A word cannot hold more than 32 characters, so the wallet alone refuses those
    for bad in [
        "", "ab", "-abc", "abc-", "ab--c", "ab c", "büdi", "budi.eth", "ab_c", "Abc",
    ] {
        assert!(!takes(bad), "{bad}");
    }
}

#[test]
fn multisend_pays_all_or_nobody() {
    let mut chain = Chain::new();
    let refusing = chain.deploy(FAIL);
    let disperse = |recipients: &[Address], values: &[u128]| {
        let mut input = call(
            "disperseEther(address[],uint256[])",
            &[word(64), word(96 + 32 * recipients.len() as u128)],
        );
        input.extend(word(recipients.len() as u128));
        recipients
            .iter()
            .for_each(|a| input.extend(address_word(*a)));
        input.extend(word(values.len() as u128));
        values.iter().for_each(|v| input.extend(word(*v)));
        input
    };
    let new: Vec<Address> = (1..=20).map(|i| Address::from_bytes([i; 20])).collect();
    let values: Vec<u128> = (1..=20).collect();
    let mut with_refusal = new.clone();
    with_refusal[19] = refusing;
    let failed = chain.run_tx(USER, MULTI_SEND, 1_000, disperse(&with_refusal, &values));
    assert!(!failed.receipt.success);
    assert!(new.iter().all(|a| chain.balance(*a) == 0));
    chain.ok(USER, MULTI_SEND, 1_000, disperse(&new, &values));
    for (address, value) in new.iter().zip(values) {
        assert_eq!(chain.balance(*address), value);
    }
    assert_eq!(chain.balance(MULTI_SEND), 0);

    // Tokens, taken once
    let built = include_str!("../../contracts/build/Token.json");
    let built: serde_json::Value = serde_json::from_str(built).unwrap();
    let mut init = unhex(built["bytecode"].as_str().unwrap().trim_start_matches("0x"));
    for part in [word(96), word(160), word(1_000_000)] {
        init.extend(part);
    }
    for text in ["Coin", "COIN"] {
        padded(&mut init, text.as_bytes());
    }
    let create = Action::Create {
        value: Amount::ZERO,
        init_code: init,
    };
    let token = chain.send(USER, create).created.unwrap();
    let approve = call(
        "approve(address,uint256)",
        &[address_word(MULTI_SEND), word(1_000)],
    );
    chain.ok(USER, token, 0, approve);
    let mut input = call(
        "disperseToken(address,address[],uint256[])",
        &[address_word(token), word(96), word(96 + 32 * 4)],
    );
    for list in [
        [
            address_word(new[0]),
            address_word(new[1]),
            address_word(new[2]),
        ],
        [word(10), word(20), word(30)],
    ] {
        input.extend(word(3));
        list.iter().for_each(|w| input.extend(w));
    }
    chain.ok(USER, MULTI_SEND, 0, input);
    let balance = |owner| chain.read(token, call("balanceOf(address)", &[address_word(owner)]));
    assert_eq!(balance(new[2]), word(30));
    assert_eq!(balance(MULTI_SEND), word(0));
}

/// The wallet pays up to 300 addresses with one transaction, and refuses one that would
/// take more than three quarters of a block, because automatic calls may take the rest.
/// Addresses that are new, or new to a token, cost much more.
#[test]
fn multisend_pays_hundreds_in_one_block_of_the_smallest_size() {
    let mut chain = Chain::start(smallest_block(), false);
    let room = 30_000_000 * 3 / 4;
    let address_of = |i: u32| {
        let mut bytes = [0x77; 20];
        bytes[..4].copy_from_slice(&i.to_be_bytes());
        Address::from_bytes(bytes)
    };
    let lists = |head: &[Hash], recipients: &[Address]| {
        let count = recipients.len() as u128;
        let first = 32 * (head.len() as u128 + 2);
        let mut words = head.to_vec();
        words.extend([word(first), word(first + 32 * (count + 1)), word(count)]);
        words.extend(recipients.iter().map(|to| address_word(*to)));
        words.push(word(count));
        words.extend((0..count).map(|_| word(1)));
        words
    };
    let ether = |recipients: &[Address]| {
        call(
            "disperseEther(address[],uint256[])",
            &lists(&[], recipients),
        )
    };
    let pay = |chain: &mut Chain, input: Vec<u8>, to: Address, value: u128| {
        let action = Action::Call {
            to,
            value: Amount::from_units(value),
            input,
        };
        let tx = chain.sign(USER, chain.nonce(USER), 29_000_000, action);
        let outcome = chain.add(vec![tx]).1.outcomes.pop().unwrap();
        assert!(outcome.receipt.success);
        outcome.receipt.gas_used
    };
    let old: Vec<Address> = (0..300).map(address_of).collect();
    // Gets them an account
    for part in old.chunks(75) {
        pay(&mut chain, ether(part), MULTI_SEND, part.len() as u128);
    }
    assert!(pay(&mut chain, ether(&old), MULTI_SEND, 300) < room * 2 / 3);
    let new: Vec<Address> = (1_000..1_050).map(address_of).collect();
    assert!(pay(&mut chain, ether(&new), MULTI_SEND, 50) < room * 2 / 3);
}

fn unhex(text: &str) -> Vec<u8> {
    let digits: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let pairs = digits.chunks(2).map(|pair| pair.iter().collect::<String>());
    pairs.map(|p| u8::from_str_radix(&p, 16).unwrap()).collect()
}

#[test]
fn createx_deploys_to_the_address_that_it_predicts() {
    let mut chain = Chain::new();
    let salt = [9; 32];
    let init = deployed(&[0x60, 0x2a, 0x5f, 0x52, 0x60, 0x20, 0x5f, 0xf3]);
    let mut input = call("deployCreate3(bytes32,bytes)", &[salt, word(64)]);
    padded(&mut input, &init);
    let outcome = chain.ok(USER, CREATEX, 0, input);
    // Somebody else's salt is hashed before it counts
    let predict = call("computeCreate3Address(bytes32)", &[keccak(&salt)]);
    let predicted = chain.read(CREATEX, predict);
    assert_eq!(outcome.output, predicted);
    let created = Address::from_bytes(predicted[12..].try_into().unwrap());
    assert_eq!(chain.read(created, vec![]), word(42));
}

/// A small generator of numbers that look random.
#[cfg(not(target_arch = "wasm32"))]
struct Dice(u64);

#[cfg(not(target_arch = "wasm32"))]
impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// What a waiting request and a job should look like.
#[cfg(not(target_arch = "wasm32"))]
struct Asked {
    height: u64,
    validators: u64,
    price: u128,
}

#[cfg(not(target_arch = "wasm32"))]
struct Planned {
    owner: u32,
    next_time: u64,
    interval: u64,
    runs: u64,
    failing: bool,
    failures: u64,
    paused: bool,
}

/// The first block after `height` until which enough different builders have shown a
/// link, counting only blocks in which the contract was called.
#[cfg(not(target_arch = "wasm32"))]
fn deciding(shown: &BTreeMap<u64, Address>, ran: &BTreeSet<u64>, asked: &Asked) -> Option<u64> {
    let mut builders = BTreeSet::new();
    for height in ran.range(asked.height + 1..) {
        if let Some(builder) = shown.get(height) {
            builders.insert(*builder);
        }
        if builders.len() as u64 >= asked.validators {
            return Some(*height);
        }
    }
    None
}

/// Everything mixed over hundreds of blocks, against a simple model.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_random_mix_of_everything_follows_the_rules() {
    let mut chain = Chain::elected();
    let quiet = chain.deploy(&forwarder(KISI_SCHEDULER, QUIET));
    let failing = chain.deploy(&forwarder(KISI_SCHEDULER, FAIL));
    let burning = chain.deploy(&forwarder(KISI_VRF, BURN));
    let recording = chain.deploy(&forwarder(KISI_VRF, RECORD));
    let mut dice = Dice(0x5eed);
    let mut requests: BTreeMap<u128, Asked> = BTreeMap::new();
    let mut jobs: BTreeMap<u128, Planned> = BTreeMap::new();
    let (mut shown, mut ran) = (BTreeMap::new(), BTreeSet::new());
    let (mut next_job, mut fulfilled, mut expired, mut runs, mut pauses) = (0u128, 0, 0, 0, 0);
    let mut queued = [0u128; 5];
    for round in 0..900 {
        let had_requests = !requests.is_empty();
        let mut txs = Vec::new();
        let mut asked_now = Vec::new();
        let mut scheduled = None;
        let mut cancelled = None;
        // For a while only one validator builds, so that requests expire
        let alone = (300..600).contains(&round);
        let user = USER + dice.roll(u64::from(USERS)) as u32;
        match dice.roll(if alone { 12 } else { 6 }) {
            0 | 1 => {
                let k = 2 + dice.roll(3) as u8;
                let gas = [20_000, 60_000, 700_000][dice.roll(3) as usize];
                let requester = if dice.roll(3) == 0 {
                    burning
                } else {
                    recording
                };
                let price = chain.base_fee() * 6_000_000;
                let words = 1 + dice.roll(16) as u32;
                txs.push(chain.invoke(user, requester, price, request(words, gas, k)));
                asked_now.push(u64::from(k));
            }
            2 => {
                let bad = dice.roll(3) == 0;
                let interval = [0, 60, 90, 600][dice.roll(4) as usize];
                let job = Job {
                    data: vec![1; 1 + dice.roll(3) as usize * 40],
                    interval,
                    runs: if interval == 0 { 0 } else { dice.roll(5) },
                    value: u128::from(dice.roll(2) == 0),
                    ..Job::once(
                        if bad { failing } else { quiet },
                        chain.now() + 60 + dice.roll(600),
                    )
                };
                txs.push(chain.invoke(user, KISI_SCHEDULER, kisi_units("20"), job.input()));
                scheduled = Some(Planned {
                    owner: user,
                    next_time: job.start,
                    interval,
                    runs: if interval == 0 { 1 } else { job.runs },
                    failing: bad,
                    failures: 0,
                    paused: false,
                });
            }
            3 if !jobs.is_empty() => {
                let place = dice.roll(jobs.len() as u64) as usize;
                let (id, job) = jobs.iter().nth(place).unwrap();
                let owner = job.owner;
                let input = call("cancel(uint256)", &[word(*id)]);
                txs.push(chain.invoke(owner, KISI_SCHEDULER, 0, input));
                cancelled = Some(*id);
            }
            4 => {
                let system = if dice.roll(2) == 0 {
                    KISI_VRF
                } else {
                    KISI_SCHEDULER
                };
                let input = call("claim(address)", &[address_word(address(user))]);
                if chain.refund(system, address(user)) > 0 {
                    txs.push(chain.invoke(user, system, 0, input));
                }
            }
            _ => {}
        }
        let mut slot = chain.tip.slot + 1 + dice.roll(12);
        if alone {
            slot = (slot..).find(|slot| chain.proposer(*slot) == 1).unwrap();
        }
        let time = chain.time(slot);
        let (block, result) = chain.add_in(slot, txs);
        let height = block.header.height;
        if block.header.random.reveal != [0; 32] {
            shown.insert(height, block.header.proposer);
        }
        if had_requests {
            ran.insert(height);
        }

        // The automatic calls come first, then the transactions
        for log in logs_of(&result, KISI_VRF, FULFILLED) {
            let asked = requests.remove(&id_of(log)).expect("waits");
            let decided_by = number(&log.data[..32]) as u64;
            assert_eq!(Some(decided_by), deciding(&shown, &ran, &asked));
            assert_eq!(log.data[32..64], chain.mixes[&decided_by]);
            assert!(height >= decided_by && decided_by <= asked.height + 255);
            assert!(is_revised() || height <= asked.height + 255);
            fulfilled += 1;
        }
        for log in logs_of(&result, KISI_VRF, EXPIRED) {
            let asked = requests.remove(&id_of(log)).expect("waits");
            assert!(height > asked.height + 255);
            // What is decided never ends without an answer
            let decided = deciding(&shown, &ran, &asked);
            assert!(!is_revised() || decided.is_none_or(|by| by > asked.height + 255));
            expired += 1;
        }
        let mut before = (0, 0);
        for log in logs_of(&result, KISI_SCHEDULER, RAN) {
            let id = id_of(log);
            let job = jobs.get_mut(&id).expect("waits");
            assert!(!job.paused && job.next_time <= time);
            // By time, and by number if that is the same
            assert!((job.next_time, id) > before, "{id}");
            before = (job.next_time, id);
            let success = number(&log.data[..32]) == 1;
            assert_eq!(success, !job.failing);
            job.failures = if success { 0 } else { job.failures + 1 };
            runs += 1;
            if job.runs == 1 {
                jobs.remove(&id);
                continue;
            }
            job.runs = job.runs.saturating_sub(1);
            job.next_time += ((time - job.next_time) / job.interval + 1) * job.interval;
            if job.failures == 3 {
                job.paused = true;
                pauses += 1;
            }
        }
        for (validators, (_, outcome)) in
            asked_now
                .into_iter()
                .zip(
                    block
                        .transactions
                        .iter()
                        .zip(&result.outcomes)
                        .filter(|(tx, _)| {
                            matches!(&tx.body.action, Action::Call { to, .. }
                        if *to == burning || *to == recording)
                        }),
                )
        {
            assert!(outcome.receipt.success);
            let id = (u128::from(validators) << 64) | queued[validators as usize];
            queued[validators as usize] += 1;
            let price = chain.request_of(id).unwrap().1;
            requests.insert(
                id,
                Asked {
                    height,
                    validators,
                    price,
                },
            );
        }
        if let Some(job) = scheduled {
            assert!(result.outcomes.last().unwrap().receipt.success);
            next_job += 1;
            jobs.insert(next_job, job);
        }
        if let Some(id) = cancelled {
            // Unless the job has ended in the same block
            assert_eq!(
                result.outcomes.last().unwrap().receipt.success,
                jobs.remove(&id).is_some()
            );
        }

        if round % 50 == 49 {
            assert_eq!(chain.waiting(), requests.len() as u128);
            let held: u128 = requests.values().map(|r| r.price).sum();
            let users = (USER..USER + USERS)
                .map(address)
                .chain([burning, recording]);
            let refunds: u128 = users.map(|a| chain.refund(KISI_VRF, a)).sum();
            assert_eq!(chain.balance(KISI_VRF), held + refunds);
            let mut deposits = 0;
            for (id, job) in &jobs {
                let state = chain.job(*id).unwrap();
                assert_eq!(state.next_time, job.next_time, "job {id}");
                assert_eq!(state.failures, job.failures);
                assert_eq!(state.paused, job.paused);
                deposits += state.deposit;
            }
            let users = (USER..USER + USERS).map(address);
            let refunds: u128 = users.map(|a| chain.refund(KISI_SCHEDULER, a)).sum();
            assert_eq!(chain.balance(KISI_SCHEDULER), deposits + refunds);
        }
    }
    println!("{fulfilled} answered, {expired} expired, {runs} calls, {pauses} paused");
    assert!(fulfilled > 100 && expired > 0 && runs > 100 && pauses > 0);
}

// What kips/kip-20.md changes. Where the old rules say something else, it is tested too.

/// The next number, calculated a second time from the text of the rule.
fn number_without_link(parent: &Header) -> Hash {
    let tag = sha3_256(&[b"KISI-v1/random-mix-without-link"]);
    let height = parent.height + 1;
    sha3_256(&[&tag, &parent.random.mix, &height.to_le_bytes()])
}

fn linked_height(chain: &Chain, height: u64) -> u64 {
    let out = chain.read(KISI_RANDOM_HEIGHT, word(height.into()).to_vec());
    number(&out) as u64
}

#[test]
fn nobody_chooses_the_number_of_a_block_without_a_link() {
    if !is_revised() {
        return;
    }
    let chain = Chain::elected_with(Some(1));
    let first = (chain.tip.slot + 1..)
        .find(|slot| chain.proposer(*slot) != 1 && chain.proposer(*slot + 1) == 1)
        .unwrap();
    let mut ids = BTreeSet::new();
    let mut numbers = BTreeSet::new();
    for version in 1..20 {
        let tx = chain.pay(USER, POOL, &format!("0.{version:04}"));
        let (spec, link) = (&chain.spec, chain.link(first));
        let new = build_block_with(spec, &chain.tip, &chain.store, first, link, vec![tx]);
        let new = new.unwrap();
        let mut store = chain.store.clone();
        store.write(new.result.update);
        let header = new.block.header;
        ids.insert(header.id());
        let next = build_block_with(spec, &header, &store, first + 1, None, vec![]).unwrap();
        assert_eq!(next.block.header.random.mix, number_without_link(&header));
        numbers.insert(next.block.header.random.mix);
    }
    assert_eq!((ids.len(), numbers.len()), (19, 1));
}

#[test]
fn contracts_can_tell_new_numbers_from_old_ones() {
    if !is_revised() {
        // An address without code answers with nothing
        let chain = Chain::new();
        assert!(chain.read(KISI_RANDOM_HEIGHT, word(1).to_vec()).is_empty());
        return;
    }
    let mut chain = Chain::elected_with(Some(1));
    let mut newest = 0;
    let mut expected = BTreeMap::new();
    for builder in [0, 1, 1, 2, 3, 1, 0] {
        let (block, _) = chain.add_by(builder, vec![]);
        if builder != 1 {
            newest = block.header.height;
        }
        expected.insert(block.header.height, newest);
    }
    for (height, linked) in &expected {
        assert_eq!(linked_height(&chain, *height), *linked);
    }
    assert_eq!(linked_height(&chain, 0), 0);
    assert_eq!(linked_height(&chain, chain.tip.height + 2), 0);
    let first = *expected.keys().next().unwrap();
    while chain.tip.height < first + 254 {
        chain.add_by(2, vec![]);
    }
    assert_eq!(linked_height(&chain, first), first);
    chain.add_by(2, vec![]);
    assert_eq!(linked_height(&chain, first), 0);
    // A network without elected validators has no links
    let chain = Chain::new();
    assert_eq!(linked_height(&chain, chain.tip.height), 0);
}

/// Else a validator without links could add blocks until the turns suit it.
#[test]
fn blocks_without_a_link_do_not_change_the_turns() {
    if !is_revised() {
        return;
    }
    let mut roots = BTreeSet::new();
    let mut numbers = BTreeSet::new();
    for more in 0..3 {
        let mut chain = Chain::elected_with(Some(1));
        // More stake for one of them, or the old list would stay
        let targets = vec![(address(0), kisi("5000"))];
        let action = Action::Stake(StakeAction::Delegate { targets });
        let tx = chain.tx(USER, action);
        let (block, _) = chain.add_by(2, vec![tx]);
        let linked = block.header.random.mix;
        for _ in 0..more {
            chain.add_by(1, vec![]);
            assert_eq!(chain.tip.random.reveal, [0; 32]);
        }
        // The last block before the election has another number each time
        assert!(numbers.insert(chain.tip.random.mix));
        let before = chain.validators().root();
        chain.add_in(3 * PERIOD + 1, vec![]);
        let validators = chain.validators();
        assert_ne!(validators.root(), before);
        let members = validators.members().map(|(_, weight)| weight);
        let members = validators.keys().iter().cloned().zip(members).collect();
        let seed = tagged(b"KISI-v1/election", &linked);
        let expected = kisi_core::ValidatorSet::elected(members, seed);
        assert_eq!(validators.root(), expected.root(), "{more} more blocks");
        roots.insert(validators.root());
    }
    assert_eq!(roots.len(), 1);
}

fn tagged(tag: &[u8], data: &[u8]) -> Hash {
    sha3_256(&[&sha3_256(&[tag]), data])
}

/// Fills the queue for two validators with the heaviest callbacks there are.
#[cfg(not(target_arch = "wasm32"))]
fn fill(chain: &mut Chain, requesters: &[Address], count: u64, more: Vec<Transaction>) {
    let value = chain.base_fee() * 8_000_000;
    let nonce = chain.nonce(USER + 1);
    let mut txs: Vec<_> = (0..count)
        .map(|i| {
            let to = requesters[(nonce + i) as usize % requesters.len()];
            let action = Action::Call {
                to,
                value: Amount::from_units(value),
                input: request(1, 2_500_000, 2),
            };
            chain.sign(USER + 1, nonce + i, 4_000_000, action)
        })
        .collect();
    txs.extend(more);
    let (_, result) = chain.add(txs);
    let ok = |outcome: &Outcome| outcome.receipt.success;
    assert!(result.outcomes.iter().all(ok));
}

/// Before KIP-20, somebody who did not like the result could fill the queue until the
/// request was over.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_result_that_is_known_is_always_delivered() {
    let mut chain = Chain::elected();
    let burner = forwarder(KISI_VRF, BURN);
    let mut requesters = Vec::new();
    for _ in 0..3 {
        requesters.extend(chain.deploy_all(&[&burner, &burner, &burner, &burner]));
    }
    while chain.waiting() < 560 {
        fill(&mut chain, &requesters, 12, vec![]);
    }
    let value = chain.base_fee() * 8_000_000;
    let bet = chain.invoke(USER, KISI_VRF, value, request(1, 20_000, 2));
    fill(&mut chain, &requesters, 8, vec![bet]);
    let asked = chain.tip.height;
    let id = (2 << 64) | (chain.newest_request(2) - 1);
    let mut builders = BTreeSet::new();
    let mut known = None;
    loop {
        let slot = chain.tip.slot + 1;
        builders.insert(chain.proposer(slot));
        let (block, result) = chain.add_in(slot, vec![]);
        let height = block.header.height;
        if builders.len() == 2 && known.is_none() {
            known = Some(height);
        }
        let of = |event: &str| {
            let logs = logs_of(&result, KISI_VRF, event);
            logs.into_iter().find(|log| id_of(log) == id).cloned()
        };
        if let Some(log) = of(FULFILLED) {
            assert!(is_revised());
            assert!(height > asked + 255, "the queue was too short");
            assert_eq!(number(&log.data[..32]) as u64, known.unwrap());
            assert_eq!(log.data[32..64], chain.mixes[&known.unwrap()]);
            break;
        }
        if of(EXPIRED).is_some() {
            // This is the reason for the rule
            assert!(!is_revised());
            break;
        }
        assert!(height < asked + 400);
    }
}

impl Chain {
    /// How many requests this queue has had so far.
    fn newest_request(&self, validators: u8) -> u128 {
        let mut key = word(validators.into()).to_vec();
        key.extend(word(4));
        let queue = self.ledger().storage(KISI_VRF, keccak(&key)).unwrap();
        u64::from_be_bytes(queue[16..24].try_into().unwrap()).into()
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn one_requester_cannot_fill_the_queue() {
    if !is_revised() {
        return;
    }
    let mut chain = Chain::elected();
    let quiet = chain.deploy(&forwarder(KISI_VRF, QUIET));
    let price = chain.base_fee() * 8_000_000;
    let ask =
        |chain: &Chain, user: u32, k: u8| chain.invoke(user, quiet, price, request(1, 20_000, k));
    let waiting = |chain: &Chain| {
        let input = call("waitingOf(address)", &[address_word(quiet)]);
        number(&chain.read(KISI_VRF, input))
    };
    // Only one validator builds, so nothing is decided
    for round in 0..4u32 {
        let txs = (0..16)
            .map(|i| ask(&chain, USER + i, 2 + ((i + round) % 3) as u8))
            .collect();
        chain.add_by(1, txs);
    }
    assert_eq!(waiting(&chain), 64);
    let tx = ask(&chain, USER, 2);
    let (_, result) = chain.add_by(1, vec![tx]);
    let refused = result.outcomes.last().unwrap();
    assert!(!refused.receipt.success);
    assert_eq!(refused.output, selector("TooManyRequests()"));
    // Others still can, and so can this one once it has its answers
    let other = chain.invoke(USER, KISI_VRF, price, request(1, 20_000, 2));
    assert!(chain.add_by(1, vec![other]).1.outcomes[0].receipt.success);
    for builder in [0, 2, 3, 0, 1, 2, 3] {
        chain.add_by(builder, vec![]);
    }
    assert_eq!((waiting(&chain), chain.waiting()), (0, 0));
    let tx = ask(&chain, USER, 2);
    assert!(chain.add_by(1, vec![tx]).1.outcomes[0].receipt.success);
    assert_eq!(waiting(&chain), 1);
}

/// Every block adds decisions to all three queues, whose oldest callbacks are the largest
/// ones. In the smallest block, `run` still has to get through them.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn new_decisions_never_hold_up_the_queue() {
    if !is_revised() {
        return;
    }
    let mut chain = Chain::elected();
    let burners: Vec<_> = (0..6)
        .map(|_| chain.deploy(&forwarder(KISI_VRF, BURN)))
        .collect();
    let price = chain.base_fee() * 8_000_000;
    // By somebody who shows a link
    let run = call("run(bool,uint256)", &[word(1), word(4)]);
    let share = smallest_block() / 10;
    let mut most = 0;
    for round in 0..16u32 {
        let txs = (0..12u32)
            .map(|i| {
                let to = burners[((i + round) % 6) as usize];
                let k = 2 + (i % 3) as u8;
                chain.invoke(USER + i, to, price, request(16, 2_500_000, k))
            })
            .collect();
        chain.add_by(round % 4, txs);
        // The next block by everybody who could build it
        for _ in 0..8 {
            chain.tip.slot += 1;
            // Too little for any callback, so this is only what is written down
            let kept = chain.attempt(KISI_VRF, &run, 2_500_000, None);
            assert!(kept.receipt.success);
            most = most.max(kept.receipt.gas_used - 21_000);
            let served = chain.attempt(KISI_VRF, &run, share, None);
            assert!(
                round < 4 || !served.receipt.logs.is_empty(),
                "round {round}"
            );
        }
    }
    println!("writing down decisions costs at most {most} of {share}");
    assert!(most > 900_000, "this should be the worst case");
    chain.never_fails(KISI_VRF, &run, 1_700_000, 6_100_000, 1_999);
}

/// If there are fewer validators than before, a block without a link could decide with a
/// number that is known already.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_block_without_a_link_decides_nothing() {
    let mut chain = Chain::elected();
    let price = chain.base_fee() * 8_000_000;
    let ask = chain.invoke(USER, KISI_VRF, price, request(1, 20_000, 3));
    chain.add_by(0, vec![ask]);
    chain.add_by(1, vec![]);
    chain.add_by(1, vec![]);
    let answers = |fresh, validators| {
        let run = call("run(bool,uint256)", &[word(fresh), word(validators)]);
        let outcome = chain.attempt(KISI_VRF, &run, 6_000_000, None);
        outcome.receipt.logs.len()
    };
    // One of three builders is enough if there is only one validator left
    assert_eq!((answers(1, 4), answers(1, 1)), (0, 1));
    assert_eq!(answers(0, 1), usize::from(!is_revised()));
}

/// A new slot costs 30 times as much as a used one. Once the contract has what it needs, an
/// answer must not need any more of them.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn answers_use_the_same_places_again() {
    if !is_revised() {
        // The old code writes a ring of 256 places first
        return;
    }
    let mut chain = Chain::elected();
    let quiet = chain.deploy(&forwarder(KISI_VRF, QUIET));
    let mut costs = Vec::new();
    for _ in 0..6 {
        let price = chain.base_fee() * 8_000_000;
        let ask = chain.invoke(USER, quiet, price, request(1, 20_000, 2));
        chain.add_by(0, vec![ask]);
        let mut cost = 0;
        for builder in [1, 2, 3] {
            let (_, result) = chain.add_by(builder, vec![]);
            cost += result.automatic.map_or(0, |a| a.receipt.gas_used);
        }
        assert_eq!(chain.waiting(), 0);
        costs.push(cost);
    }
    println!("{costs:?}");
    assert!(costs[1..].iter().all(|cost| *cost < 200_000), "{costs:?}");
}

fn commit_name(who: u32, secret: Hash) -> Vec<u8> {
    let parts = [name("budiman"), address_word(address(who)), secret].concat();
    call("commit(bytes32)", &[keccak(&parts)])
}

fn register_name(who: u32, secret: Hash) -> Vec<u8> {
    call(
        "register(bytes32,address,uint8,bytes32)",
        &[name("budiman"), address_word(address(who)), word(1), secret],
    )
}

#[test]
fn nobody_takes_a_name_while_somebody_registers_it() {
    let mut chain = Chain::new();
    let secret = [7; 32];
    let rent = kisi_units("5");
    chain.ok(USER, KISI_NAMES, 0, commit_name(USER, secret));
    let ready = chain.now() + 60;
    if is_revised() {
        let early = chain.run_tx(USER, KISI_NAMES, rent, register_name(USER, secret));
        assert!(!early.receipt.success);
        assert_eq!(
            early.output,
            call("CommitmentTooNew(uint256)", &[word(ready.into())])
        );
        chain.add_in(chain.tip.slot + 7, vec![]);
        // One slot is missing
        let early = chain.run_tx(USER, KISI_NAMES, rent, register_name(USER, secret));
        assert!(!early.receipt.success);
        assert_eq!(chain.now(), ready - 6);
    }
    // The registration waits, and a thief leaves it out of one block
    let waiting = register_name(USER, secret);
    chain.ok(USER + 1, KISI_NAMES, 0, commit_name(USER + 1, secret));
    let thief = chain.invoke(USER + 1, KISI_NAMES, rent, register_name(USER + 1, secret));
    let waiting = chain.invoke(USER, KISI_NAMES, rent, waiting);
    let (_, result) = chain.add(vec![thief, waiting]);
    let won: Vec<_> = result.outcomes.iter().map(|o| o.receipt.success).collect();
    assert_eq!(won, [!is_revised(), is_revised()]);
}

/// The upgrade comes while names, a commitment and requests are there. None is lost, and
/// every block before it is the same as without it.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn nothing_is_lost_at_the_upgrade() {
    if !is_revised() {
        return;
    }
    const AT: u64 = 2 * PERIOD + 60;
    let run = |revised: Option<u64>| {
        let spec = spec_with(60_000_000, true, revised).unwrap();
        let mut chain = Chain::elected_on(spec, None);
        let recorder = chain.deploy(&forwarder(KISI_VRF, RECORD));
        let burner = chain.deploy(&forwarder(KISI_VRF, BURN));
        let secret = [7; 32];
        let price = chain.base_fee() * 8_000_000;
        chain.ok(USER, KISI_NAMES, 0, commit_name(USER, secret));
        chain.ok(
            USER,
            KISI_NAMES,
            kisi_units("5"),
            register_name(USER, secret),
        );
        // Decided before, but the callbacks are too large for one block
        let asks = (0..9).map(|i| chain.invoke(USER + i, burner, price, request(1, 2_500_000, 2)));
        let asks = asks.collect();
        chain.add_by(0, asks);
        // Nobody can decide these yet
        let asks = (0..3).map(|i| chain.invoke(USER + i, recorder, price, request(2, 30_000, 4)));
        let asks = asks.collect();
        chain.add_by(0, asks);
        chain.add_by(1, vec![]);
        assert!(chain.tip.slot < AT);
        let waiting = chain.waiting();
        let held = chain.balance(KISI_VRF);
        (chain, waiting, held)
    };
    let (mut chain, waiting, held) = run(Some(AT));
    let (old, ..) = run(None);
    assert_eq!(chain.tip, old.tip, "the same until the upgrade");
    assert!(waiting > 3 && held > 0);

    // Somebody is between the two steps
    let secret = [8; 32];
    let parts = [name("sari"), address_word(address(USER)), secret].concat();
    chain.ok(
        USER,
        KISI_NAMES,
        0,
        call("commit(bytes32)", &[keccak(&parts)]),
    );
    let code = |chain: &Chain, at| keccak(&chain.ledger().code(at).unwrap().unwrap());
    let waiting = chain.waiting();
    let before = [KISI_VRF, KISI_NAMES].map(|at| code(&chain, at));
    let mut done = BTreeMap::new();
    let mut asked = 0;
    let mut crossed = false;
    while chain.waiting() > 0 {
        let slot = if crossed { chain.tip.slot + 1 } else { AT };
        let (block, result) = chain.add_in(slot, vec![]);
        crossed = true;
        assert!(logs_of(&result, KISI_VRF, EXPIRED).is_empty());
        for log in logs_of(&result, KISI_VRF, FULFILLED) {
            let decided = number(&log.data[..32]) as u64;
            assert_eq!(log.data[32..64], chain.mixes[&decided]);
            done.insert(id_of(log), (decided, block.header.height));
            asked += 1;
        }
    }
    assert_eq!(asked, waiting);
    let after = [KISI_VRF, KISI_NAMES].map(|at| code(&chain, at));
    assert!(before[0] != after[0] && before[1] != after[1]);
    // The first ones belong to a block from before the upgrade
    let (decided, delivered) = done.iter().find(|(id, _)| **id >> 64 == 2).unwrap().1;
    assert!(decided < delivered);
    assert_eq!(chain.balance(KISI_VRF), 0);
    let owner = chain.read(KISI_NAMES, call("resolve(bytes32)", &[name("budiman")]));
    assert_eq!(owner, address_word(address(USER)));
    chain.add_in(chain.tip.slot + 10, vec![]);
    let register = call(
        "register(bytes32,address,uint8,bytes32)",
        &[name("sari"), address_word(address(USER)), word(1), secret],
    );
    chain.ok(USER, KISI_NAMES, kisi_units("100"), register);
}

/// The game of docs/BOX.md, which needs the same network.
#[path = "parts/box.rs"]
mod kisi_box;
