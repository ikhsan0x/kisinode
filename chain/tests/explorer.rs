//! What an explorer shows has to agree with the ledger.

use kisi_chain::{
    Fee, Node, Position, RecentStore, Storage,
    explorer::{BlockSummary, Explorer},
    transfer, transfer_gas,
};
use kisi_core::{
    Address, Amount, ChainSpec, Genesis, Rules,
    consensus::{Ballot, Certificate, Vote, VoteKind},
    crypto::SecretKey,
    ledger::build_block,
    wallet::{Account, SeedPhrase},
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// The beginning of a minute.
const START: u64 = 1_800_000_000;

fn account(index: u32) -> Account {
    Account::new(&SeedPhrase::from_entropy(&[0; 32]), index, 0)
}

fn key(seed: u8) -> SecretKey {
    SecretKey::ml_dsa_44(&[seed; 32])
}

fn new_node(max_blocks: usize) -> Node<RecentStore> {
    let genesis = Genesis {
        chain_id: 1,
        start_time: START,
        rules: Rules::default(),
        community_pool: Address::from_bytes([0xcc; 20]),
        validators: vec![key(1).public_key(), key(2).public_key()],
        balances: vec![(account(0).address(), "1000".parse().unwrap())],
        nonces: vec![],
    };
    let spec = ChainSpec::new(genesis, vec![]).unwrap();
    let store = RecentStore::new(account(5).address(), max_blocks);
    Node::with_store(spec, store).unwrap()
}

/// Sends `tips.len()` transfers with these tips to account 1 in one block. Both
/// validators accept it if it is `signed`.
fn add(node: &mut Node<RecentStore>, slot: u64, tips: &[u128], signed: bool) {
    let sender = account(0);
    let nonce = node.account(sender.address()).unwrap().nonce;
    let txs = (nonce..).zip(tips).map(|(nonce, tip)| {
        let position = Position {
            chain_id: 1,
            nonce,
            first: nonce == 0,
        };
        let fee = Fee {
            max: Amount::from_units(50_000_000_000),
            tip: Amount::from_units(*tip),
        };
        let value = (account(1).address(), Amount::ONE_KISI);
        transfer(
            &sender,
            position,
            transfer_gas(&Rules::default(), position.first),
            value,
            fee,
            &[7; 32],
        )
    });
    let txs: Vec<_> = txs.collect();
    let new = build_block(node.spec(), node.tip(), node.store(), slot, txs).unwrap();
    assert_eq!(new.block.transactions.len(), tips.len());
    let ballot = Ballot {
        height: new.block.header.height,
        slot,
        block: new.block.header.id(),
    };
    let network = node.spec().hash();
    let sign = |number| {
        let signer = (number, &key(1 + number as u8));
        let vote = Vote::sign(VoteKind::Precommit, ballot, &network, signer, &[0; 32]);
        (number, vote.signature)
    };
    let certificate = Certificate {
        slot,
        signatures: vec![sign(0), sign(1)],
    };
    node.import(&new.block, signed.then_some(&certificate))
        .unwrap();
}

fn block(node: &mut Node<RecentStore>, slot: u64, tips: &[u128]) {
    add(node, slot, tips, true);
}

#[test]
fn counts_recent_transactions_and_finds_the_median_price() {
    let mut node = new_node(100);
    let mut explorer = Explorer::default();
    explorer.update(&node).unwrap();
    let genesis = node.genesis().clone();
    let quiet = explorer.activity(&genesis, START + 600, 3);
    assert_eq!((quiet.transactions, quiet.peak), (0, 0));
    assert_eq!(quiet.median_gas_price, None);
    assert_eq!(quiet.minutes, [0, 0, 0]);

    // Slots 1 and 2 are in the first minute, slot 11 in the second
    block(&mut node, 1, &[1]);
    block(&mut node, 2, &[9, 8]);
    block(&mut node, 11, &[3, 4]);
    explorer.update(&node).unwrap();
    let at = |slot| explorer.activity(&genesis, genesis.slot_time(slot), 3);
    let now = at(12);
    assert_eq!(now.minutes, [0, 3, 2]);
    assert_eq!((now.transactions, now.window, now.peak), (4, 60, 2));
    let floor = genesis.rules.min_base_fee;
    let four = floor.checked_add(Amount::from_units(4));
    assert_eq!(now.median_gas_price, four);
    // The block of the current slot counts once the slot is over
    assert_eq!(at(11).transactions, 3);
    assert_eq!(at(21).transactions, 2);
    assert_eq!(at(22).transactions, 0);
    // A clock that is behind must not hide the newest block or panic
    assert_eq!(at(9).minutes, [0, 0, 5]);
}

#[test]
fn validators_earn_exactly_what_the_ledger_pays() {
    let mut node = new_node(100);
    for slot in [1, 2, 4, 6] {
        block(&mut node, slot, &[1_000, 2_000]);
    }
    let mut explorer = Explorer::default();
    explorer.update(&node).unwrap();
    let validators = explorer.validators(node.validators());
    let found: Vec<_> = validators
        .iter()
        .map(|v| (v.blocks, v.transactions, v.newest))
        .collect();
    // An even slot belongs to the first validator
    assert_eq!(found, [(3, 6, Some(4)), (1, 2, Some(1))]);
    for (validator, key) in validators.iter().zip([key(1), key(2)]) {
        assert_eq!(
            validator.address,
            Address::from_first_key(&key.public_key())
        );
        let account = node.account(validator.address).unwrap();
        assert_eq!(validator.earned, account.balance);
    }
}

#[test]
fn tells_which_validators_are_still_there() {
    let mut node = new_node(100);
    let mut explorer = Explorer::default();
    // An odd slot belongs to the second validator. Nobody can tell who signed a
    // block that came without a certificate
    for (slot, signed) in [(1, false), (2, true), (4, false)] {
        add(&mut node, slot, &[1], signed);
    }
    explorer.update(&node).unwrap();
    let seen = explorer.validators(node.validators());
    let seen: Vec<_> = seen.iter().map(|validator| validator.last_seen).collect();
    assert_eq!(seen, [Some(3), Some(2)]);
    let signers = explorer.blocks().values().map(|block| block.signers.len());
    assert_eq!(signers.collect::<Vec<_>>(), [0, 2, 0]);
    // Certificates are temporary, unlike the names of those who signed
    assert_eq!(node.store().certificate(2).unwrap(), None);
    assert_eq!(node.store().signers(2).unwrap(), Some(vec![0, 1]));
}

#[test]
fn forgets_blocks_together_with_the_node() {
    let mut node = new_node(2);
    let mut explorer = Explorer::default();
    for slot in 1..=3 {
        block(&mut node, slot, &[1]);
        explorer.update(&node).unwrap();
    }
    let blocks = explorer.blocks();
    assert_eq!(blocks.keys().copied().collect::<Vec<_>>(), [2, 3]);
    let newest: &BlockSummary = &blocks[&3];
    assert_eq!(newest.id, node.tip().id());
    assert!(newest.involves(account(0).address()) && newest.involves(account(1).address()));
    assert!(!newest.involves(account(2).address()));
}
