//! Runs natively and on wasm32.

use std::collections::BTreeMap;

use kisi_core::{
    Action, Address, Amount, ChainSpec, Genesis, GenesisError, Rules, Transaction, TransactionBody,
    TransactionError, Upgrade,
    block::{BLOCK_OVERHEAD, Block, Header},
    crypto::{PublicKey, SecretKey, sha3_256},
    ledger::{
        BlockError, InvalidTransaction, Ledger, NewBlock, build_block, genesis_block,
        intrinsic_gas, next_base_fee, verify_block,
    },
    staking::StakingRules,
    state::MemoryStore,
    wallet::{Account, SeedPhrase},
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const CHAIN_ID: u64 = 5_494;
const POOL: Address = Address::from_bytes([0xcc; 20]);

fn kisi(text: &str) -> Amount {
    text.parse().unwrap()
}

fn account(index: u32) -> Account {
    Account::new(&SeedPhrase::from_entropy(&[0; 32]), index, 0)
}

fn validator_key() -> SecretKey {
    SecretKey::ml_dsa_44(&[0xaa; 32])
}

fn validator() -> Address {
    Address::from_first_key(&validator_key().public_key())
}

/// A chain with one validator that keeps its state in memory.
struct Chain {
    spec: ChainSpec,
    store: MemoryStore,
    tip: Header,
}

impl Chain {
    fn new(balances: Vec<(Address, Amount)>) -> Self {
        Self::with_rules(balances, Rules::default())
    }

    fn with_rules(balances: Vec<(Address, Amount)>, rules: Rules) -> Self {
        let genesis = Genesis {
            chain_id: CHAIN_ID,
            start_time: 1_800_000_000,
            rules,
            community_pool: POOL,
            validators: vec![validator_key().public_key()],
            balances,
            nonces: vec![],
        };
        Self::with_spec(ChainSpec::new(genesis, vec![]).unwrap())
    }

    fn with_spec(spec: ChainSpec) -> Self {
        let mut store = MemoryStore::default();
        let (tip, update) = genesis_block(&spec, &store).unwrap();
        store.write(update);
        Self { spec, store, tip }
    }

    fn build(&self, slot: u64, txs: Vec<Transaction>) -> NewBlock {
        build_block(&self.spec, &self.tip, &self.store, slot, txs).unwrap()
    }

    fn verify(&self, block: &Block) -> Result<(), BlockError> {
        verify_block(&self.spec, &self.tip, &self.store, block).map(|_| ())
    }

    /// Adds a block with exactly these transactions, checked like a block that
    /// came from another node.
    fn add(&mut self, txs: Vec<Transaction>) -> Block {
        self.add_in(self.tip.slot + 1, txs)
    }

    fn add_in(&mut self, slot: u64, txs: Vec<Transaction>) -> Block {
        let new = self.build(slot, txs.clone());
        assert_eq!(new.rejected, []);
        assert_eq!(new.block.transactions, txs);
        let block = new.block;
        let update = verify_block(&self.spec, &self.tip, &self.store, &block)
            .unwrap()
            .update;
        self.store.write(update);
        self.tip = block.header.clone();
        block
    }

    fn balance(&self, address: Address) -> Amount {
        self.ledger().account(address).unwrap().balance
    }

    fn ledger(&self) -> Ledger<'_, MemoryStore> {
        Ledger::at(&self.tip, &self.store)
    }

    /// Reason why `tx` cannot go into the next block.
    fn reject(&self, tx: Transaction) -> InvalidTransaction {
        let new = self.build(self.tip.slot + 1, vec![tx]);
        assert!(new.block.transactions.is_empty());
        new.rejected[0].1
    }
}

fn body(sender: &Account, nonce: u64, to: Address, value: Amount) -> TransactionBody {
    TransactionBody {
        chain_id: CHAIN_ID,
        nonce,
        sender: sender.address(),
        gas_limit: 2_000_000,
        max_fee_per_gas: Amount::from_units(1_000_000_000_000),
        max_tip_per_gas: Amount::ZERO,
        action: Action::Call {
            to,
            value,
            input: Vec::new(),
        },
    }
}

fn transfer(sender: &Account, nonce: u64, to: Address, value: &str) -> Transaction {
    sender.sign(body(sender, nonce, to, kisi(value)), nonce == 0, &[0; 32])
}

#[test]
fn a_transfer_moves_money_and_splits_the_fee() {
    let (alice, bob) = (account(0), account(1));
    let mut chain = Chain::new(vec![(alice.address(), kisi("100"))]);
    let tx = transfer(&alice, 0, bob.address(), "1.5");
    let gas = intrinsic_gas(&Rules::default(), tx.encode().len());
    let block = chain.add(vec![tx]);

    assert_eq!(block.header.gas_used, gas);
    let fee = block.header.base_fee.checked_mul(gas).unwrap();
    let community = Amount::from_units(fee.units() * 30 / 100);
    assert_eq!(chain.balance(bob.address()), kisi("1.5"));
    assert_eq!(chain.balance(POOL), community);
    assert_eq!(
        chain.balance(validator()),
        fee.checked_sub(community).unwrap()
    );
    let left = kisi("98.5").checked_sub(fee).unwrap();
    assert_eq!(chain.balance(alice.address()), left);

    // The key is stored once, and later transactions leave it out
    let known = chain.ledger().public_key(alice.address()).unwrap();
    assert_eq!(known, Some(alice.public_key()));
    assert_eq!(chain.ledger().public_key(bob.address()).unwrap(), None);
    chain.add(vec![transfer(&alice, 1, bob.address(), "1")]);
    assert_eq!(chain.balance(bob.address()), kisi("2.5"));
}

/// A different root or id on any target would split the network.
#[test]
fn history_is_identical_on_every_target() {
    let (alice, bob) = (account(0), account(1));
    let mut chain = Chain::new(vec![(alice.address(), kisi("100"))]);
    let rotated = Account::new(&SeedPhrase::from_entropy(&[0; 32]), 0, 1);
    let mut rotate = body(&alice, 1, POOL, Amount::ZERO);
    rotate.action = Action::RotateKey {
        new_key: rotated.public_key(),
    };
    chain.add(vec![transfer(&alice, 0, bob.address(), "10")]);
    chain.add(vec![
        alice.sign(rotate, false, &[1; 32]),
        transfer(&bob, 0, alice.address(), "0.25"),
    ]);
    chain.add(vec![]);
    chain.add(vec![rotated.sign(
        body(&rotated, 2, bob.address(), kisi("3")),
        false,
        &[2; 32],
    )]);
    let hex = |hash: [u8; 32]| hash.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        [
            hex(chain.spec.hash()),
            hex(chain.tip.state_root),
            hex(chain.tip.id())
        ],
        [
            "17312a67b8d567df425efadf412120cffc2c6b024451999b61188a3846df5bc2",
            "7b7cebb4da51c6fdb7b46da3df7ddb3951287c8303ffd2b1494a47e1e7522a43",
            "9d4118d0b45f9982093bedc19e81b1a34129d56df34a75ce73cdaba29ea1a32d"
        ]
    );
}

#[test]
fn invalid_transactions_are_explained() {
    let (alice, bob) = (account(0), account(1));
    let mut chain = Chain::new(vec![(alice.address(), kisi("100"))]);
    chain.add(vec![transfer(&alice, 0, bob.address(), "1")]);

    let reject = |change: &dyn Fn(&mut TransactionBody)| {
        let mut body = body(&alice, 1, bob.address(), kisi("1"));
        change(&mut body);
        chain.reject(alice.sign(body, false, &[0; 32]))
    };
    use InvalidTransaction as Invalid;
    let expected = 1;
    assert_eq!(reject(&|b| b.nonce = 0), Invalid::NonceTooLow { expected });
    assert_eq!(reject(&|b| b.nonce = 2), Invalid::NonceTooHigh { expected });
    let required = 21_000 + 300 * 2_539;
    assert_eq!(
        reject(&|b| b.gas_limit = required - 1),
        Invalid::GasLimitTooLow { required }
    );
    assert_eq!(
        reject(&|b| b.max_fee_per_gas = Amount::from_units(999_999_999)),
        Invalid::FeeTooLow
    );
    // 99 KISI are not enough for 98.999 KISI plus the highest possible fee
    let nearly_all = |b: &mut TransactionBody| {
        b.action = Action::Call {
            to: bob.address(),
            value: kisi("98.999"),
            input: Vec::new(),
        };
    };
    assert_eq!(reject(&nearly_all), Invalid::InsufficientBalance);
    assert_eq!(
        reject(&|b| b.action = Action::Create {
            value: Amount::ZERO,
            init_code: vec![0]
        }),
        Invalid::ContractsNotSupported
    );
    assert_eq!(
        reject(&|b| b.chain_id = 1),
        Invalid::Malformed(TransactionError::WrongChain)
    );
    // Someone without an account
    let stranger = transfer(&account(7), 0, bob.address(), "0");
    assert_eq!(chain.reject(stranger), Invalid::InsufficientBalance);
}

#[test]
fn rejected_transactions_leave_no_trace() {
    let (alice, bob, carol) = (account(0), account(1), account(2));
    let chain = Chain::new(vec![
        (alice.address(), kisi("100")),
        (bob.address(), kisi("0.0001")),
    ]);
    let good = [
        transfer(&alice, 0, carol.address(), "1"),
        transfer(&alice, 1, carol.address(), "1"),
    ];
    let mut forged = transfer(&alice, 1, bob.address(), "50");
    forged.signature = good[0].signature.clone();
    let bad = [
        transfer(&alice, 5, carol.address(), "1"),
        transfer(&bob, 0, carol.address(), "1"),
        forged,
        good[0].clone(),
    ];
    let [first, second] = good.clone();
    let [b0, b1, b2, b3] = bad;
    let mixed = chain.build(1, vec![b0, first, b1, b2, b3, second]);
    let clean = chain.build(1, good.to_vec());
    assert_eq!(mixed.rejected.len(), 4);
    assert_eq!(mixed.block.header, clean.block.header);
}

#[test]
fn a_block_is_rejected_after_any_change() {
    let (alice, bob) = (account(0), account(1));
    let chain = Chain::new(vec![(alice.address(), kisi("100"))]);
    let txs = vec![
        transfer(&alice, 0, bob.address(), "1"),
        transfer(&alice, 1, bob.address(), "2"),
    ];
    let block = chain.build(3, txs).block;
    assert!(chain.verify(&block).is_ok());

    let lie = |change: &dyn Fn(&mut Block)| {
        let mut changed = block.clone();
        change(&mut changed);
        chain.verify(&changed).unwrap_err()
    };
    let other = Amount::from_units(2_000_000_000);
    assert!(matches!(
        lie(&|b| b.header.height = 2),
        BlockError::WrongParent
    ));
    assert!(matches!(
        lie(&|b| b.header.parent = [0; 32]),
        BlockError::WrongParent
    ));
    assert!(matches!(lie(&|b| b.header.slot = 0), BlockError::WrongSlot));
    assert!(matches!(
        lie(&|b| b.header.version = 2),
        BlockError::WrongVersion {
            expected: 1,
            found: 2
        }
    ));
    assert!(matches!(
        lie(&|b| b.header.validators_root[0] ^= 1),
        BlockError::WrongValidators
    ));
    assert!(matches!(
        lie(&|b| b.header.results_root[0] ^= 1),
        BlockError::WrongResult
    ));
    assert!(matches!(
        lie(&|b| b.header.proposer = POOL),
        BlockError::WrongProposer
    ));
    assert!(matches!(
        lie(&|b| b.header.base_fee = other),
        BlockError::WrongBaseFee
    ));
    assert!(matches!(
        lie(&|b| b.header.gas_used += 1),
        BlockError::WrongResult
    ));
    assert!(matches!(
        lie(&|b| b.header.state_root[0] ^= 1),
        BlockError::WrongResult
    ));
    assert!(matches!(
        lie(&|b| b.header.witness_root[0] ^= 1),
        BlockError::WrongRoot
    ));
    assert!(matches!(
        lie(&|b| b.header.transactions_root[0] ^= 1),
        BlockError::WrongRoot
    ));
    assert!(matches!(
        lie(&|b| b.transactions.truncate(1)),
        BlockError::WrongRoot
    ));
    assert!(matches!(
        lie(&|b| b.transactions.swap(0, 1)),
        BlockError::WrongRoot
    ));
}

#[test]
fn a_proposer_cannot_include_an_invalid_transaction() {
    let (alice, bob) = (account(0), account(1));
    let chain = Chain::new(vec![(alice.address(), kisi("100"))]);
    let txs = vec![transfer(&alice, 0, bob.address(), "1")];
    let mut block = chain.build(1, txs).block;
    // Rebuild the roots honestly around a transaction with a forged signature
    let forged = transfer(&account(3), 0, bob.address(), "1").signature;
    block.transactions[0].signature = forged;
    let witness = borsh::to_vec(&(
        &block.transactions[0].public_key,
        &block.transactions[0].signature,
    ))
    .unwrap();
    let leaf = kisi_core::crypto::tagged_hash("KISI-v1/witness", &[&witness]);
    block.header.witness_root = kisi_core::merkle_root(&[leaf]);
    assert!(matches!(
        chain.verify(&block),
        Err(BlockError::Transaction { index: 0, .. })
    ));
}

#[test]
fn blocks_fill_up_by_size_and_by_gas_together() {
    let alice = account(0);
    let mut chain = Chain::new(vec![(alice.address(), kisi("1000"))]);
    chain.add(vec![transfer(&alice, 0, POOL, "0")]);
    let fee_before = chain.tip.base_fee;

    let txs: Vec<_> = (1..=45).map(|n| transfer(&alice, n, POOL, "0.1")).collect();
    let new = chain.build(chain.tip.slot + 1, txs.clone());
    assert_eq!(new.block.transactions, txs[..38]);
    // The rest did not fit, but is still valid
    assert_eq!(new.rejected, []);
    let (block, update) = (new.block, new.result.update);
    let len = borsh::to_vec(&block).unwrap().len();
    assert_eq!(len, BLOCK_OVERHEAD + 38 * 2_539);
    assert!(len <= 100_000);
    assert!(block.header.gas_used > 29_000_000);

    chain.store.write(update);
    chain.tip = block.header;
    // Full blocks make the next one more expensive
    let next = next_base_fee(&chain.spec, &chain.tip, chain.tip.slot + 1);
    assert!(next > fee_before, "{next:?}");
}

#[test]
fn the_base_fee_follows_demand() {
    let chain = Chain::new(vec![]);
    let floor = Rules::default().min_base_fee;
    let header = |fee: u128, gas_used: u64| Header {
        base_fee: Amount::from_units(fee),
        gas_used,
        slot: 10,
        ..chain.tip.clone()
    };
    let next = |header: &Header, slot: u64| next_base_fee(&chain.spec, header, slot).units();

    let high = 800_000_000_000;
    assert_eq!(next(&header(high, 30_000_000), 11), high + high / 8);
    assert_eq!(next(&header(high, 15_000_000), 11), high);
    assert_eq!(next(&header(high, 0), 11), high - high / 8);
    assert_eq!(next(&header(floor.units(), 0), 11), floor.units());

    // Skipped slots count as empty, so an excessive fee cannot stay forever
    let one_skipped = next(&header(high, 0), 12);
    assert_eq!(one_skipped, (high - high / 8) - (high - high / 8) / 8);
    assert_eq!(next(&header(high, 30_000_000), 1_000), floor.units());

    // Must return at once even for a slot in the far future, also where
    // rounding stops the fee from falling any further
    let mut genesis = chain.spec.genesis().clone();
    genesis.rules.min_base_fee = Amount::from_units(1);
    let spec = ChainSpec::new(genesis, vec![]).unwrap();
    let stuck = next_base_fee(&spec, &header(100, 0), u64::MAX);
    assert!(stuck.units() < 8);
}

#[test]
fn a_rotated_key_replaces_the_old_one() {
    let phrase = SeedPhrase::from_entropy(&[0; 32]);
    let (old, new) = (account(0), Account::new(&phrase, 0, 1));
    let mut chain = Chain::new(vec![(old.address(), kisi("10"))]);
    let mut rotate = body(&old, 0, POOL, Amount::ZERO);
    rotate.action = Action::RotateKey {
        new_key: new.public_key(),
    };
    // Even the very first transaction may rotate, and the new key works within
    // the same block
    let next = |signer: &Account, nonce| {
        signer.sign(body(signer, nonce, POOL, kisi("1")), false, &[0; 32])
    };
    chain.add(vec![old.sign(rotate, true, &[0; 32]), next(&new, 1)]);
    let known: Option<PublicKey> = chain.ledger().public_key(old.address()).unwrap();
    assert_eq!(known, Some(new.public_key()));
    assert!(matches!(
        chain.reject(next(&old, 2)),
        InvalidTransaction::Malformed(TransactionError::Signature(_))
    ));
    chain.add(vec![next(&new, 2)]);
}

/// Compares many random transfers with a trivial ledger. Senders, recipients,
/// the validator and the community pool overlap on purpose.
#[test]
fn money_is_neither_created_nor_destroyed() {
    let people: Vec<Account> = (0..4).map(account).collect();
    let mut everyone: Vec<Address> = people.iter().map(Account::address).collect();
    everyone.extend([POOL, validator()]);
    let start = kisi("50");
    let mut chain = Chain::new(everyone.iter().map(|a| (*a, start)).collect());
    let mut model: BTreeMap<Address, u128> = everyone.iter().map(|a| (*a, start.units())).collect();
    let mut nonces = [0u64; 4];

    for round in 0..12u8 {
        let mut txs = Vec::new();
        let mut fees = 0;
        let base_fee = next_base_fee(&chain.spec, &chain.tip, chain.tip.slot + 1).units();
        for i in 0..6u8 {
            let random = sha3_256(&[&[round, i]]);
            let from = usize::from(random[0]) % people.len();
            let to = everyone[usize::from(random[1]) % everyone.len()];
            let value = u128::from(random[2]) * 10u128.pow(15);
            let sender = &people[from];
            let mut body = body(sender, nonces[from], to, Amount::from_units(value));
            body.max_tip_per_gas = Amount::from_units(u128::from(random[3]));
            let tx = sender.sign(body, nonces[from] == 0, &random);
            nonces[from] += 1;

            let gas = intrinsic_gas(&chain.spec.genesis().rules, tx.encode().len());
            let fee = u128::from(gas) * (base_fee + u128::from(random[3]));
            fees += fee;
            *model.get_mut(&sender.address()).unwrap() -= value + fee;
            *model.get_mut(&to).unwrap() += value;
            txs.push(tx);
        }
        *model.get_mut(&POOL).unwrap() += fees * 30 / 100;
        *model.get_mut(&validator()).unwrap() += fees - fees * 30 / 100;
        chain.add(txs);
        for address in &everyone {
            assert_eq!(chain.balance(*address).units(), model[address], "{round}");
        }
    }
    assert_eq!(model.values().sum::<u128>(), 6 * start.units());
}

#[test]
fn a_broken_genesis_is_refused() {
    let genesis = Chain::new(vec![(POOL, kisi("1"))]).spec.genesis().clone();
    let check = |change: &dyn Fn(&mut Genesis)| {
        let mut changed = genesis.clone();
        change(&mut changed);
        ChainSpec::new(changed, vec![]).map(|_| ())
    };
    assert_eq!(check(&|_| ()), Ok(()));
    let key = |i: u8| SecretKey::ml_dsa_44(&[i; 32]).public_key();
    for validators in [vec![], vec![key(1), key(1)], (0..33).map(key).collect()] {
        assert_eq!(
            check(&|g| g.validators = validators.clone()),
            Err(GenesisError::InvalidValidators)
        );
    }
    let duplicate = Err(GenesisError::DuplicateAddress);
    assert_eq!(check(&|g| g.balances.push((POOL, kisi("1")))), duplicate);
    assert_eq!(check(&|g| g.nonces = vec![(POOL, 1); 2]), duplicate);
    assert_eq!(
        check(&|g| g.balances.push((validator(), Amount::TOTAL_SUPPLY))),
        Err(GenesisError::TooMuchMoney)
    );
    let invalid = Err(GenesisError::InvalidRules);
    assert_eq!(check(&|g| g.rules.slot_seconds = 0), invalid);
    assert_eq!(check(&|g| g.rules.gas_target = 0), invalid);
    assert_eq!(check(&|g| g.rules.community_percent = 101), invalid);
    assert_eq!(check(&|g| g.rules.max_block_len = 100), invalid);
    assert_eq!(check(&|g| g.rules.min_base_fee = Amount::ZERO), invalid);
}

/// Someone who moves to a new network with the same chain id keeps the nonce.
#[test]
fn old_transactions_cannot_be_repeated_on_a_new_network() {
    let (alice, bob) = (account(0), account(1));
    let old = transfer(&alice, 0, bob.address(), "1");
    let mut genesis = Chain::new(vec![(alice.address(), kisi("5"))])
        .spec
        .genesis()
        .clone();
    genesis.nonces = vec![(alice.address(), 1), (bob.address(), 7)];
    let mut chain = Chain::with_spec(ChainSpec::new(genesis, vec![]).unwrap());
    assert_eq!(
        chain.reject(old),
        InvalidTransaction::NonceTooLow { expected: 1 }
    );
    assert_eq!(chain.ledger().account(bob.address()).unwrap().nonce, 7);
    // The new network does not know the key yet
    let body = body(&alice, 1, bob.address(), kisi("1"));
    chain.add(vec![alice.sign(body, true, &[0; 32])]);
    assert_eq!(chain.balance(bob.address()), kisi("1"));
}

fn upgraded(upgrades: Vec<Upgrade>) -> Result<ChainSpec, GenesisError> {
    let genesis = Chain::new(vec![(account(0).address(), kisi("100"))])
        .spec
        .genesis()
        .clone();
    ChainSpec::new(genesis, upgrades)
}

#[test]
fn upgrades_change_the_rules_from_their_slot_on() {
    let expensive = Rules {
        min_base_fee: Amount::from_units(7_000_000_000),
        ..Rules::default()
    };
    let new_validator = SecretKey::ml_dsa_44(&[0xbb; 32]).public_key();
    let spec = upgraded(vec![
        Upgrade {
            slot: 10,
            rules: Some(expensive.clone()),
            validators: None,
            contracts: false,
            staking: None,
            extended: false,
            services: false,
            revised: false,
        },
        Upgrade {
            slot: 20,
            rules: None,
            validators: Some(vec![new_validator.clone()]),
            contracts: false,
            staking: None,
            extended: false,
            services: false,
            revised: false,
        },
    ])
    .unwrap();
    let versions = [0, 9, 10, 19, 20, 99].map(|slot| spec.version_at(slot));
    assert_eq!(versions, [1, 1, 2, 2, 3, 3]);
    assert_eq!(*spec.rules_at(9), Rules::default());
    assert_eq!(*spec.rules_at(20), expensive);

    let mut chain = Chain::with_spec(spec.clone());
    let new_address = Address::from_first_key(&new_validator);
    let pay = |nonce| transfer(&account(0), nonce, POOL, "1");
    let mut headers = Vec::new();
    for (nonce, slot) in [9, 10, 20, 21].into_iter().enumerate() {
        headers.push(chain.add_in(slot, vec![pay(nonce as u64)]).header);
    }
    let fees = headers.iter().map(|header| header.base_fee.units());
    let floor = 1_000_000_000;
    assert_eq!(
        fees.collect::<Vec<_>>(),
        [floor, 7 * floor, 7 * floor, 7 * floor]
    );
    // The old validators still decide on the first block after the change,
    // because its parent is older
    let proposers = headers.iter().map(|header| header.proposer);
    assert_eq!(
        proposers.collect::<Vec<_>>(),
        [validator(), validator(), validator(), new_address]
    );
    let set = spec.appointed_with_root(&headers[3].validators_root);
    assert_eq!(set.unwrap().keys(), [new_validator]);
    assert_eq!(spec.appointed_with_root(&[0; 32]), None);
}

/// A node that missed an update must notice it instead of blaming the others.
#[test]
fn an_outdated_node_recognizes_newer_rules() {
    let upgrade = Upgrade {
        slot: 5,
        rules: Some(Rules::default()),
        validators: None,
        contracts: false,
        staking: None,
        extended: false,
        services: false,
        revised: false,
    };
    let new = Chain::with_spec(upgraded(vec![upgrade]).unwrap());
    let old = Chain::with_spec(upgraded(vec![]).unwrap());
    assert_eq!(old.spec.hash(), new.spec.hash());
    assert_eq!(old.spec.fingerprint(4), new.spec.fingerprint(4));
    assert_ne!(old.spec.fingerprint(5), new.spec.fingerprint(5));

    let tx = || vec![transfer(&account(0), 0, POOL, "1")];
    assert!(old.verify(&new.build(4, tx()).block).is_ok());
    assert!(matches!(
        old.verify(&new.build(5, tx()).block),
        Err(BlockError::WrongVersion {
            expected: 1,
            found: 2
        })
    ));
}

/// Nodes from before the stakes must keep accepting newer ones until the first
/// upgrade with stakes. These come from the program that ran the network then.
#[test]
fn older_nodes_recognize_the_upgrades_they_know() {
    let key = |number| SecretKey::ml_dsa_44(&[number; 32]).public_key();
    let genesis = Genesis {
        chain_id: 1,
        start_time: 0,
        rules: Rules::default(),
        community_pool: Address::from_first_key(&key(9)),
        validators: vec![key(1)],
        balances: vec![],
        nonces: vec![],
    };
    let mut upgrades = vec![
        Upgrade {
            slot: 5,
            validators: Some(vec![key(2)]),
            ..Upgrade::default()
        },
        Upgrade {
            slot: 9,
            rules: Some(Rules {
                gas_target: 1_000_000,
                ..Rules::default()
            }),
            contracts: true,
            ..Upgrade::default()
        },
        Upgrade {
            slot: 12,
            staking: Some(StakingRules {
                period_slots: 600,
                max_validators: 16,
                min_stake: kisi("1000"),
                unbonding_periods: 168,
                min_total_stake: kisi("100000"),
                min_validators: 4,
                faucet: None,
            }),
            ..Upgrade::default()
        },
    ];
    let spec = ChainSpec::new(genesis.clone(), upgrades.clone()).unwrap();
    let hex = |hash: [u8; 32]| hash.map(|byte| format!("{byte:02x}")).concat();
    for (slot, expected) in [
        (
            0,
            "11f96ecda3d98ab560ec77972285281bf32fdfc8877ed26a135eb54468452828",
        ),
        (
            5,
            "d5a668b2e8fce95bc68b7a90f6a82eb5d3a9544eed07d9b806644affd1e40a31",
        ),
        (
            9,
            "fca89be19d175ee465037569cf47d17e3cf19e3ba95c88cbae611944292696b1",
        ),
        (
            11,
            "fca89be19d175ee465037569cf47d17e3cf19e3ba95c88cbae611944292696b1",
        ),
    ] {
        assert_eq!(hex(spec.fingerprint(slot)), expected);
    }
    // Every limit counts from then on
    let with_stakes = spec.fingerprint(12);
    upgrades[2].staking.as_mut().unwrap().max_validators = 17;
    let other = ChainSpec::new(genesis, upgrades).unwrap();
    assert_ne!(other.fingerprint(12), with_stakes);
    assert_eq!(other.fingerprint(11), spec.fingerprint(11));
}

#[test]
fn broken_upgrades_are_refused() {
    let at = |slot| Upgrade {
        slot,
        rules: None,
        validators: None,
        contracts: false,
        staking: None,
        extended: false,
        services: false,
        revised: false,
    };
    let invalid = Some(GenesisError::InvalidUpgrades);
    assert!(upgraded(vec![at(1), at(2)]).is_ok());
    assert_eq!(upgraded(vec![at(0)]).err(), invalid);
    assert_eq!(upgraded(vec![at(2), at(2)]).err(), invalid);
    let mut faster = at(1);
    faster.rules = Some(Rules {
        slot_seconds: 3,
        ..Rules::default()
    });
    assert_eq!(upgraded(vec![faster]).err(), invalid);
    let mut broken = at(1);
    broken.rules = Some(Rules {
        gas_target: 0,
        ..Rules::default()
    });
    assert_eq!(
        upgraded(vec![broken]).err(),
        Some(GenesisError::InvalidRules)
    );
    let mut nobody = at(1);
    nobody.validators = Some(vec![]);
    assert_eq!(
        upgraded(vec![nobody]).err(),
        Some(GenesisError::InvalidValidators)
    );
}
