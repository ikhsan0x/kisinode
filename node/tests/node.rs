use kisi_core::{
    Action, Address, Amount, Genesis, Rules, Transaction, TransactionBody, TransactionError,
    crypto::SecretKey,
    ledger::{InvalidTransaction, verify_block},
    state::MemoryStore,
    wallet::{Account, SeedPhrase},
};
use kisinode::{Node, PoolError, Store, SubmitError, genesis_file};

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
        node.produce(slot, &validator()).unwrap().unwrap();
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

#[test]
fn a_node_continues_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chain.sqlite");
    let tip = {
        let mut node = Node::open(genesis(), &path).unwrap();
        grow(&mut node, 5);
        node.tip().clone()
    };
    let mut node = Node::open(genesis(), &path).unwrap();
    assert_eq!(*node.tip(), tip);
    // The slot of the last block cannot be used a second time
    node.submit(transfer(&account(1), 0, "1")).unwrap();
    assert!(node.produce(tip.slot, &validator()).unwrap().is_none());
    grow(&mut node, 1);
    assert_eq!(node.tip().height, 6);
    drop(node);

    let mut other = genesis();
    other.start_time += 1;
    let error = Node::open(other, &path).err().unwrap();
    assert!(error.to_string().contains("another genesis"), "{error}");
}

#[test]
fn damaged_storage_is_noticed_at_startup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chain.sqlite");
    let mut node = Node::open(genesis(), &path).unwrap();
    grow(&mut node, 2);
    drop(node);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute("DELETE FROM state_nodes", []).unwrap();
    drop(db);
    assert!(Node::open(genesis(), &path).is_err());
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

    let block = node.produce(1, &validator()).unwrap().unwrap();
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
    let block = node.produce(1, &validator()).unwrap().unwrap();
    assert_eq!(block.transactions.len(), 2);
}

#[test]
fn no_block_without_transactions_or_out_of_turn() {
    let mut node = node();
    assert!(node.produce(1, &validator()).unwrap().is_none());
    node.submit(transfer(&account(0), 0, "1")).unwrap();
    let stranger = SecretKey::ml_dsa_44(&[1; 32]);
    assert!(node.produce(1, &stranger).unwrap().is_none());
    assert_eq!(node.waiting(), 1);
    assert!(node.produce(1, &validator()).unwrap().is_some());
}

#[test]
fn a_genesis_file_keeps_the_hash() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("genesis.json");
    let mut original = genesis();
    original.balances.sort();
    genesis_file::write(&path, &original).unwrap();
    assert_eq!(genesis_file::read(&path).unwrap().hash(), original.hash());

    let json = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, json.replace("gas_target", "gas_tarjet")).unwrap();
    assert!(genesis_file::read(&path).is_err());
}
