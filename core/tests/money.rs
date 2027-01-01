//! A random mix of transfers, contract calls, batches, sponsors, sessions, stakes and the
//! contracts that every network has. All money is counted after every block.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use std::{cell::Cell, collections::BTreeMap};

use kisi_core::{
    Action, Address, Amount, ChainSpec, Genesis, KISI_RANDOM, KISI_SCHEDULER, KISI_VRF, MULTI_SEND,
    Rules, Step, Transaction, TransactionBody, Upgrade, WRAPPED_KISI,
    block::{Block, Header},
    consensus::{Ballot, Vote, VoteKind},
    crypto::{Hash, MlDsa44, OneTimeKeys, SecretKey, SignatureScheme, sha3_256},
    evm::{ACCOUNT_SIGNATURE, keccak},
    ledger::{BlockError, Ledger, build_block_with, genesis_block, validators_after, verify_block},
    randomness::Links,
    session::{SessionAction, Target},
    staking::{DoubleVote, StakeAction, StakingRules},
    state::{MemoryStore, StateStore},
    wallet::{Account, SeedPhrase},
};

/// Raise this for a thorough search after changing a rule about money.
const ROUNDS: u64 = if cfg!(target_arch = "wasm32") { 1 } else { 3 };
const CHAIN_ID: u64 = 5_474;
const USERS: u32 = 12;
const PRICE: u128 = 5_000_000_000;

fn kisi(n: u64) -> Amount {
    Amount::from_units(u128::from(n) * Amount::ONE_KISI.units())
}
fn wallet(i: u32) -> Account {
    Account::new(&SeedPhrase::from_entropy(&[9; 32]), i, 0)
}
fn word(n: u128) -> [u8; 32] {
    let mut w = [0; 32];
    w[16..].copy_from_slice(&n.to_be_bytes());
    w
}
fn aword(a: Address) -> [u8; 32] {
    let mut w = [0; 32];
    w[12..].copy_from_slice(a.as_bytes());
    w
}
fn call(sig: &str, args: &[[u8; 32]]) -> Vec<u8> {
    let mut input = keccak(sig.as_bytes())[..4].to_vec();
    args.iter().for_each(|w| input.extend(w));
    input
}
fn deployed(code: &[u8]) -> Vec<u8> {
    let len = (code.len() as u16).to_be_bytes();
    let mut init = vec![0x61, len[0], len[1], 0x80, 0x60, 10, 0x5f, 0x39, 0x5f, 0xf3];
    init.extend(code);
    init
}

/// A storage of which one single read fails.
struct BadDisk<'a> {
    store: &'a MemoryStore,
    reads: Cell<usize>,
    fails_at: usize,
}

impl BadDisk<'_> {
    fn read(&self) -> anyhow::Result<()> {
        let number = self.reads.replace(self.reads.get() + 1);
        anyhow::ensure!(number != self.fails_at, "the disk is broken");
        Ok(())
    }
}

impl StateStore for BadDisk<'_> {
    fn node(&self, key: &[u8]) -> anyhow::Result<Option<Vec<u8>>> {
        self.read()?;
        self.store.node(key)
    }

    fn value(&self, key: &Hash, version: u64) -> anyhow::Result<Option<Vec<u8>>> {
        self.read()?;
        self.store.value(key, version)
    }
}

struct Rng(u64, u64);
impl Rng {
    fn below(&mut self, limit: u64) -> u64 {
        self.1 += 1;
        let hash = sha3_256(&[&self.0.to_le_bytes(), &self.1.to_le_bytes()]);
        u64::from_le_bytes(*hash.first_chunk().unwrap()) % limit
    }
}

struct Chain {
    spec: ChainSpec,
    store: MemoryStore,
    tip: Header,
    balances: BTreeMap<Address, u128>,
    supply: u128,
    wallets: Vec<Account>,
    keys: Vec<SecretKey>,
    /// Lets every single read fail once, for every block.
    thorough: bool,
}

impl Chain {
    fn new() -> Self {
        let wallets: Vec<_> = (0..USERS).map(wallet).collect();
        let keys: Vec<_> = (0..USERS).map(|i| wallet(i).into_key()).collect();
        let balances: Vec<_> = wallets
            .iter()
            .map(|w| (w.address(), kisi(50_000)))
            .collect();
        let pool = Address::from_bytes([0xcc; 20]);
        let genesis = Genesis {
            chain_id: CHAIN_ID,
            start_time: 1_800_000_000,
            rules: Rules::default(),
            community_pool: pool,
            validators: (0..4).map(|i: usize| wallets[i].public_key()).collect(),
            balances: balances.clone(),
            nonces: vec![],
        };
        let staking = StakingRules {
            period_slots: 20,
            max_validators: 6,
            min_stake: kisi(10),
            unbonding_periods: 2,
            min_total_stake: kisi(100),
            min_validators: 2,
            faucet: Some((Address::from_bytes([0xfa; 20]), kisi(500))),
        };
        let upgrades = vec![
            Upgrade {
                slot: 1,
                contracts: true,
                staking: Some(staking),
                ..Upgrade::default()
            },
            Upgrade {
                slot: 2,
                extended: true,
                ..Upgrade::default()
            },
            Upgrade {
                slot: 3,
                services: true,
                ..Upgrade::default()
            },
        ];
        let spec = ChainSpec::new(genesis, upgrades).unwrap();
        let mut store = MemoryStore::default();
        let (tip, update) = genesis_block(&spec, &store).unwrap();
        store.write(update);
        Self {
            supply: balances.iter().map(|(_, a)| a.units()).sum(),
            balances: balances.iter().map(|(a, v)| (*a, v.units())).collect(),
            spec,
            store,
            tip,
            wallets,
            keys,
            thorough: false,
        }
    }

    fn ledger(&self) -> Ledger<'_, MemoryStore> {
        Ledger::at(&self.tip, &self.store)
    }

    fn add(&mut self, slot: u64, txs: Vec<Transaction>) -> Vec<(Transaction, bool)> {
        let validators = validators_after(&self.spec, &self.tip, &self.store).unwrap();
        let proposer = validators.proposer_address(slot);
        let link = self.ledger().links(proposer).unwrap().map(|links| {
            let i = self
                .wallets
                .iter()
                .position(|w| w.address() == proposer)
                .unwrap();
            Links::new(&self.keys[i], &self.spec.hash(), links.period).reveal(links.left)
        });
        let new = build_block_with(&self.spec, &self.tip, &self.store, slot, link, txs.clone());
        let new = new.unwrap();
        let result = verify_block(&self.spec, &self.tip, &self.store, &new.block).unwrap();
        assert_eq!(result.outcomes, new.result.outcomes);
        if self.thorough || self.tip.height % 9 == 4 {
            self.notice_bad_disks(&new.block, link, &txs);
        }
        let done: Vec<_> = new
            .block
            .transactions
            .iter()
            .cloned()
            .zip(result.outcomes.iter().map(|o| o.receipt.success))
            .collect();
        self.store.write(result.update);
        self.tip = new.block.header.clone();
        for (address, account) in result.accounts {
            self.balances.insert(address, account.balance.units());
        }
        self.count();
        done
    }

    /// One read that fails must never turn into another result, or into the claim that a
    /// block of somebody else is wrong.
    fn notice_bad_disks(&self, block: &Block, link: Option<Hash>, txs: &[Transaction]) {
        let check = |disk: &BadDisk<'_>| {
            let (spec, tip) = (&self.spec, &self.tip);
            let checked = verify_block(spec, tip, disk, block).map(|_| ());
            (checked, disk.reads.get())
        };
        let build = |disk: &BadDisk<'_>| {
            let (spec, tip, slot) = (&self.spec, &self.tip, block.header.slot);
            let built = build_block_with(spec, tip, disk, slot, link, txs.to_vec());
            (built.map(|_| ()), disk.reads.get())
        };
        let disk = |fails_at| BadDisk {
            store: &self.store,
            reads: Cell::new(0),
            fails_at,
        };
        let most = if self.thorough { usize::MAX } else { 60 };
        let (checked, reads) = check(&disk(usize::MAX));
        checked.unwrap();
        for fails_at in (0..reads).step_by(reads / most + 1) {
            let (checked, _) = check(&disk(fails_at));
            assert!(
                matches!(checked, Err(BlockError::Storage(_))),
                "read {fails_at} of {reads}: {checked:?}"
            );
        }
        let (built, reads) = build(&disk(usize::MAX));
        built.unwrap();
        for fails_at in (0..reads).step_by(reads / most + 1) {
            let (built, _) = build(&disk(fails_at));
            assert!(built.is_err(), "read {fails_at} of {reads}");
        }
    }

    fn count(&self) {
        let ledger = self.ledger();
        let mut sum: u128 = self.balances.values().sum();
        let emitted = ledger.staking().unwrap().map_or(0, |o| o.emitted.units());
        let mut dust = 0;
        let mut pots = BTreeMap::new();
        for w in &self.wallets {
            if let Some(v) = ledger.validator(w.address()).unwrap() {
                sum += v.stake.money.units();
            }
            for entry in ledger.staker(w.address()).unwrap().unbonding {
                let pot: &mut Vec<_> = pots.entry((entry.validator, entry.period)).or_default();
                pot.push(entry);
            }
        }
        for entries in pots.values() {
            let mut all = entries[0];
            all.shares = entries.iter().map(|e| e.shares).sum();
            sum += ledger.unbonding(&all).unwrap().units();
            dust += 0;
        }
        assert_eq!(
            sum + dust,
            self.supply + emitted,
            "height {}",
            self.tip.height
        );
    }
}

#[test]
fn a_random_mix_conserves_all_money() {
    let mut accepted: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for seed in 0..ROUNDS {
        let mut rng = Rng(seed, 0);
        let mut chain = Chain::new();
        // Echoes half of the value back, gives everything to the caller by
        // SELFDESTRUCT, reverts, burns all gas, writes a slot and accepts
        let codes: [&[u8]; 5] = [
            &[
                0x5f, 0x5f, 0x5f, 0x5f, 0x60, 2, 0x34, 0x04, 0x33, 0x5a, 0xf1, 0x00,
            ],
            &[0x33, 0xff],
            &[0x5f, 0x5f, 0xfd],
            &[0xfe],
            &[0x34, 0x5f, 0x55, 0x00],
        ];
        let mut contracts = Vec::new();
        let mut deploys = Vec::new();
        for (i, code) in codes.iter().enumerate() {
            let action = Action::Create {
                value: Amount::ZERO,
                init_code: deployed(code),
            };
            deploys.push(sign(&chain, 4, i as u64, action, 3_000_000));
        }
        chain.add(3, Vec::new());
        let block_txs = deploys;
        let slot = chain.tip.slot + 1;
        chain.add(slot, block_txs);
        // Addresses of CREATE: keccak(rlp([sender, nonce]))
        for nonce in 0..5u8 {
            let mut rlp = vec![0xd6, 0x94];
            rlp.extend(chain.wallets[4].address().as_bytes());
            rlp.push(if nonce == 0 { 0x80 } else { nonce });
            let hash = keccak(&rlp);
            let address = Address::from_bytes(hash[12..].try_into().unwrap());
            assert!(chain.ledger().code(address).unwrap().is_some());
            contracts.push(address);
        }
        // Enough stake for an election
        let mut targets: Vec<_> = (0..4usize)
            .map(|i| (chain.wallets[i].address(), kisi(1_000)))
            .collect();
        targets.sort();
        let first = vec![sign(
            &chain,
            5,
            0,
            Action::Stake(StakeAction::Delegate { targets }),
            1_000_000,
        )];
        chain.add(slot + 1, first);

        let mut sessions: BTreeMap<u32, (OneTimeKeys, u64)> = BTreeMap::new();
        for _ in 0..60 {
            let slot = chain.tip.slot + 1 + rng.below(6) + rng.below(12) / 11 * 30;
            let mut nonces: BTreeMap<u32, u64> = BTreeMap::new();
            let mut txs = Vec::new();
            for i in 0..4u32 {
                let ledger = chain.ledger();
                let a = chain.wallets[i as usize].address();
                let Some(o) = ledger.staking().unwrap() else {
                    continue;
                };
                let Some(v) = ledger.validator(a).unwrap() else {
                    continue;
                };
                if v.banned
                    || v.checked_in == o.period
                    || !o.candidates.contains(&a)
                    || v.stake.money < kisi(10)
                    || rng.below(6) == 0
                {
                    continue;
                }
                let link =
                    Links::new(&chain.keys[i as usize], &chain.spec.hash(), o.period).commitment();
                let action = Action::Stake(StakeAction::CheckInWithLink {
                    period: o.period,
                    link,
                });
                let nonce = ledger.account(a).unwrap().nonce;
                txs.push(sign(&chain, i, nonce, action, 1_000_000));
                nonces.insert(i, nonce + 1);
            }
            for _ in 0..1 + rng.below(6) {
                let sender = if rng.below(3) == 0 {
                    5
                } else {
                    rng.below(u64::from(USERS)) as u32
                };
                let ledger = chain.ledger();
                let nonce = *nonces.entry(sender).or_insert_with(|| {
                    ledger
                        .account(chain.wallets[sender as usize].address())
                        .unwrap()
                        .nonce
                });
                let pick = |rng: &mut Rng| match rng.below(8) {
                    0 => Address::from_bytes([rng.below(20) as u8 + 100; 20]),
                    1 => chain.wallets[sender as usize].address(),
                    2 => WRAPPED_KISI,
                    3 => Address::from_bytes({
                        let mut a = [0; 20];
                        a[19] = 4;
                        a
                    }),
                    4 => contracts[rng.below(5) as usize],
                    _ => chain.wallets[rng.below(u64::from(USERS)) as usize].address(),
                };
                let amount = |rng: &mut Rng| match rng.below(8) {
                    0 => Amount::ZERO,
                    1 => Amount::from_units(1),
                    2 => Amount::from_units(u128::MAX),
                    3 => kisi(40_000),
                    _ => Amount::from_units(u128::from(rng.below(u64::MAX))),
                };
                let step = |rng: &mut Rng| {
                    let value = amount(rng);
                    match rng.below(9) {
                        0 => Step {
                            to: WRAPPED_KISI,
                            value,
                            input: call("deposit()", &[]),
                        },
                        1 => Step {
                            to: WRAPPED_KISI,
                            value: Amount::ZERO,
                            input: call(
                                "withdraw(uint256)",
                                &[word(u128::from(rng.below(1_000_000)))],
                            ),
                        },
                        2 => {
                            let to = chain.wallets[rng.below(u64::from(USERS)) as usize].address();
                            let v = u128::from(rng.below(u64::MAX));
                            let input = call(
                                "disperseEther(address[],uint256[])",
                                &[word(64), word(128), word(1), aword(to), word(1), word(v)],
                            );
                            Step {
                                to: MULTI_SEND,
                                value: Amount::from_units(v + u128::from(rng.below(1000))),
                                input,
                            }
                        }
                        3 => {
                            let now = chain.spec.genesis().slot_time(slot);
                            let input = call(
                                "schedule(address,bytes,uint96,uint32,uint64,uint32,uint32)",
                                &[
                                    aword(contracts[rng.below(5) as usize]),
                                    word(224),
                                    word(u128::from(rng.below(1000))),
                                    word(100_000),
                                    word(u128::from(now + 1 + rng.below(60))),
                                    word(60),
                                    word(3),
                                    word(0),
                                ],
                            );
                            Step {
                                to: KISI_SCHEDULER,
                                value: kisi(1 + rng.below(3)),
                                input,
                            }
                        }
                        4 => {
                            let input = call(
                                "requestRandomWords(uint32,uint32,uint8)",
                                &[word(1), word(100_000), word(1 + u128::from(rng.below(2)))],
                            );
                            Step {
                                to: KISI_VRF,
                                value: kisi(1),
                                input,
                            }
                        }
                        5 => Step {
                            to: if rng.below(2) == 0 {
                                KISI_VRF
                            } else {
                                KISI_SCHEDULER
                            },
                            value: Amount::ZERO,
                            input: call("claim(address)", &[aword(pick(rng))]),
                        },
                        6 => Step {
                            to: KISI_SCHEDULER,
                            value: Amount::ZERO,
                            input: call("cancel(uint256)", &[word(1 + u128::from(rng.below(6)))]),
                        },
                        _ => Step {
                            to: pick(rng),
                            value,
                            input: if rng.below(4) == 0 { vec![1] } else { vec![] },
                        },
                    }
                };
                let validator = chain.wallets[rng.below(8) as usize].address();
                let gas = [40_000, 300_000, 1_500_000, 6_000_000][rng.below(4) as usize];
                let action = match rng.below(22) {
                    0..3 => {
                        let s = step(&mut rng);
                        Action::Call {
                            to: s.to,
                            value: s.value,
                            input: s.input,
                        }
                    }
                    3 => Action::Create {
                        value: amount(&mut rng),
                        init_code: if rng.below(2) == 0 {
                            vec![0x33, 0xff]
                        } else {
                            deployed(codes[rng.below(5) as usize])
                        },
                    },
                    4..6 => Action::Batch {
                        steps: (0..1 + rng.below(4)).map(|_| step(&mut rng)).collect(),
                    },
                    6..8 => {
                        let sponsor = chain.wallets[rng.below(u64::from(USERS)) as usize].address();
                        Action::Sponsored {
                            sponsor,
                            steps: (0..1 + rng.below(3)).map(|_| step(&mut rng)).collect(),
                        }
                    }
                    8 => {
                        let time = chain.spec.genesis().slot_time(slot);
                        let keys = OneTimeKeys::new(
                            [nonce as u8; 32],
                            chain.wallets[sender as usize].address().as_bytes(),
                            nonce,
                        );
                        let targets = vec![Target {
                            contract: WRAPPED_KISI,
                            functions: vec![[0xd0, 0xe3, 0x0d, 0xb0]],
                            tokens: None,
                        }];
                        let root = keys.root();
                        sessions.insert(sender, (keys, nonce));
                        Action::Session(SessionAction::Open {
                            root,
                            expires: time + 3_000,
                            limit: kisi(rng.below(100)),
                            payments: rng.below(2) == 0,
                            targets,
                        })
                    }
                    9 | 19 => Action::Stake(StakeAction::Delegate {
                        targets: vec![(validator, kisi(rng.below(3_000)))],
                    }),
                    10 | 20 => Action::Stake(StakeAction::Undelegate {
                        validator: if sender == 5 {
                            chain.wallets[rng.below(4) as usize].address()
                        } else {
                            validator
                        },
                        amount: (rng.below(2) == 0).then(|| kisi(rng.below(500))),
                    }),
                    11 | 21 => Action::Stake(StakeAction::Withdraw),
                    12 => Action::Stake(StakeAction::Register {
                        commission: rng.below(52) as u8,
                        amount: kisi(rng.below(100)),
                    }),
                    13..18 => {
                        let period = chain.ledger().staking().unwrap().map_or(1, |o| o.period);
                        if rng.below(2) == 0 {
                            Action::Stake(StakeAction::CheckIn)
                        } else {
                            let link = Links::new(
                                &chain.keys[sender as usize],
                                &chain.spec.hash(),
                                period,
                            )
                            .commitment();
                            Action::Stake(StakeAction::CheckInWithLink { period, link })
                        }
                    }
                    18 if rng.below(3) == 0 => {
                        let i = rng.below(8) as usize;
                        let network = chain.spec.hash();
                        let vote = |block: u8| {
                            let ballot = Ballot {
                                height: chain.tip.height,
                                slot: chain.tip.slot,
                                block: [block; 32],
                            };
                            Vote::sign(
                                VoteKind::Prevote,
                                ballot,
                                &network,
                                (0, &chain.keys[i]),
                                &[0; 32],
                            )
                        };
                        match DoubleVote::new(chain.wallets[i].address(), &vote(1), &vote(2)) {
                            Some(p) => Action::Stake(StakeAction::Report(Box::new(p))),
                            None => Action::Stake(StakeAction::Withdraw),
                        }
                    }
                    _ => {
                        let s = step(&mut rng);
                        Action::Call {
                            to: s.to,
                            value: s.value,
                            input: s.input,
                        }
                    }
                };
                let in_session = sessions
                    .get(&sender)
                    .filter(|_| rng.below(2) == 0 && action.to_steps().is_some());
                let tx = match in_session {
                    Some((keys, number)) => {
                        let body = body(&chain, sender, nonce, action.clone(), 1_000_000);
                        Transaction::sign_in_session(body, keys, *number)
                    }
                    None => Some(sign(&chain, sender, nonce, action.clone(), gas)),
                };
                let Some(mut tx) = tx else { continue };
                if let Some(sponsor) = action.sponsor() {
                    let i = chain
                        .wallets
                        .iter()
                        .position(|w| w.address() == sponsor)
                        .unwrap();
                    match tx.sign_as_sponsor(&chain.keys[i], &[0; 32]) {
                        Some(signed) => tx = signed,
                        None => continue,
                    }
                }
                *nonces.get_mut(&sender).unwrap() += 1;
                txs.push(tx);
            }
            // Keeps the chain of secrets in order: whoever has its turn needs the link
            for (tx, success) in chain.add(slot, txs) {
                let mut name = format!("{:?}", tx.body.action)
                    .split([' ', '('])
                    .next()
                    .unwrap()
                    .to_owned();
                if name == "Stake" {
                    name = format!("{:?}", tx.body.action)
                        .split([' ', ',', '{'])
                        .next()
                        .unwrap()
                        .to_owned();
                }
                if tx.signature.in_session().is_some() {
                    name.push_str("+session");
                }
                let counts = accepted.entry(name).or_default();
                if success {
                    counts.0 += 1
                } else {
                    counts.1 += 1
                }
            }
        }
        println!(
            "seed {seed}: height {}, emitted {:?}",
            chain.tip.height,
            chain
                .ledger()
                .staking()
                .unwrap()
                .map(|o| (o.period, o.emitted))
        );
    }
    println!("(succeeded, failed) {accepted:#?}");
}

/// Two functions read the ledger while a contract runs.
#[test]
fn built_in_functions_notice_a_bad_disk() {
    let mut chain = Chain::new();
    (3..6).for_each(|slot| drop(chain.add(slot, Vec::new())));
    chain.thorough = true;
    let signature = [
        &aword(chain.wallets[8].address())[..],
        &[7; 32],
        &[7; MlDsa44::SIGNATURE_LEN],
    ];
    let calls = [
        (KISI_RANDOM, word(1).to_vec()),
        (ACCOUNT_SIGNATURE, signature.concat()),
    ];
    for (sender, (to, input)) in (6..).zip(calls) {
        let value = Amount::ZERO;
        let tx = sign(
            &chain,
            sender,
            0,
            Action::Call { to, value, input },
            3_000_000,
        );
        let done = chain.add(chain.tip.slot + 1, vec![tx]);
        assert!(done[0].1);
    }
}

fn body(chain: &Chain, sender: u32, nonce: u64, action: Action, gas: u64) -> TransactionBody {
    let price = if action.is_free() { 0 } else { PRICE };
    TransactionBody {
        chain_id: CHAIN_ID,
        nonce,
        sender: chain.wallets[sender as usize].address(),
        gas_limit: gas,
        max_fee_per_gas: Amount::from_units(price),
        max_tip_per_gas: Amount::from_units(price / 10),
        action,
    }
}

fn sign(chain: &Chain, sender: u32, nonce: u64, action: Action, gas: u64) -> Transaction {
    let body = body(chain, sender, nonce, action, gas);
    let first = chain.ledger().public_key(body.sender).unwrap().is_none() && nonce == 0;
    chain.wallets[sender as usize].sign(body, first, &[0; 32])
}
