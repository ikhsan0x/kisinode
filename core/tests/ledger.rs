//! Runs natively and on wasm32.

use std::collections::BTreeMap;

use kisi_core::{
    Action, Address, Amount, Genesis, GenesisError, Rules, Transaction, TransactionBody,
    TransactionError,
    block::{BLOCK_OVERHEAD, Block, Header},
    crypto::{PublicKey, SecretKey, sha3_256},
    ledger::{
        BlockError, InvalidTransaction, Ledger, Proposal, genesis_block, intrinsic_gas,
        next_base_fee, propose_block, verify_block,
    },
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
    genesis: Genesis,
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
        };
        let mut store = MemoryStore::default();
        let (tip, update) = genesis_block(&genesis, &store).unwrap();
        store.write(update);
        Self {
            genesis,
            store,
            tip,
        }
    }

    fn propose(&self, slot: u64, txs: Vec<Transaction>) -> Proposal {
        propose_block(&self.genesis, &self.tip, &self.store, slot, txs).unwrap()
    }

    fn verify(&self, block: &Block) -> Result<(), BlockError> {
        verify_block(&self.genesis, &self.tip, &self.store, block).map(|_| ())
    }

    /// Adds a block with exactly these transactions, checked like a block that
    /// came from another node.
    fn add(&mut self, txs: Vec<Transaction>) -> Block {
        let proposal = self.propose(self.tip.slot + 1, txs.clone());
        assert_eq!(proposal.rejected, []);
        assert_eq!(proposal.transactions, txs);
        let (block, _) = proposal.sign(&validator_key(), &[0; 32]);
        let update = verify_block(&self.genesis, &self.tip, &self.store, &block).unwrap();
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
        let proposal = self.propose(self.tip.slot + 1, vec![tx]);
        assert!(proposal.transactions.is_empty());
        proposal.rejected[0].1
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
            hex(chain.genesis.hash()),
            hex(chain.tip.state_root),
            hex(chain.tip.id())
        ],
        [
            "b9e48ff707eeeeb4ebd0b4a56cb73d1d2cab1deb5292921f52d9d328d34ac9c8",
            "7b7cebb4da51c6fdb7b46da3df7ddb3951287c8303ffd2b1494a47e1e7522a43",
            "f8694170ce118c49e53343c42f263826dacbe57c89c43431f824ca76f7918066"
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
    let mixed = chain.propose(1, vec![b0, first, b1, b2, b3, second]);
    let clean = chain.propose(1, good.to_vec());
    assert_eq!(mixed.rejected.len(), 4);
    assert_eq!(mixed.header, clean.header);
}

#[test]
fn a_block_is_rejected_after_any_change() {
    let (alice, bob) = (account(0), account(1));
    let chain = Chain::new(vec![(alice.address(), kisi("100"))]);
    let txs = vec![
        transfer(&alice, 0, bob.address(), "1"),
        transfer(&alice, 1, bob.address(), "2"),
    ];
    let (block, _) = chain.propose(3, txs).sign(&validator_key(), &[0; 32]);
    assert!(chain.verify(&block).is_ok());

    // The proposer itself lies, so the signature is always valid
    let lie = |change: &dyn Fn(&mut Block)| {
        let mut changed = block.clone();
        change(&mut changed);
        let id = changed.header.id();
        let domain = kisi_core::crypto::Domain::BlockProposal;
        changed.signature = validator_key().sign(domain, &id, &[0; 32]);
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

    // Someone else signs an otherwise perfect block
    let mut stolen = block.clone();
    stolen.signature = SecretKey::ml_dsa_44(&[1; 32]).sign(
        kisi_core::crypto::Domain::BlockProposal,
        &block.header.id(),
        &[0; 32],
    );
    assert!(matches!(
        chain.verify(&stolen),
        Err(BlockError::Signature(_))
    ));
}

#[test]
fn a_proposer_cannot_include_an_invalid_transaction() {
    let (alice, bob) = (account(0), account(1));
    let chain = Chain::new(vec![(alice.address(), kisi("100"))]);
    let (mut block, _) = chain
        .propose(1, vec![transfer(&alice, 0, bob.address(), "1")])
        .sign(&validator_key(), &[0; 32]);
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
    let domain = kisi_core::crypto::Domain::BlockProposal;
    block.signature = validator_key().sign(domain, &block.header.id(), &[0; 32]);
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
    let proposal = chain.propose(chain.tip.slot + 1, txs.clone());
    assert_eq!(proposal.transactions, txs[..38]);
    // The rest did not fit, but is still valid
    assert_eq!(proposal.rejected, []);
    let (block, update) = proposal.sign(&validator_key(), &[0; 32]);
    let len = borsh::to_vec(&block).unwrap().len();
    assert_eq!(len, BLOCK_OVERHEAD + 38 * 2_539);
    assert!(len <= 100_000);
    assert!(block.header.gas_used > 29_000_000);

    chain.store.write(update);
    chain.tip = block.header;
    // Full blocks make the next one more expensive
    let next = next_base_fee(&chain.genesis, &chain.tip, chain.tip.slot + 1);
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
    let next = |header: &Header, slot: u64| next_base_fee(&chain.genesis, header, slot).units();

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
    let mut genesis = chain.genesis.clone();
    genesis.rules.min_base_fee = Amount::from_units(1);
    let stuck = next_base_fee(&genesis, &header(100, 0), u64::MAX);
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
        let base_fee = next_base_fee(&chain.genesis, &chain.tip, chain.tip.slot + 1).units();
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

            let gas = intrinsic_gas(&chain.genesis.rules, tx.encode().len());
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
    let genesis = Chain::new(vec![(POOL, kisi("1"))]).genesis;
    let check = |change: &dyn Fn(&mut Genesis)| {
        let mut changed = genesis.clone();
        change(&mut changed);
        changed.check()
    };
    assert_eq!(check(&|_| ()), Ok(()));
    assert_eq!(
        check(&|g| g.validators.clear()),
        Err(GenesisError::NoValidators)
    );
    assert_eq!(
        check(&|g| g.balances.push((POOL, kisi("1")))),
        Err(GenesisError::DuplicateBalance)
    );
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
