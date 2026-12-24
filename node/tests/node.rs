use std::{collections::BTreeMap, path::Path};

use kisi_chain::{Changes, PoolError, RecentStore, Storage, SubmitError, genesis_file};
use kisi_core::{
    Action, Address, Amount, Genesis, Rules, Transaction, TransactionBody, TransactionError,
    block::Block,
    crypto::SecretKey,
    ledger::{InvalidTransaction, verify_block},
    state::MemoryStore,
    wallet::{Account, SeedPhrase},
};
use kisinode::{Node, Store};

const POOL: Address = Address::from_bytes([0xcc; 20]);

fn account(index: u32) -> Account {
    Account::new(&SeedPhrase::from_entropy(&[0; 32]), index, 0)
}

fn validator() -> SecretKey {
    SecretKey::ml_dsa_44(&[0xaa; 32])
}

fn genesis() -> Genesis {
    Genesis {
        chain_id: 5_494,
        start_time: 1_800_000_000,
        rules: Rules::default(),
        community_pool: POOL,
        validators: vec![validator().public_key()],
        balances: vec![
            (account(0).address(), "1000".parse().unwrap()),
            (account(1).address(), "1000".parse().unwrap()),
        ],
    }
}

fn node() -> Node {
    Node::with_store(genesis(), Store::in_memory().unwrap()).unwrap()
}

fn open(genesis: Genesis, path: &Path) -> anyhow::Result<Node> {
    Node::with_store(genesis, Store::open(path)?)
}

fn produce(node: &mut Node, slot: u64) -> Option<Block> {
    node.produce(slot, &validator(), &[0; 32]).unwrap()
}

fn transfer(sender: &Account, nonce: u64, value: &str) -> Transaction {
    let body = TransactionBody {
        chain_id: 5_494,
        nonce,
        sender: sender.address(),
        gas_limit: 2_000_000,
        max_fee_per_gas: Amount::from_units(10_000_000_000),
        max_tip_per_gas: Amount::from_units(1_000_000_000),
        action: Action::Call {
            to: account(2).address(),
            value: value.parse().unwrap(),
            input: Vec::new(),
        },
    };
    sender.sign(body, nonce == 0, &[0; 32])
}

/// Adds `count` blocks with one transfer each.
fn grow(node: &mut Node, count: u64) {
    for _ in 0..count {
        let nonce = node.pending(account(0).address()).unwrap().next_nonce;
        node.submit(transfer(&account(0), nonce, "0.001")).unwrap();
        let slot = node.tip().slot + 2;
        produce(node, slot).unwrap();
    }
}

#[test]
fn sqlite_and_memory_agree_on_every_block() {
    let mut node = node();
    grow(&mut node, 30);

    let mut memory = MemoryStore::default();
    let (mut parent, update) = kisi_core::ledger::genesis_block(node.genesis(), &memory).unwrap();
    memory.write(update);
    let mut follower = self::node();
    for height in 1..=30 {
        let block = node.store().block(height).unwrap().unwrap();
        let update = verify_block(node.genesis(), &parent, &memory, &block).unwrap();
        memory.write(update);
        follower.import(&block).unwrap();
        parent = block.header;
    }
    assert_eq!(parent, *node.tip());
    assert_eq!(follower.tip(), node.tip());
}

/// Applies changes the way a browser does, to a disk that outlives the node.
fn save(disk: &mut BTreeMap<Vec<u8>, Vec<u8>>, changes: Changes) {
    for (key, value) in changes {
        match value {
            Some(value) => disk.insert(key, value),
            None => disk.remove(&key),
        };
    }
}

#[test]
fn a_browser_continues_from_what_it_has_saved() {
    const KEPT: usize = 8;
    let mut server = node();
    grow(&mut server, 40);
    let me = account(2).address();
    let mut disk = BTreeMap::new();
    for height in 1..=40 {
        // Closes the tab after every single block
        let store = RecentStore::load(me, KEPT, disk.clone());
        let mut browser = kisi_chain::Node::with_store(genesis(), store).unwrap();
        assert_eq!(browser.tip().height, height - 1);
        let block = server.store().block(height).unwrap().unwrap();
        browser.import(&block).unwrap();
        browser.store_mut().prune_state(height).unwrap();
        save(&mut disk, browser.store_mut().take_changes());
        assert_eq!(browser.store_mut().take_changes(), Changes::new());
    }
    let store = RecentStore::load(me, KEPT, disk.clone());
    let browser = kisi_chain::Node::with_store(genesis(), store).unwrap();
    assert_eq!(browser.tip(), server.tip());
    assert_eq!(browser.store().first_block().unwrap(), 33);
    assert_eq!(browser.account(me).unwrap(), server.account(me).unwrap());
    // Remembers every transaction of its user, long after the block is gone
    let own = browser.store().own_transactions().unwrap();
    let heights: Vec<u64> = own.iter().map(|tx| tx.height).collect();
    assert_eq!(heights, (1..=40).rev().collect::<Vec<_>>());
    // Blocks, transactions and the tree nodes and values of a single version
    assert!(disk.len() < 80, "{} entries", disk.len());

    // Another network or damaged data must not go unnoticed
    let mut other = genesis();
    other.start_time += 1;
    let load = |disk| RecentStore::load(me, KEPT, disk);
    assert!(kisi_chain::Node::with_store(other, load(disk.clone())).is_err());
    disk.retain(|key, _| key[0] != 2);
    assert!(kisi_chain::Node::with_store(genesis(), load(disk)).is_err());
}

#[test]
fn a_transaction_is_kept_until_a_block_includes_it() {
    let mut server = node();
    let me = account(0).address();
    let mut store = RecentStore::new(me, 10);
    let txs: Vec<_> = (0..3)
        .map(|nonce| transfer(&account(0), nonce, "1"))
        .collect();
    txs.iter().rev().for_each(|tx| store.keep_waiting(tx));
    assert_eq!(store.kept_waiting().unwrap(), txs);

    let mut browser = kisi_chain::Node::with_store(genesis(), store).unwrap();
    server.submit(txs[0].clone()).unwrap();
    server.submit(txs[1].clone()).unwrap();
    let block = produce(&mut server, 1).unwrap();
    browser.import(&block).unwrap();
    assert_eq!(browser.store().kept_waiting().unwrap(), txs[2..]);
    browser.store_mut().drop_waiting(&txs[2].body.id());
    assert_eq!(browser.store().kept_waiting().unwrap(), []);
}

#[test]
fn a_node_continues_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chain.sqlite");
    let tip = {
        let mut node = open(genesis(), &path).unwrap();
        grow(&mut node, 5);
        node.tip().clone()
    };
    let mut node = open(genesis(), &path).unwrap();
    assert_eq!(*node.tip(), tip);
    // The slot of the last block cannot be used a second time
    node.submit(transfer(&account(1), 0, "1")).unwrap();
    assert!(produce(&mut node, tip.slot).is_none());
    grow(&mut node, 1);
    assert_eq!(node.tip().height, 6);
    drop(node);

    let mut other = genesis();
    other.start_time += 1;
    let error = open(other, &path).err().unwrap();
    assert!(error.to_string().contains("another genesis"), "{error}");
}

#[test]
fn damaged_storage_is_noticed_at_startup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chain.sqlite");
    let mut node = open(genesis(), &path).unwrap();
    grow(&mut node, 2);
    drop(node);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute("DELETE FROM state_nodes", []).unwrap();
    drop(db);
    assert!(open(genesis(), &path).is_err());
}

#[test]
fn pruning_keeps_the_latest_state_usable() {
    let mut node = node();
    grow(&mut node, 40);
    let height = node.tip().height;
    let blocks: Vec<_> = (1..=height)
        .map(|h| node.store().block(h).unwrap().unwrap())
        .collect();

    // Replays the chain into a store that forgets everything but one version
    let mut store = Store::in_memory().unwrap();
    let (mut parent, update) = kisi_core::ledger::genesis_block(node.genesis(), &store).unwrap();
    store.append_genesis(&parent, update).unwrap();
    for block in &blocks {
        let update = verify_block(node.genesis(), &parent, &store, block).unwrap();
        store.append(block, update).unwrap();
        store.prune_state(block.header.height).unwrap();
        parent = block.header.clone();
    }
    let (nodes, values) = store.state_size().unwrap();
    let (all_nodes, all_values) = node.store().state_size().unwrap();
    assert!(
        nodes < 20 && nodes * 5 < all_nodes,
        "{nodes} of {all_nodes}"
    );
    // Three accounts, the pool and the validator, and one public key
    assert_eq!(values, 6);
    assert!(all_values > 100);

    let mut pruned = Node::with_store(genesis(), store).unwrap();
    grow(&mut pruned, 3);
    assert_eq!(pruned.tip().height, height + 3);
}

#[test]
fn waiting_transactions_build_on_each_other() {
    let mut node = node();
    let alice = account(0);
    let submit = |node: &mut Node, nonce, value| node.submit(transfer(&alice, nonce, value));

    // The key travels with the first transaction only, even while it still waits
    submit(&mut node, 0, "1").unwrap();
    submit(&mut node, 1, "1").unwrap();
    assert!(matches!(
        submit(&mut node, 3, "1"),
        Err(SubmitError::Invalid(InvalidTransaction::NonceTooHigh {
            expected: 2
        }))
    ));
    assert!(matches!(
        submit(&mut node, 1, "1"),
        Err(SubmitError::Pool(PoolError::AlreadyKnown))
    ));
    // 998 KISI are still free, minus what the first two may cost in fees
    assert!(matches!(
        submit(&mut node, 2, "998"),
        Err(SubmitError::Invalid(
            InvalidTransaction::InsufficientBalance
        ))
    ));
    submit(&mut node, 2, "997").unwrap();

    let block = produce(&mut node, 1).unwrap();
    assert_eq!(block.transactions.len(), 3);
    assert_eq!(node.waiting(), 0);
    assert!(matches!(
        submit(&mut node, 0, "1"),
        Err(SubmitError::Invalid(InvalidTransaction::NonceTooLow {
            expected: 3
        }))
    ));
}

#[test]
fn a_waiting_rotation_changes_the_expected_key() {
    let mut node = node();
    let phrase = SeedPhrase::from_entropy(&[0; 32]);
    let (old, new) = (account(0), Account::new(&phrase, 0, 1));
    let mut rotate = transfer(&old, 0, "0").body;
    rotate.action = Action::RotateKey {
        new_key: new.public_key(),
    };
    node.submit(old.sign(rotate, true, &[0; 32])).unwrap();
    assert!(matches!(
        node.submit(transfer(&old, 1, "1")),
        Err(SubmitError::Invalid(InvalidTransaction::Malformed(
            TransactionError::Signature(_)
        )))
    ));
    node.submit(transfer(&new, 1, "1")).unwrap();
    let block = produce(&mut node, 1).unwrap();
    assert_eq!(block.transactions.len(), 2);
}

#[test]
fn no_block_without_transactions_or_out_of_turn() {
    let mut node = node();
    assert!(produce(&mut node, 1).is_none());
    node.submit(transfer(&account(0), 0, "1")).unwrap();
    let stranger = SecretKey::ml_dsa_44(&[1; 32]);
    assert!(node.produce(1, &stranger, &[0; 32]).unwrap().is_none());
    assert_eq!(node.waiting(), 1);
    assert!(produce(&mut node, 1).is_some());
}

#[test]
fn a_genesis_file_keeps_the_hash() {
    let mut original = genesis();
    original.balances.sort();
    let json = genesis_file::to_json(&original).unwrap();
    assert_eq!(genesis_file::parse(&json).unwrap().hash(), original.hash());
    assert!(genesis_file::parse(&json.replace("gas_target", "gas_tarjet")).is_err());
}
