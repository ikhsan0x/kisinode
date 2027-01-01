//! Batches, sponsors, sessions, random numbers, system contracts and the price of new
//! data: everything from kips/kip-2.md to kip-6.md. Runs natively and on wasm32.

use std::{cell::Cell, collections::BTreeSet, sync::OnceLock};

use kisi_core::{
    Action, Address, Amount, ChainSpec, Genesis, KISI_RANDOM, MULTICALL, Rules, Step, Transaction,
    TransactionBody, TransactionError, Upgrade, WRAPPED_KISI,
    block::{Block, Header},
    crypto::{Domain, Hash, OneTimeKeys, SecretKey, sha3_256},
    evm::{
        ACCOUNT_SIGNATURE, CallError, CallKind, MAX_CALL_GAS, NEW_ACCOUNT_GAS, Outcome, Trace,
        Tracer, keccak,
    },
    ledger::{
        BlockError, BlockOverride, InvalidTransaction, Ledger, Override, Sandbox, Simulation,
        build_block_with, genesis_block, most_gas, required_gas, trace_block, validators_after,
        verify_block,
    },
    randomness::Links,
    session::{SessionAction, SessionError, Target},
    staking::{StakeAction, StakingRules},
    state::{MemoryStore, StateStore},
    wallet::{Account, SeedPhrase},
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const CHAIN_ID: u64 = 5_474;
const START: u64 = 1_800_000_000;
const POOL: Address = Address::from_bytes([0xcc; 20]);
/// Batches and all the others exist from this slot on.
const ACTIVE: u64 = 50;
const PERIOD: u64 = 20;
/// Accounts with money. The two after them have none, and the last two are validators.
const RICH: u32 = 3;
const POOR: u32 = 3;
const VALIDATORS: [u32; 2] = [5, 6];
const PRICE: u128 = 2_000_000_000;

fn kisi(text: &str) -> Amount {
    text.parse().unwrap()
}

fn account(index: u32) -> &'static Account {
    static ACCOUNTS: OnceLock<Vec<Account>> = OnceLock::new();
    let accounts = ACCOUNTS.get_or_init(|| {
        let phrase = SeedPhrase::from_entropy(&[3; 32]);
        (0..7).map(|i| Account::new(&phrase, i, 0)).collect()
    });
    &accounts[index as usize]
}

fn key(index: u32) -> SecretKey {
    Account::new(&SeedPhrase::from_entropy(&[3; 32]), index, 0).into_key()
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

fn call(signature: &str, arguments: &[Hash]) -> Vec<u8> {
    let mut input = keccak(signature.as_bytes())[..4].to_vec();
    arguments.iter().for_each(|word| input.extend(word));
    input
}

fn unhex(text: &str) -> Vec<u8> {
    let digits: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let pairs = digits.chunks(2).map(|pair| pair.iter().collect::<String>());
    pairs.map(|p| u8::from_str_radix(&p, 16).unwrap()).collect()
}

/// Init code for a contract with this code.
fn deployed(code: &[u8]) -> Vec<u8> {
    let len = (code.len() as u16).to_be_bytes();
    let mut init = vec![0x61, len[0], len[1], 0x80, 0x60, 10, 0x5f, 0x39, 0x5f, 0xf3];
    init.extend(code);
    init
}

fn step(to: Address, value: &str, input: Vec<u8>) -> Step {
    Step {
        to,
        value: kisi(value),
        input,
    }
}

struct Chain {
    spec: ChainSpec,
    store: MemoryStore,
    tip: Header,
    /// Everybody who may have money, which has to add up after every block.
    known: BTreeSet<Address>,
    supply: u128,
}

impl Chain {
    /// Before the upgrade.
    fn old() -> Self {
        let genesis = Genesis {
            chain_id: CHAIN_ID,
            start_time: START,
            rules: Rules::default(),
            community_pool: POOL,
            validators: VALIDATORS.map(|i| account(i).public_key()).to_vec(),
            balances: (0..RICH).map(|i| (address(i), kisi("1000"))).collect(),
            nonces: vec![],
        };
        let staking = StakingRules {
            period_slots: PERIOD,
            max_validators: 4,
            min_stake: kisi("1"),
            unbonding_periods: 3,
            // Nobody is elected, so the balances stay easy to count
            min_total_stake: kisi("100000"),
            min_validators: 2,
            faucet: None,
        };
        let upgrades = vec![
            Upgrade {
                slot: 1,
                contracts: true,
                staking: Some(staking),
                ..Upgrade::default()
            },
            Upgrade {
                slot: ACTIVE,
                rules: Some(Rules {
                    gas_limit: 60_000_000,
                    ..Rules::default()
                }),
                extended: true,
                ..Upgrade::default()
            },
        ];
        let spec = ChainSpec::new(genesis, upgrades).unwrap();
        let mut store = MemoryStore::default();
        let (tip, update) = genesis_block(&spec, &store).unwrap();
        store.write(update);
        let system = [WRAPPED_KISI, MULTICALL];
        Self {
            spec,
            store,
            tip,
            known: (0..7).map(address).chain([POOL]).chain(system).collect(),
            supply: kisi("3000").units(),
        }
    }

    fn new() -> Self {
        let mut chain = Self::old();
        // Everybody with money has sent something, so their keys are known
        let hello = |i| chain.sign(i, 0, chain.pay(POOL, "0.001"));
        let txs = (0..RICH).map(hello).collect();
        chain.add_in(ACTIVE, txs);
        chain
    }

    fn pay(&self, to: Address, value: &str) -> Action {
        Action::Call {
            to,
            value: kisi(value),
            input: vec![],
        }
    }

    fn body(&self, sender: u32, nonce: u64, action: Action) -> TransactionBody {
        TransactionBody {
            chain_id: CHAIN_ID,
            nonce,
            sender: address(sender),
            gas_limit: 5_000_000,
            max_fee_per_gas: Amount::from_units(PRICE),
            max_tip_per_gas: Amount::ZERO,
            action,
        }
    }

    fn sign(&self, sender: u32, nonce: u64, action: Action) -> Transaction {
        let first = self.ledger().public_key(address(sender)).unwrap().is_none();
        account(sender).sign(
            self.body(sender, nonce, action),
            first && nonce == 0,
            &[0; 32],
        )
    }

    fn nonce(&self, sender: u32) -> u64 {
        self.ledger().account(address(sender)).unwrap().nonce
    }

    fn ledger(&self) -> Ledger<'_, MemoryStore> {
        Ledger::at(&self.tip, &self.store)
    }

    fn balance(&self, address: Address) -> Amount {
        self.ledger().account(address).unwrap().balance
    }

    /// The link that whoever has its turn in `slot` has to show.
    fn link(&self, slot: u64) -> Option<Hash> {
        let validators = validators_after(&self.spec, &self.tip, &self.store).unwrap();
        let proposer = validators.proposer_address(slot);
        let index = VALIDATORS.into_iter().find(|i| address(*i) == proposer);
        let links = self.ledger().links(proposer).unwrap()?;
        let own = Links::new(&key(index.unwrap()), &self.spec.hash(), links.period);
        Some(own.reveal(links.left))
    }

    fn add_in(&mut self, slot: u64, txs: Vec<Transaction>) -> (Block, Vec<Outcome>) {
        let link = self.link(slot);
        let count = txs.len();
        let new = build_block_with(&self.spec, &self.tip, &self.store, slot, link, txs).unwrap();
        assert_eq!(new.rejected, []);
        let block = new.block;
        assert_eq!(block.transactions.len(), count);
        // Like a block from another node, after it went over the network
        let block: Block = borsh::from_slice(&borsh::to_vec(&block).unwrap()).unwrap();
        let result = verify_block(&self.spec, &self.tip, &self.store, &block).unwrap();
        assert_eq!(result.outcomes, new.result.outcomes);
        self.known.extend(result.accounts.iter().map(|(a, _)| *a));
        // An empty list, such as that of the sessions, must not take up room
        let mut values = result.update.values.iter();
        assert!(!values.any(|(_, value)| value.as_deref() == Some(&[0; 4])));
        self.store.write(result.update);
        self.tip = block.header.clone();
        let balances = self.known.iter().map(|a| self.balance(*a).units());
        assert_eq!(balances.sum::<u128>(), self.supply);
        (block, result.outcomes)
    }

    fn add(&mut self, tx: Transaction) -> Outcome {
        self.add_in(self.tip.slot + 1, vec![tx]).1.remove(0)
    }

    fn send(&mut self, sender: u32, action: Action) -> Outcome {
        self.add(self.sign(sender, self.nonce(sender), action))
    }

    fn reject(&self, tx: Transaction) -> InvalidTransaction {
        self.reject_in(self.tip.slot + 1, tx)
    }

    fn reject_in(&self, slot: u64, tx: Transaction) -> InvalidTransaction {
        let link = self.link(slot);
        let new = build_block_with(&self.spec, &self.tip, &self.store, slot, link, [tx]);
        new.unwrap().rejected[0].1
    }

    fn read(&self, to: Address, input: Vec<u8>) -> Vec<u8> {
        let slot = self.tip.slot + 1;
        let simulation = Simulation {
            sender: address(1),
            to: Some(to),
            value: Amount::ZERO,
            input,
            steps: vec![],
            gas_limit: most_gas(&self.spec, slot),
            encoded_len: 0,
        };
        let outcome = simulation.run(&self.spec, &self.tip, &self.store, slot);
        let outcome = outcome.unwrap();
        assert!(outcome.receipt.success, "{:?}", outcome.output);
        outcome.output
    }

    fn wrapped(&self, owner: Address) -> Vec<u8> {
        self.read(
            WRAPPED_KISI,
            call("balanceOf(address)", &[address_word(owner)]),
        )
    }

    fn deploy(&mut self, code: &[u8]) -> Address {
        let action = Action::Create {
            value: Amount::ZERO,
            init_code: deployed(code),
        };
        let outcome = self.send(0, action);
        assert!(outcome.receipt.success);
        outcome.created.unwrap()
    }

    /// Opens a session of account 0, whose seed is its number.
    fn open(&mut self, limit: &str, payments: bool, targets: Vec<Target>) -> (OneTimeKeys, u64) {
        let number = self.nonce(0);
        let keys = OneTimeKeys::new([number as u8; 32], address(0).as_bytes(), number);
        let time = self.spec.genesis().slot_time(self.tip.slot);
        let outcome = self.send(
            0,
            Action::Session(SessionAction::Open {
                root: keys.root(),
                expires: time + 600,
                limit: kisi(limit),
                payments,
                targets,
            }),
        );
        assert!(outcome.receipt.success);
        (keys, number)
    }

    fn in_session(&self, (keys, number): &(OneTimeKeys, u64), action: Action) -> Transaction {
        let mut body = self.body(0, self.nonce(0), action);
        body.gas_limit = 1_000_000;
        Transaction::sign_in_session(body, keys, *number).unwrap()
    }
}

fn batch(steps: Vec<Step>) -> Action {
    Action::Batch { steps }
}

fn fee(gas: u64) -> u128 {
    // The base fee stays at the lowest price, and there are no tips
    u128::from(gas) * 1_000_000_000
}

#[test]
fn nothing_of_it_exists_before_the_upgrade() {
    let mut chain = Chain::old();
    let not_yet = InvalidTransaction::Malformed(TransactionError::NotSupported);
    let steps = vec![step(POOL, "1", vec![])];
    let sponsor = address(1);
    let open = SessionAction::Open {
        root: [0; 16],
        expires: START + 1_000,
        limit: kisi("1"),
        payments: true,
        targets: vec![],
    };
    let (period, link) = (1, [1; 32]);
    for action in [
        batch(steps.clone()),
        Action::Sponsored { sponsor, steps },
        Action::Session(open),
        Action::Stake(StakeAction::CheckInWithLink { period, link }),
    ] {
        let sender = if matches!(action, Action::Stake(_)) {
            5
        } else {
            0
        };
        assert_eq!(chain.reject(chain.sign(sender, 0, action)), not_yet);
    }
    let keys = OneTimeKeys::new([0; 32], address(0).as_bytes(), 0);
    let body = chain.body(0, 1, chain.pay(POOL, "1"));
    let small = Transaction::sign_in_session(body, &keys, 0).unwrap();
    chain.send(0, chain.pay(POOL, "1"));
    assert_eq!(chain.reject(small), not_yet);

    // The header has not grown yet either
    assert!(!chain.tip.has_random());
    let before = borsh::to_vec(&chain.tip).unwrap().len();
    chain.add_in(ACTIVE, vec![chain.sign(1, 0, chain.pay(POOL, "1"))]);
    assert!(chain.tip.has_random());
    assert_eq!(borsh::to_vec(&chain.tip).unwrap().len(), before + 64);
}

#[test]
fn a_batch_pays_many_with_one_signature() {
    let mut chain = Chain::new();
    let before = chain.balance(address(0)).units();
    let new = Address::from_bytes([0x77; 20]);
    let steps = vec![
        step(address(1), "1", vec![]),
        step(address(2), "2", vec![]),
        step(new, "3", vec![]),
    ];
    let tx = chain.sign(0, 1, batch(steps));
    let len = tx.encode().len();
    let outcome = chain.add(tx);
    assert!(outcome.receipt.success);
    // Far less than three transactions, even with the price of a new account
    let gas = 21_000 + 300 * len as u64 + 3 * 9_000 + NEW_ACCOUNT_GAS;
    assert_eq!(outcome.receipt.gas_used, gas);
    assert_eq!(chain.balance(new), kisi("3"));
    let paid = kisi("6").units() + fee(gas);
    assert_eq!(chain.balance(address(0)).units(), before - paid);
    assert_eq!(chain.nonce(0), 2);
}

#[test]
fn a_batch_does_everything_or_nothing() {
    let mut chain = Chain::new();
    let one = kisi("1").units();
    let take = |amount: u128| {
        let arguments = [
            address_word(address(0)),
            address_word(address(1)),
            word(amount),
        ];
        call("transferFrom(address,address,uint256)", &arguments)
    };
    let approve = call(
        "approve(address,uint256)",
        &[address_word(address(0)), word(one)],
    );
    // Every step sees what the ones before it did
    let steps = |amount| {
        vec![
            step(WRAPPED_KISI, "5", call("deposit()", &[])),
            step(WRAPPED_KISI, "0", approve.clone()),
            step(WRAPPED_KISI, "0", take(amount)),
            step(address(2), "1", vec![]),
        ]
    };
    let outcome = chain.send(0, batch(steps(one)));
    assert!(outcome.receipt.success);
    assert_eq!(outcome.receipt.logs.len(), 3);
    assert_eq!(chain.wrapped(address(0)), word(4 * one));
    assert_eq!(chain.wrapped(address(1)), word(one));

    let (balance, other) = (chain.balance(address(0)), chain.balance(address(2)));
    let outcome = chain.send(0, batch(steps(one + 1)));
    assert!(!outcome.receipt.success);
    assert_eq!(outcome.receipt.logs, []);
    assert_eq!(outcome.output, keccak(b"InsufficientAllowance()")[..4]);
    assert_eq!(chain.wrapped(address(0)), word(4 * one));
    assert_eq!(chain.balance(address(2)), other);
    let paid = fee(outcome.receipt.gas_used);
    assert_eq!(chain.balance(address(0)).units(), balance.units() - paid);
    assert_eq!(chain.nonce(0), 3);

    // Too little gas for the last step also undoes the first one
    let mut body = chain.body(0, 3, batch(steps(one)));
    body.gas_limit = required_gas(chain.spec.rules_at(ACTIVE), &body.action, 3_200) + 30_000;
    let limit = body.gas_limit;
    let outcome = chain.add(account(0).sign(body, false, &[0; 32]));
    assert!(!outcome.receipt.success);
    assert_eq!(outcome.receipt.gas_used, limit);
    assert_eq!(chain.wrapped(address(1)), word(one));

    let steps = vec![step(POOL, "0", vec![]); 17];
    let wrong = InvalidTransaction::Malformed(TransactionError::WrongSteps);
    assert_eq!(chain.reject(chain.sign(0, 4, batch(steps))), wrong);
    assert_eq!(chain.reject(chain.sign(0, 4, batch(vec![]))), wrong);
    // The sum counts, not only each part
    let steps = vec![step(POOL, "600", vec![]); 2];
    let poor = InvalidTransaction::InsufficientBalance;
    assert_eq!(chain.reject(chain.sign(0, 4, batch(steps))), poor);
}

#[test]
fn a_sponsor_pays_for_somebody_without_money() {
    let mut chain = Chain::new();
    let sponsored = |sponsor: u32| Action::Sponsored {
        sponsor: address(sponsor),
        steps: vec![step(WRAPPED_KISI, "0", {
            call("approve(address,uint256)", &[address_word(POOL), word(1)])
        })],
    };
    let sign = |chain: &Chain, sender, by: Option<u32>, action| {
        let tx = chain.sign(sender, chain.nonce(sender), action);
        match by {
            Some(by) => tx.sign_as_sponsor(&key(by), &[0; 32]).unwrap(),
            None => tx,
        }
    };
    let before = chain.balance(address(1)).units();
    let outcome = chain.add(sign(&chain, POOR, Some(1), sponsored(1)));
    assert!(outcome.receipt.success);
    let paid = fee(outcome.receipt.gas_used);
    assert_eq!(chain.balance(address(1)).units(), before - paid);
    assert_eq!(chain.balance(address(POOR)), Amount::ZERO);
    assert_eq!((chain.nonce(POOR), chain.nonce(1)), (1, 1));

    let malformed = InvalidTransaction::Malformed;
    let wrong = malformed(TransactionError::WrongSponsor);
    let reject = |by, action| chain.reject(sign(&chain, POOR, by, action));
    // Nobody can be made to pay
    assert_eq!(reject(None, sponsored(1)), wrong);
    let forged = matches!(
        reject(Some(2), sponsored(1)),
        InvalidTransaction::Malformed(TransactionError::Signature(_))
    );
    assert!(forged);
    // A validator has never sent anything, so nobody knows its key
    let poor = InvalidTransaction::SponsorCannotPay;
    assert_eq!(reject(Some(4), sponsored(4)), poor);
    assert_eq!(chain.reject(sign(&chain, 1, Some(1), sponsored(1))), wrong);
    let own = chain.sign(0, 1, chain.pay(POOL, "1"));
    assert!(own.sign_as_sponsor(&key(1), &[0; 32]).is_none());

    // The sponsor pays the fee, but never the value
    let action = Action::Sponsored {
        sponsor: address(1),
        steps: vec![step(POOL, "1", vec![])],
    };
    let refused = InvalidTransaction::InsufficientBalance;
    assert_eq!(reject(Some(1), action.clone()), refused);
    chain.send(0, chain.pay(address(POOR), "1"));
    let before = chain.balance(address(1)).units();
    let outcome = chain.add(sign(&chain, POOR, Some(1), action));
    assert!(outcome.receipt.success);
    assert_eq!(chain.balance(address(POOR)), Amount::ZERO);
    let paid = fee(outcome.receipt.gas_used);
    assert_eq!(chain.balance(address(1)).units(), before - paid);
}

#[test]
fn payments_in_a_session_need_a_quarter_of_the_gas() {
    let mut chain = Chain::new();
    let usual = chain.send(0, chain.pay(address(1), "1")).receipt.gas_used;
    assert_eq!(usual, 782_700);
    let session = chain.open("2", true, vec![]);
    let tx = chain.in_session(&session, chain.pay(address(1), "1"));
    assert_eq!(tx.encode().len(), 552);
    let gas = chain.add(tx).receipt.gas_used;
    assert_eq!(gas, 186_600);
    let left = || {
        let sessions = chain.ledger().sessions(address(0)).unwrap();
        sessions.iter().next().unwrap().left.units()
    };
    assert_eq!(left(), kisi("1").units() - fee(gas));

    // The fee counts too, so another whole KISI is too much
    let limit = InvalidTransaction::Session(SessionError::LimitReached);
    let pay = |amount| chain.in_session(&session, chain.pay(address(1), amount));
    assert_eq!(chain.reject(pay("1")), limit);
    // Even if the real fee would fit, the highest possible one has to
    assert_eq!(chain.reject(pay("0.998")), limit);
    let tx = pay("0.99");
    chain.add(tx);
}

#[test]
fn a_session_opens_and_pays_in_the_same_block() {
    let mut chain = Chain::new();
    let keys = OneTimeKeys::new([9; 32], address(0).as_bytes(), 1);
    let open = Action::Session(SessionAction::Open {
        root: keys.root(),
        expires: chain.spec.genesis().slot_time(ACTIVE) + 3_600,
        limit: kisi("10"),
        payments: true,
        targets: vec![Target {
            contract: address(1),
            functions: vec![[1; 4]],
            tokens: None,
        }],
    });
    let mut txs = vec![chain.sign(0, 1, open)];
    let opening = txs[0].encode().len() as u64;
    for nonce in 2..12 {
        let mut body = chain.body(0, nonce, chain.pay(address(2), "0.1"));
        body.gas_limit = 186_600;
        txs.push(Transaction::sign_in_session(body, &keys, 1).unwrap());
    }
    let before = chain.balance(address(2)).units();
    let (block, outcomes) = chain.add_in(ACTIVE + 1, txs);
    assert_eq!(block.transactions.len(), 11);
    // Everybody has to keep the session: 220 bytes, and 33 for the target
    let gas = 21_000 + 300 * opening + 1_000 * (220 + 33);
    assert_eq!(outcomes[0].receipt.gas_used, gas);
    assert_eq!(
        chain.balance(address(2)).units(),
        before + kisi("1").units()
    );
}

#[test]
fn a_session_does_only_what_it_may() {
    let mut chain = Chain::new();
    let refused = InvalidTransaction::Session(SessionError::NotAllowed);
    let deposit = || call("deposit()", &[]);
    let target = Target {
        contract: WRAPPED_KISI,
        functions: vec![deposit()[..4].try_into().unwrap()],
        tokens: None,
    };
    let session = chain.open("5", false, vec![target]);
    let one = |to, value, input| Action::Call {
        to,
        value: kisi(value),
        input,
    };
    let withdraw = call("withdraw(uint256)", &[word(1)]);
    let new_key = account(1).public_key();
    for action in [
        chain.pay(address(1), "1"),
        one(WRAPPED_KISI, "0", withdraw.clone()),
        batch(vec![
            step(WRAPPED_KISI, "1", deposit()),
            step(WRAPPED_KISI, "0", withdraw),
        ]),
        Action::RotateKey { new_key },
        Action::Stake(StakeAction::Withdraw),
        Action::Session(SessionAction::Close { number: session.1 }),
        Action::Create {
            value: Amount::ZERO,
            init_code: vec![],
        },
    ] {
        assert_eq!(chain.reject(chain.in_session(&session, action)), refused);
    }
    let tx = chain.in_session(&session, one(WRAPPED_KISI, "1", deposit()));
    assert!(chain.add(tx).receipt.success);
    assert_eq!(chain.wrapped(address(0)), word(kisi("1").units()));

    // A batch that fails spends its fee, but not its value
    let left = |chain: &Chain| {
        let sessions = chain.ledger().sessions(address(0)).unwrap();
        sessions.iter().next().unwrap().left.units()
    };
    let before = left(&chain);
    let steps = vec![
        step(WRAPPED_KISI, "1", deposit()),
        step(WRAPPED_KISI, "1", [deposit(), vec![0; 900]].concat()),
    ];
    let mut body = chain.body(0, chain.nonce(0), batch(steps));
    body.gas_limit = 520_000;
    let tx = Transaction::sign_in_session(body, &session.0, session.1).unwrap();
    let outcome = chain.add(tx);
    assert!(!outcome.receipt.success);
    assert_eq!(left(&chain), before - fee(outcome.receipt.gas_used));
}

#[test]
fn a_session_ends() {
    let mut chain = Chain::new();
    let over = InvalidTransaction::Session(SessionError::NotOpen);
    let pay = |chain: &Chain, session: &_| chain.in_session(session, chain.pay(address(1), "0.1"));
    // By itself, after its time
    let session = chain.open("5", true, vec![]);
    let tx = pay(&chain, &session);
    assert_eq!(chain.reject_in(chain.tip.slot + 100, tx.clone()), over);
    chain.add(tx.clone());
    // The same transaction never counts twice
    let used = InvalidTransaction::NonceTooLow { expected: 3 };
    assert_eq!(chain.reject(tx), used);
    // When the account says so
    let close = Action::Session(SessionAction::Close { number: session.1 });
    chain.send(0, close.clone());
    assert_eq!(chain.reject(pay(&chain, &session)), over);
    assert_eq!(chain.reject(chain.sign(0, 4, close)), over);
    // With a new key, whoever had the old one can no longer pay
    let session = chain.open("5", true, vec![]);
    let next = Account::new(&SeedPhrase::from_entropy(&[3; 32]), 0, 1);
    let new_key = next.public_key();
    chain.send(0, Action::RotateKey { new_key });
    assert!(chain.ledger().sessions(address(0)).unwrap().is_empty());
    assert_eq!(chain.reject(pay(&chain, &session)), over);
}

#[test]
fn nobody_else_can_use_a_session() {
    let mut chain = Chain::new();
    let session = chain.open("5", true, vec![]);
    // Account 1 has no session, although it knows the keys
    let mut body = chain.body(1, 2, chain.pay(address(2), "1"));
    body.nonce = 1;
    let stolen = OneTimeKeys::new([1; 32], address(1).as_bytes(), 0);
    let tx = Transaction::sign_in_session(body, &stolen, 0).unwrap();
    let over = InvalidTransaction::Session(SessionError::NotOpen);
    assert_eq!(chain.reject(tx), over);
    // Other keys do not help either
    let other = OneTimeKeys::new([99; 32], address(0).as_bytes(), session.1);
    let tx = chain.in_session(&(other, session.1), chain.pay(address(2), "1"));
    assert!(matches!(
        chain.reject(tx),
        InvalidTransaction::Malformed(TransactionError::Signature(_))
    ));
    // Changing anything breaks the signature
    let mut tx = chain.in_session(&session, chain.pay(address(2), "1"));
    tx.body.action = chain.pay(address(1), "1");
    assert!(matches!(
        chain.reject(tx),
        InvalidTransaction::Malformed(TransactionError::Signature(_))
    ));
    // The key in the ledger must not be there twice
    let mut tx = chain.in_session(&session, chain.pay(address(2), "1"));
    tx.public_key = Some(account(0).public_key());
    let redundant = TransactionError::RedundantPublicKey;
    assert_eq!(chain.reject(tx), InvalidTransaction::Malformed(redundant));
}

/// Lets both validators check in, and starts the next period.
fn with_links() -> Chain {
    let mut chain = Chain::new();
    // A validator needs some stake, which is no part of any balance
    chain.supply -= kisi("2").units();
    let mut targets = VALIDATORS.map(|i| (address(i), kisi("1"))).to_vec();
    targets.sort();
    chain.send(0, Action::Stake(StakeAction::Delegate { targets }));
    let period = chain.ledger().staking().unwrap().unwrap().period;
    let network = chain.spec.hash();
    let check_ins = VALIDATORS.map(|index| {
        let link = Links::new(&key(index), &network, period).commitment();
        let mut body = chain.body(
            index,
            0,
            Action::Stake(StakeAction::CheckInWithLink { period, link }),
        );
        body.max_fee_per_gas = Amount::ZERO;
        account(index).sign(body, true, &[0; 32])
    });
    chain.add_in(chain.tip.slot + 1, check_ins.to_vec());
    // The links do not count before the next period
    assert!(VALIDATORS.iter().all(|i| chain.link_of(*i).is_none()));
    chain.add_in(
        ACTIVE / PERIOD * PERIOD + PERIOD,
        vec![{ chain.sign(0, 2, chain.pay(address(1), "1")) }],
    );
    assert!(VALIDATORS.iter().all(|i| chain.link_of(*i).is_some()));
    chain
}

impl Chain {
    fn link_of(&self, index: u32) -> Option<u16> {
        self.ledger().links(address(index)).unwrap().map(|c| c.left)
    }
}

#[test]
fn every_builder_has_to_show_its_next_link() {
    let mut chain = with_links();
    let slot = chain.tip.slot + 1;
    let tx = chain.sign(1, 1, chain.pay(address(2), "1"));
    let build = |link| {
        let txs = [tx.clone()];
        build_block_with(&chain.spec, &chain.tip, &chain.store, slot, link, txs)
    };
    let right = chain.link(slot).unwrap();
    assert!(matches!(build(None), Err(BlockError::WrongLink)));
    assert!(matches!(build(Some([1; 32])), Err(BlockError::WrongLink)));
    let block = build(Some(right)).unwrap().block;
    assert_eq!(block.header.random.reveal, right);

    // Nobody can put another number into the header
    let verify = |block: &Block| verify_block(&chain.spec, &chain.tip, &chain.store, block);
    assert!(verify(&block).is_ok());
    let mut forged = block.clone();
    forged.header.random.mix = [7; 32];
    assert!(matches!(verify(&forged), Err(BlockError::WrongResult)));
    let mut forged = block.clone();
    forged.header.random.reveal = [0; 32];
    assert!(matches!(verify(&forged), Err(BlockError::WrongLink)));

    // Every block uses up one link of its builder, and only of that one
    let before: u16 = VALIDATORS.iter().map(|i| chain.link_of(*i).unwrap()).sum();
    for nonce in 1..6 {
        let tx = chain.sign(1, nonce, chain.pay(address(2), "1"));
        chain.add_in(chain.tip.slot + 1, vec![tx]);
    }
    let after: u16 = VALIDATORS.iter().map(|i| chain.link_of(*i).unwrap()).sum();
    assert_eq!(after, before - 5);
}

#[test]
fn contracts_get_the_random_number() {
    let mut chain = with_links();
    // Returns PREVRANDAO, or remembers it if it was called with a transaction:
    // SSTORE(NUMBER, PREVRANDAO)
    let remembers = chain.deploy(&unhex("44435500"));
    let action = |to| Action::Call {
        to,
        value: Amount::ZERO,
        input: vec![1],
    };
    let mut numbers = Vec::new();
    for _ in 0..4 {
        assert!(chain.send(0, action(remembers)).receipt.success);
        let (height, mix) = (chain.tip.height, chain.tip.random.mix);
        let stored = chain
            .ledger()
            .storage(remembers, word(height.into()))
            .unwrap();
        assert_eq!(stored, mix);
        numbers.push((height, mix));
    }
    // The built-in function knows those of the last 256 blocks
    for (height, mix) in &numbers {
        assert_eq!(
            chain.read(KISI_RANDOM, word(u128::from(*height)).to_vec()),
            mix
        );
    }
    let unknown = [
        u128::from(chain.tip.height) + 2,
        u128::from(u64::MAX) + 1,
        0,
    ];
    for height in unknown {
        assert_eq!(chain.read(KISI_RANDOM, word(height).to_vec()), [0; 32]);
    }
    assert_eq!(chain.read(KISI_RANDOM, vec![1]), [0; 32]);
    // Trying out a call must not tell what the next block will have
    let returns = chain.deploy(&unhex("445f5260205ff3"));
    let guess = chain.read(returns, vec![]);
    chain.send(0, action(remembers));
    assert_ne!(guess, chain.tip.random.mix);
}

#[test]
fn random_numbers_are_spread_evenly() {
    let links = Links::new(&key(5), &[1; 32], 1);
    let mut random = kisi_core::randomness::Random::default();
    let mut counts = [0_u32; 16];
    for left in (1..=1_024).rev() {
        random = chain_next(&random, links.reveal(left));
        for byte in random.mix {
            counts[usize::from(byte >> 4)] += 1;
        }
    }
    // Chi-squared with 15 degrees of freedom is above 44.3 once in 10,000 times
    let expected = 1_024.0 * 32.0 / 16.0;
    let distance = |count: &u32| (f64::from(*count) - expected).powi(2) / expected;
    let sum: f64 = counts.iter().map(distance).sum();
    assert!(sum < 44.3, "{counts:?}");
}

/// The rule from kips/kip-4.md, written down a second time.
fn chain_next(
    parent: &kisi_core::randomness::Random,
    reveal: Hash,
) -> kisi_core::randomness::Random {
    let tag = sha3_256(&[b"KISI-v1/random-mix"]);
    let mix = sha3_256(&[&tag, &parent.mix, &reveal, &1_u64.to_le_bytes()]);
    kisi_core::randomness::Random { reveal, mix }
}

#[test]
fn old_block_ids_are_known() {
    let mut chain = Chain::new();
    let mut ids = vec![(chain.tip.height, chain.tip.id())];
    for nonce in 1..5 {
        chain.add(chain.sign(1, nonce, chain.pay(address(2), "1")));
        ids.push((chain.tip.height, chain.tip.id()));
    }
    // Returns BLOCKHASH(CALLDATALOAD(0))
    let asks = chain.deploy(&unhex("5f35405f5260205ff3"));
    for (height, id) in ids {
        let input = word(height.into()).to_vec();
        assert_eq!(chain.read(asks, input.clone()), id);
        assert_eq!(chain.read(kisi_core::HISTORY, input), id);
    }
    // Neither this block nor any after it
    let next = u128::from(chain.tip.height) + 1;
    for height in [next, next + 1, u128::MAX] {
        assert_eq!(chain.read(asks, word(height).to_vec()), [0; 32]);
    }
}

/// Counts how often somebody asks for a value.
struct Counting<'a>(&'a MemoryStore, Cell<usize>);

impl StateStore for Counting<'_> {
    fn node(&self, key: &[u8]) -> anyhow::Result<Option<Vec<u8>>> {
        self.0.node(key)
    }

    fn value(&self, key: &Hash, version: u64) -> anyhow::Result<Option<Vec<u8>>> {
        self.1.set(self.1.get() + 1);
        self.0.value(key, version)
    }
}

/// The instruction costs so little that a block has room for more than a million of them.
#[test]
fn old_block_ids_are_read_only_once() {
    let mut chain = Chain::new();
    // BLOCKHASH(NUMBER - 2) until 50,000 gas are left
    let asks = chain.deploy(&unhex(
        "5b600243034050 61c3505a11 5f57 00"
            .replace(' ', "")
            .as_str(),
    ));
    let call = |nonce| {
        let action = Action::Call {
            to: asks,
            value: Amount::ZERO,
            input: vec![],
        };
        chain.sign(1, nonce, action)
    };
    let first = chain.nonce(1);
    let txs = [call(first), call(first + 1)];
    let store = Counting(&chain.store, Cell::new(0));
    let slot = chain.tip.slot + 1;
    let link = chain.link(slot);
    let block = build_block_with(&chain.spec, &chain.tip, &store, slot, link, txs);
    let block = block.unwrap().block;
    assert!(
        block.header.gas_used > 5_000_000,
        "{}",
        block.header.gas_used
    );
    assert!(store.1.get() < 100, "{} reads", store.1.get());
}

/// Of the ids, the contract knows more, but neither the instruction nor the random
/// numbers may confuse a block with one that came much later.
#[test]
fn very_old_blocks_are_forgotten() {
    let mut chain = Chain::new();
    let asks = chain.deploy(&unhex("5f35405f5260205ff3"));
    let pay = chain.pay(address(2), "1");
    let mut old = Vec::new();
    for _ in 0..260 {
        old.push((chain.tip.height, chain.tip.id(), chain.tip.random.mix));
        chain.send(1, pay.clone());
    }
    let next = chain.tip.height + 1;
    for (height, id, mix) in old {
        let input = word(height.into()).to_vec();
        let age = next - height;
        let expected = if age <= 256 { id } else { [0; 32] };
        assert_eq!(chain.read(asks, input.clone()), expected, "{age}");
        assert_eq!(chain.read(kisi_core::HISTORY, input.clone()), id);
        let expected = if age < 256 { mix } else { [0; 32] };
        assert_eq!(chain.read(KISI_RANDOM, input), expected, "{age}");
    }
}

#[test]
fn old_versions_do_not_take_part_in_the_upgrade() {
    let chain = Chain::old();
    let without = ChainSpec::new(
        chain.spec.genesis().clone(),
        chain.spec.upgrades()[..1].to_vec(),
    );
    // The same rules under another name
    let mut upgrades = chain.spec.upgrades().to_vec();
    upgrades[1].extended = false;
    let other = ChainSpec::new(chain.spec.genesis().clone(), upgrades);
    // Batches would make no sense without contracts
    let mut upgrades = chain.spec.upgrades().to_vec();
    upgrades[0].contracts = false;
    assert!(ChainSpec::new(chain.spec.genesis().clone(), upgrades.clone()).is_err());
    upgrades.push(Upgrade {
        slot: ACTIVE + 1,
        contracts: true,
        ..Upgrade::default()
    });
    assert!(ChainSpec::new(chain.spec.genesis().clone(), upgrades).is_err());
    for spec in [without.unwrap(), other.unwrap()] {
        let same = |slot| spec.fingerprint(slot) == chain.spec.fingerprint(slot);
        assert!(same(ACTIVE - 1));
        assert!(!same(ACTIVE));
        assert!(!same(ACTIVE + 1_000));
    }
}

#[test]
fn system_contracts_work() {
    let mut chain = Chain::new();
    // CREATE2 through the usual factory gives the usual address
    let factory = kisi_core::CREATE2_FACTORY;
    let init = deployed(&unhex("60015f5260205ff3"));
    let input = [&[7; 32][..], &init].concat();
    let outcome = chain.send(
        0,
        Action::Call {
            to: factory,
            value: Amount::ZERO,
            input,
        },
    );
    let parts = [&[0xff][..], factory.as_bytes(), &[7; 32], &keccak(&init)].concat();
    let expected = &keccak(&parts)[12..];
    assert_eq!(outcome.output, expected);
    let created = Address::from_bytes(expected.try_into().unwrap());
    assert_eq!(chain.read(created, vec![]), word(1));

    // Multicall3 answers for this network
    let chain_id = chain.read(MULTICALL, call("getChainId()", &[]));
    assert_eq!(chain_id, word(CHAIN_ID.into()));
    let random = chain.read(MULTICALL, call("getCurrentBlockTimestamp()", &[]));
    assert_ne!(random, [0; 32]);

    // Wrapping and unwrapping gives everything back
    let one = kisi("1").units();
    let pay = |to, value, input| Action::Call {
        to,
        value: kisi(value),
        input,
    };
    assert!(
        chain
            .send(0, pay(WRAPPED_KISI, "3", vec![]))
            .receipt
            .success
    );
    assert_eq!(chain.balance(WRAPPED_KISI), kisi("3"));
    let supply = call("totalSupply()", &[]);
    assert_eq!(chain.read(WRAPPED_KISI, supply), word(3 * one));
    let too_much = call("withdraw(uint256)", &[word(3 * one + 1)]);
    assert!(
        !chain
            .send(0, pay(WRAPPED_KISI, "0", too_much))
            .receipt
            .success
    );
    let all = call("withdraw(uint256)", &[word(3 * one)]);
    assert!(chain.send(0, pay(WRAPPED_KISI, "0", all)).receipt.success);
    assert_eq!(chain.balance(WRAPPED_KISI), Amount::ZERO);
}

#[test]
fn contracts_check_signatures_of_accounts() {
    let mut chain = Chain::new();
    let message = [5; 32];
    let signature = |index, domain| {
        let signature = key(index).sign(domain, &message, &[0; 32]);
        borsh::to_vec(&signature).unwrap()[1..].to_vec()
    };
    let ask = |chain: &Chain, who: Address, message: &[u8], signature: &[u8]| {
        let input = [&address_word(who)[..], message, signature].concat();
        chain.read(ACCOUNT_SIGNATURE, input) == word(1)
    };
    let own = signature(0, Domain::Contract);
    assert!(ask(&chain, address(0), &message, &own));
    assert!(!ask(&chain, address(1), &message, &own));
    assert!(!ask(&chain, address(0), &[6; 32], &own));
    assert!(!ask(&chain, address(0), &message, &own[1..]));
    // Every address has only one way to write it
    let mut dirty = [&address_word(address(0))[..], &message, &own].concat();
    dirty[0] = 1;
    assert_eq!(chain.read(ACCOUNT_SIGNATURE, dirty), word(0));
    // Nobody knows the key of an account that has never sent anything
    assert!(!ask(
        &chain,
        address(4),
        &message,
        &signature(4, Domain::Contract)
    ));
    // The signature of a transaction is no permission
    assert!(!ask(
        &chain,
        address(0),
        &message,
        &signature(0, Domain::Transaction)
    ));

    // The key that counts is the one of now
    let next = Account::new(&SeedPhrase::from_entropy(&[3; 32]), 0, 1);
    let new_key = next.public_key();
    chain.send(0, Action::RotateKey { new_key });
    assert!(!ask(&chain, address(0), &message, &own));
    let signed = next.into_key().sign(Domain::Contract, &message, &[0; 32]);
    let signed = borsh::to_vec(&signed).unwrap()[1..].to_vec();
    assert!(ask(&chain, address(0), &message, &signed));
}

#[test]
fn new_data_has_its_own_price() {
    let mut chain = Chain::new();
    // SSTORE(CALLDATALOAD(0), CALLDATALOAD(32))
    let stores = chain.deploy(&unhex("6020355f355500"));
    let used = |chain: &mut Chain, key: u128, value: u128| {
        let input = [word(key), word(value)].concat();
        let action = Action::Call {
            to: stores,
            value: Amount::ZERO,
            input,
        };
        let tx = chain.sign(0, chain.nonce(0), action);
        let base = 21_000 + 300 * tx.encode().len() as u64;
        let outcome = chain.add(tx);
        assert!(outcome.receipt.success);
        outcome.receipt.gas_used - base
    };
    // 11 for the other instructions
    let access = 2_100 + 11;
    assert_eq!(used(&mut chain, 1, 5), access + 7_900 + 220_000);
    assert_eq!(used(&mut chain, 1, 6), access + 7_900);
    assert_eq!(used(&mut chain, 1, 6), access + 100);

    // A slot that is empty again at the end costs next to nothing: writes 1, then 0
    let returns = chain.deploy(&unhex("60015f555f5f5500"));
    let action = Action::Call {
        to: returns,
        value: Amount::ZERO,
        input: vec![1],
    };
    let tx = chain.sign(0, chain.nonce(0), action);
    let base = 21_000 + 300 * tx.encode().len() as u64;
    let gas = chain.add(tx).receipt.gas_used - base;
    assert!(gas < 10_000, "{gas}");

    // LOG1 with 32 bytes
    let logs = chain.deploy(&unhex("5f60205fa100"));
    let action = Action::Call {
        to: logs,
        value: Amount::ZERO,
        input: vec![1],
    };
    let tx = chain.sign(0, chain.nonce(0), action);
    let base = 21_000 + 300 * tx.encode().len() as u64;
    let gas = chain.add(tx).receipt.gas_used - base;
    assert_eq!(gas, 375 + 3_200 + 3_200 + 2 + 3 + 2 + 3);
}

/// It takes the most time for its gas, and blocks have twice as much gas now.
#[test]
fn hashing_costs_twice_as_much() {
    let mut chain = Chain::new();
    let mut used = |to, input: Vec<u8>| {
        let action = Action::Call {
            to,
            value: Amount::ZERO,
            input,
        };
        let tx = chain.sign(0, chain.nonce(0), action);
        let base = 21_000 + 300 * tx.encode().len() as u64;
        let outcome = chain.add(tx);
        assert!(outcome.receipt.success);
        outcome.receipt.gas_used - base
    };
    let built_in = |number: u8| {
        let mut bytes = [0; Address::LEN];
        bytes[19] = number;
        Address::from_bytes(bytes)
    };
    assert_eq!(used(built_in(2), vec![1; 33]), 2 * (60 + 2 * 12));
    assert_eq!(used(built_in(3), vec![1; 33]), 2 * (600 + 2 * 120));
    assert_eq!(used(built_in(4), vec![1; 33]), 15 + 2 * 3);
    let rounds = [&[0, 0, 0, 12][..], &[7; 208], &[1]].concat();
    assert_eq!(used(built_in(9), rounds), 2 * 12);
    let one = [word(1), word(1), word(1)].concat();
    assert_eq!(used(built_in(5), [one, vec![3, 4, 5]].concat()), 2 * 500);
    // Without the last bit of gas, it does not work at all
    let action = Action::Call {
        to: built_in(3),
        value: Amount::ZERO,
        input: vec![1; 33],
    };
    let mut body = chain.body(0, chain.nonce(0), action);
    body.gas_limit = 21_000
        + 300
            * chain
                .sign(0, body.nonce, body.action.clone())
                .encode()
                .len() as u64;
    body.gas_limit += 2 * (600 + 2 * 120) - 1;
    let outcome = chain.add(account(0).sign(body, false, &[0; 32]));
    assert!(!outcome.receipt.success);
    // KECCAK256 of 320 bytes
    let hash = chain.deploy(&unhex("6101405f205000"));
    let action = Action::Call {
        to: hash,
        value: Amount::ZERO,
        input: vec![1],
    };
    let tx = chain.sign(0, chain.nonce(0), action);
    let base = 21_000 + 300 * tx.encode().len() as u64;
    let gas = chain.add(tx).receipt.gas_used - base;
    let memory = 10 * 3;
    assert_eq!(gas, 3 + 2 + 30 + 10 * 12 + memory + 2);
}

#[test]
fn a_new_account_has_its_price_everywhere() {
    let mut chain = Chain::new();
    let new = |n: u8| Address::from_bytes([n; 20]);
    let usual = 782_700;
    let first = chain.send(0, chain.pay(new(1), "1")).receipt.gas_used;
    assert_eq!(first, usual + NEW_ACCOUNT_GAS);
    let again = chain.send(0, chain.pay(new(1), "1")).receipt.gas_used;
    assert_eq!(again, usual);
    // Nothing is created without money
    let nothing = chain.send(0, chain.pay(new(2), "0")).receipt.gas_used;
    assert_eq!(nothing, usual);
    let mut body = chain.body(0, chain.nonce(0), chain.pay(new(3), "1"));
    body.gas_limit = usual + NEW_ACCOUNT_GAS - 1;
    let required = usual + NEW_ACCOUNT_GAS;
    let low = InvalidTransaction::GasLimitTooLow { required };
    assert_eq!(chain.reject(account(0).sign(body, false, &[0; 32])), low);
}

#[test]
fn the_largest_contract_still_fits() {
    let mut chain = Chain::new();
    let code = vec![0; 24_576];
    let mut body = chain.body(
        0,
        1,
        Action::Create {
            value: Amount::ZERO,
            init_code: deployed(&code),
        },
    );
    body.gas_limit = 50_000_000;
    assert!(body.gas_limit > MAX_CALL_GAS);
    let outcome = chain.add(account(0).sign(body, false, &[0; 32]));
    assert!(outcome.receipt.success);
    let gas = outcome.receipt.gas_used;
    assert!((30_000_000..36_000_000).contains(&gas), "{gas}");

    // But nobody gets more time than before: an endless loop stops at the old limit
    let endless = chain.deploy(&unhex("5b5f56"));
    let mut body = chain.body(
        0,
        chain.nonce(0),
        Action::Call {
            to: endless,
            value: Amount::ZERO,
            input: vec![],
        },
    );
    body.gas_limit = 50_000_000;
    let outcome = chain.add(account(0).sign(body, false, &[0; 32]));
    assert!(!outcome.receipt.success);
    assert_eq!(outcome.receipt.gas_used, MAX_CALL_GAS);
}

#[test]
fn a_batch_has_no_more_time_than_one_call() {
    let mut chain = Chain::new();
    // Runs until 100,000 gas are left, then stops: this way, every step succeeds
    let busy = chain.deploy(&unhex("5b620186a05a115f5700"));
    let steps = vec![step(busy, "0", vec![]); 4];
    let mut body = chain.body(0, chain.nonce(0), batch(steps));
    body.gas_limit = 50_000_000;
    let outcome = chain.add(account(0).sign(body, false, &[0; 32]));
    // The later steps still run, but only on what the first one has left
    assert!(outcome.receipt.success);
    assert!(outcome.receipt.gas_used <= MAX_CALL_GAS);
}

/// Whoever looks for a mistake in a contract wants to see all calls inside of it.
#[test]
fn traces_show_what_contracts_did() {
    let mut chain = Chain::new();
    let deposit = || call("deposit()", &[]);
    let before = chain.tip.clone();
    // Pays KISI into WKISI, and asks Multicall3 something that fails inside of it
    let ask = [
        &keccak(b"tryAggregate(bool,(address,bytes)[])")[..4],
        &word(0),
        &word(64),
        &word(1),
        &word(32),
        &address_word(WRAPPED_KISI),
        &word(64),
        &word(4),
        &[0xde, 0xad, 0xbe, 0xef],
        &[0; 28],
    ];
    let steps = vec![
        step(WRAPPED_KISI, "2", deposit()),
        step(MULTICALL, "0", ask.concat()),
        step(address(2), "1", vec![]),
    ];
    let txs = vec![
        chain.sign(0, 1, chain.pay(address(2), "1")),
        chain.sign(1, 1, batch(steps.clone())),
    ];
    let (block, outcomes) = chain.add_in(ACTIVE + 1, txs);
    assert!(outcomes[1].receipt.success);
    let trace = |only| trace_block(&chain.spec, &before, &chain.store, &block, only).unwrap();
    let all = trace(None);
    // A payment runs no code
    assert_eq!(all[0], Some(vec![]));
    assert_eq!(trace(Some(1)), all[1..]);
    let calls = all[1].as_ref().unwrap();
    assert_eq!(calls.len(), 3);
    let shape = |trace: &Trace| (trace.kind, trace.from, trace.to, trace.value, trace.error);
    let me = address(1);
    let plain = CallKind::Call;
    let expected = (plain, me, Some(WRAPPED_KISI), kisi("2"), None);
    assert_eq!(shape(&calls[0]), expected);
    assert_eq!(calls[0].input, deposit());
    let mut logs = outcomes[1].receipt.logs.clone();
    assert_eq!(calls[0].logs, [(0, logs.remove(0))]);
    let zero = Amount::ZERO;
    assert_eq!(shape(&calls[1]), (plain, me, Some(MULTICALL), zero, None));
    let inner = &calls[1].calls[0];
    let failed = Some("execution reverted");
    let expected = (plain, MULTICALL, Some(WRAPPED_KISI), zero, failed);
    assert_eq!(shape(inner), expected);
    assert!(inner.gas_used < inner.gas);

    // Looking at it does not change what happens
    let mut sandbox = Sandbox::new(&chain.spec, &before, &chain.store, ACTIVE + 1).unwrap();
    let simulation = Simulation {
        sender: me,
        to: Some(me),
        value: zero,
        input: vec![],
        steps,
        gas_limit: 5_000_000,
        encoded_len: 0,
    };
    let mut tracer = Tracer::default();
    let watched = sandbox.run(&simulation, Some(&mut tracer)).unwrap();
    let alone = simulation.run(&chain.spec, &before, &chain.store, ACTIVE + 1);
    assert_eq!(watched, alone.unwrap());
    let again = tracer.take().unwrap();
    assert_eq!(
        again.iter().map(shape).collect::<Vec<_>>(),
        calls.iter().map(shape).collect::<Vec<_>>()
    );
    assert_eq!(shape(&again[1].calls[0]), shape(inner));
}

/// What `eth_call` and `eth_simulateV1` do with states that do not exist.
#[test]
fn a_sandbox_starts_with_whatever_it_is_told() {
    let chain = Chain::new();
    let mut sandbox = Sandbox::new(&chain.spec, &chain.tip, &chain.store, ACTIVE + 9).unwrap();
    let nobody = Address::from_bytes([0xab; 20]);
    let try_out = |to, value: &str, input| Simulation {
        sender: nobody,
        to: Some(to),
        value: kisi(value),
        input,
        steps: vec![],
        gas_limit: 5_000_000,
        encoded_len: 0,
    };
    let pay = try_out(WRAPPED_KISI, "2", call("deposit()", &[]));
    assert!(matches!(
        sandbox.run(&pay, None),
        Err(CallError::Rejected(_))
    ));
    let rich = Override {
        balance: Some(kisi("5")),
        ..Override::default()
    };
    sandbox.change(nobody, &rich).unwrap();
    assert!(sandbox.run(&pay, None).unwrap().receipt.success);
    // The next call sees what the one before has done
    let ask = call("balanceOf(address)", &[address_word(nobody)]);
    let read = |sandbox: &mut Sandbox<'_, _>| {
        let call = Simulation {
            sender: nobody,
            to: Some(WRAPPED_KISI),
            value: Amount::ZERO,
            input: ask.clone(),
            steps: vec![],
            gas_limit: 5_000_000,
            encoded_len: 0,
        };
        sandbox.run(&call, None).unwrap().output
    };
    assert_eq!(read(&mut sandbox), word(kisi("2").units()));
    let empty = Override {
        is_empty: true,
        ..Override::default()
    };
    sandbox.change(WRAPPED_KISI, &empty).unwrap();
    assert_eq!(read(&mut sandbox), word(0));

    // Returns NUMBER, TIMESTAMP and SLOAD(5)
    let strange = Address::from_bytes([0xcd; 20]);
    let change = Override {
        code: Some(unhex("435f524260205260055460405260605ff3")),
        storage: [(word(5), word(55))].into(),
        ..Override::default()
    };
    sandbox.change(strange, &change).unwrap();
    sandbox.change_block(&BlockOverride {
        height: Some(1_000),
        time: Some(2_000),
        ..BlockOverride::default()
    });
    let answer = sandbox.run(&try_out(strange, "0", vec![]), None).unwrap();
    assert_eq!(answer.output, [word(1_000), word(2_000), word(55)].concat());
    // The real state is still the same
    assert_eq!(chain.balance(nobody), Amount::ZERO);
}
