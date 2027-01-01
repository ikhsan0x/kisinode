use std::{collections::BTreeMap, path::Path};

use kisi_chain::{PoolError, RecentStore, Storage, SubmitError, genesis_file};
use kisi_core::{
    Action, Address, Amount, ChainSpec, Genesis, KISI_SCHEDULER, Rules, Transaction,
    TransactionBody, TransactionError, Upgrade,
    block::Block,
    crypto::SecretKey,
    evm::keccak,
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
        nonces: vec![],
    }
}

fn spec() -> ChainSpec {
    ChainSpec::new(genesis(), vec![]).unwrap()
}

/// A validator that decides alone.
fn node() -> Node {
    let mut node = Node::with_store(spec(), Store::in_memory().unwrap()).unwrap();
    node.vote_with(validator(), [0; 32]).unwrap();
    node
}

fn open(genesis: Genesis, path: &Path) -> anyhow::Result<Node> {
    let spec = ChainSpec::new(genesis, vec![])?;
    let mut node = Node::with_store(spec, Store::open(path)?)?;
    node.vote_with(validator(), [0; 32])?;
    Ok(node)
}

fn produce(node: &mut Node, slot: u64) -> Option<Block> {
    let before = node.tip().height;
    node.tick(slot, true).unwrap();
    let height = node.tip().height;
    (height > before).then(|| node.store().block(height).unwrap().unwrap())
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
    let (mut parent, update) = kisi_core::ledger::genesis_block(node.spec(), &memory).unwrap();
    memory.write(update);
    let mut follower = self::node();
    for height in 1..=30 {
        let block = node.store().block(height).unwrap().unwrap();
        let update = verify_block(node.spec(), &parent, &memory, &block).unwrap();
        memory.write(update.update);
        follower.import(&block, None).unwrap();
        parent = block.header;
    }
    assert_eq!(parent, *node.tip());
    assert_eq!(follower.tip(), node.tip());
}

/// Code that runs once: LOG1 with the byte at 31 of its own code as the topic.
fn announcer(topic: u8) -> Vec<u8> {
    vec![0x60, topic, 0x60, 0, 0x60, 0, 0xa1]
}

fn create(sender: &Account, nonce: u64, topic: u8) -> Transaction {
    let mut body = transfer(sender, nonce, "0").body;
    body.action = Action::Create {
        value: Amount::ZERO,
        init_code: announcer(topic),
    };
    sender.sign(body, nonce == 0, &[0; 32])
}

#[test]
fn an_older_database_learns_to_store_results() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chain.sqlite");
    let mut node = open(genesis(), &path).unwrap();
    grow(&mut node, 3);
    let expected: Vec<_> = (1..=3)
        .map(|height| {
            let block = node.store().block(height).unwrap().unwrap();
            node.outcomes(&block).unwrap()
        })
        .collect();
    assert!(expected.iter().all(|outcomes| outcomes.len() == 1));
    drop(node);
    // What an older program leaves behind
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch("DROP TABLE outcomes; DROP TABLE logs;")
        .unwrap();
    drop(old);

    let upgrade = Upgrade {
        slot: 10,
        rules: None,
        validators: None,
        contracts: true,
        staking: None,
        extended: false,
        services: false,
        revised: false,
    };
    let spec = ChainSpec::new(genesis(), vec![upgrade]).unwrap();
    let mut node = Node::with_store(spec.clone(), Store::open(&path).unwrap()).unwrap();
    node.vote_with(validator(), [1; 32]).unwrap();
    // Everything could only succeed back then, and used the same gas
    for height in 1..=3 {
        assert_eq!(node.store().outcomes(height).unwrap(), None);
        let block = node.store().block(height).unwrap().unwrap();
        assert_eq!(
            node.outcomes(&block).unwrap(),
            expected[height as usize - 1]
        );
    }

    node.tick(10, true).unwrap();
    node.submit(create(&account(0), 3, 7)).unwrap();
    node.submit(create(&account(1), 0, 8)).unwrap();
    produce(&mut node, 11).unwrap();
    node.submit(create(&account(0), 4, 7)).unwrap();
    let block = produce(&mut node, 12).unwrap();
    let topic = |number: u8| {
        let mut topic = [0; 32];
        topic[31] = number;
        topic
    };
    let store = node.store();
    let find = |heights, addresses: &[Address], topics: &[_], limit| {
        store
            .transactions_with_logs(heights, addresses, topics, limit)
            .unwrap()
    };
    assert_eq!(find(1..=9, &[], &[], 9), [(4, 0), (4, 1), (5, 0)]);
    assert_eq!(find(1..=9, &[], &[], 2), [(4, 0), (4, 1)]);
    assert_eq!(find(0..=u64::MAX, &[], &[topic(8)], 9).len(), 1);
    assert_eq!(find(1..=9, &[], &[topic(7), topic(8)], 9).len(), 3);
    assert_eq!(find(1..=4, &[], &[topic(7)], 9).len(), 1);
    let outcome = &node.outcomes(&block).unwrap()[0];
    let created = outcome.created.unwrap();
    assert_eq!(outcome.receipt.logs[0].address, created);
    assert_eq!(find(1..=9, &[created], &[], 9), [(5, 0)]);
    assert_eq!(find(1..=9, &[created], &[topic(8)], 9), []);
    let found = store.transaction(&block.transactions[0].body.id());
    let found = found.unwrap().unwrap();
    assert_eq!((found.height, found.position), (5, 0));
    assert_eq!(store.height_of(&block.header.id()).unwrap(), Some(5));

    // A follower that stores everything itself agrees
    let mut follower = Node::with_store(spec, Store::in_memory().unwrap()).unwrap();
    for height in 1..=5 {
        let block = node.store().block(height).unwrap().unwrap();
        follower.import(&block, None).unwrap();
    }
    assert_eq!(follower.tip(), node.tip());
}

/// SQLite and the store of browsers and phones must agree on every block with automatic
/// calls, and keep the same receipts.
#[test]
fn servers_and_browsers_agree_on_automatic_calls() {
    let upgrade = Upgrade {
        slot: 1,
        contracts: true,
        extended: true,
        services: true,
        ..Upgrade::default()
    };
    let spec = ChainSpec::new(genesis(), vec![upgrade]).unwrap();
    let mut server = Node::with_store(spec.clone(), Store::in_memory().unwrap()).unwrap();
    server.vote_with(validator(), [0; 32]).unwrap();

    // A job every minute
    let mut body = transfer(&account(0), 0, "1").body;
    body.gas_limit = 8_000_000;
    let mut input =
        keccak(b"schedule(address,bytes,uint96,uint32,uint64,uint32,uint32)")[..4].to_vec();
    let start = genesis().slot_time(5);
    for number in [0x77, 7 * 32, 0, 100_000, start, 60, 0, 0] {
        let mut word = [0; 32];
        word[24..].copy_from_slice(&u64::to_be_bytes(number));
        input.extend(word);
    }
    body.action = Action::Call {
        to: KISI_SCHEDULER,
        value: "1".parse().unwrap(),
        input,
    };
    server
        .submit(account(0).sign(body, true, &[0; 32]))
        .unwrap();
    for slot in 1..40 {
        server.tick(slot, true).unwrap();
    }
    let height = server.tip().height;
    assert_eq!(height, 5, "one block for every minute after the first one");

    let store = RecentStore::new(account(2).address(), 2);
    let mut browser = kisi_chain::Node::with_store(spec, store).unwrap();
    for height in 1..=height {
        let block = server.store().block(height).unwrap().unwrap();
        browser.import(&block, None).unwrap();
        let automatic = server.automatic(height).unwrap();
        assert_eq!(automatic.is_some(), height > 1);
        assert_eq!(browser.automatic(height).unwrap(), automatic);
        assert_eq!(
            browser.outcomes(&block).unwrap(),
            server.outcomes(&block).unwrap()
        );
    }
    assert_eq!(browser.tip(), server.tip());
    // Forgotten together with its block
    assert_eq!(browser.automatic(2).unwrap(), None);
}

/// The entries that the records of a browser's log add up to.
fn replay(disk: &BTreeMap<Vec<u8>, Vec<u8>>) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let mut entries = BTreeMap::new();
    for record in disk.values() {
        let changes: BTreeMap<Vec<u8>, Option<Vec<u8>>> = borsh::from_slice(&record[1..]).unwrap();
        for (key, value) in changes {
            match value {
                Some(value) => entries.insert(key, value),
                None => entries.remove(&key),
            };
        }
    }
    entries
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
        let store = RecentStore::load(me, KEPT, disk.clone()).unwrap();
        let mut browser = kisi_chain::Node::with_store(spec(), store).unwrap();
        assert_eq!(browser.tip().height, height - 1);
        let block = server.store().block(height).unwrap().unwrap();
        browser.import(&block, None).unwrap();
        browser.store_mut().prune_state(height).unwrap();
        browser.store_mut().take_writes().unwrap().apply(&mut disk);
        assert_eq!(browser.store_mut().take_writes(), None);
    }
    let store = RecentStore::load(me, KEPT, disk.clone()).unwrap();
    let browser = kisi_chain::Node::with_store(spec(), store).unwrap();
    assert_eq!(browser.tip(), server.tip());
    assert_eq!(browser.store().first_block().unwrap(), 33);
    assert_eq!(browser.account(me).unwrap(), server.account(me).unwrap());
    // Remembers every transaction of its user, long after the block is gone
    let own = browser.store().own_transactions().unwrap();
    let heights: Vec<u64> = own.iter().map(|tx| tx.height).collect();
    assert_eq!(heights, (1..=40).rev().collect::<Vec<_>>());
    // Blocks, transactions and the tree nodes and values of a single version
    let mut entries = replay(&disk);
    assert!(entries.len() < 80, "{} entries", entries.len());

    // Another network or damaged data must not go unnoticed
    let mut other = genesis();
    other.start_time += 1;
    let other = ChainSpec::new(other, vec![]).unwrap();
    let load = |disk| RecentStore::load(me, KEPT, disk).unwrap();
    assert!(kisi_chain::Node::with_store(other, load(disk)).is_err());
    entries.retain(|key, _| key[0] != 2);
    assert!(kisi_chain::Node::with_store(spec(), load(entries)).is_err());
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

    let mut browser = kisi_chain::Node::with_store(spec(), store).unwrap();
    server.submit(txs[0].clone()).unwrap();
    server.submit(txs[1].clone()).unwrap();
    let block = produce(&mut server, 1).unwrap();
    browser.import(&block, None).unwrap();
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
    let (mut parent, update) = kisi_core::ledger::genesis_block(node.spec(), &store).unwrap();
    store.append_genesis(&parent, update).unwrap();
    for block in &blocks {
        let update = verify_block(node.spec(), &parent, &store, block).unwrap();
        store.append(block, None, update).unwrap();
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

    let mut pruned = Node::with_store(spec(), store).unwrap();
    pruned.vote_with(validator(), [0; 32]).unwrap();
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
fn no_block_without_transactions_or_by_a_stranger() {
    let mut node = node();
    assert!(produce(&mut node, 1).is_none());
    node.submit(transfer(&account(0), 0, "1")).unwrap();
    node.vote_with(SecretKey::ml_dsa_44(&[1; 32]), [0; 32])
        .unwrap();
    assert!(!node.is_validator());
    assert!(produce(&mut node, 2).is_none());
    assert_eq!(node.waiting(), 1);
    node.vote_with(validator(), [0; 32]).unwrap();
    assert!(produce(&mut node, 2).is_some());
}

/// One of four validators, which can vote but not decide.
fn one_of_four(path: &Path) -> Node {
    let keys = (0..4).map(|i| SecretKey::ml_dsa_44(&[0xaa + i; 32]).public_key());
    let mut genesis = genesis();
    genesis.validators = keys.collect();
    open(genesis, path).unwrap()
}

/// The disk has to know about a vote before anyone else does.
#[test]
fn a_validator_remembers_its_vote_after_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chain.sqlite");
    let mut node = one_of_four(&path);
    node.submit(transfer(&account(0), 0, "1")).unwrap();
    // Slot 4 belongs to validator 0
    assert!(produce(&mut node, 4).is_none());
    let first = node.round_block();
    assert!(first.is_some());
    drop(node);

    // The same slot, but other transactions. A second proposal or vote would be
    // proof of fraud
    let mut node = one_of_four(&path);
    node.submit(transfer(&account(1), 0, "1")).unwrap();
    assert!(produce(&mut node, 4).is_none());
    assert_eq!(node.round_block(), None);
    produce(&mut node, 8);
    assert!(node.round_block().is_some_and(|new| Some(new) != first));
}

/// Every sixteenth certificate proves all blocks before it.
#[test]
fn only_some_certificates_are_kept() {
    let mut node = node();
    grow(&mut node, 35);
    let kept = (0..=35).filter(|height| node.store().certificate(*height).unwrap().is_some());
    assert_eq!(kept.collect::<Vec<_>>(), [16, 32, 35]);
    let signers = (1..=35).map(|height| node.store().signers(height).unwrap());
    assert!(signers.into_iter().all(|signers| signers == Some(vec![0])));
    assert_eq!(node.certified_tip().unwrap().unwrap().0, *node.tip());
}

#[test]
fn a_genesis_file_keeps_the_hash() {
    let mut original = genesis();
    original.balances.sort();
    let json = genesis_file::to_json(&original).unwrap();
    assert_eq!(genesis_file::parse(&json).unwrap().hash(), original.hash());
    assert!(genesis_file::parse(&json.replace("gas_target", "gas_tarjet")).is_err());
    assert!(!json.contains("nonces"));

    original.nonces = vec![(account(0).address(), 3)];
    let json = genesis_file::to_json(&original).unwrap();
    assert_eq!(genesis_file::parse(&json).unwrap(), original);
}

#[test]
fn upgrades_are_read_from_a_file() {
    let key = genesis_file::key_to_text(&validator().public_key());
    let json = format!(
        r#"[
            {{"slot": 5, "validators": ["{key}"], "revised": true}},
            {{"slot": 9, "rules": {{
                "slot_seconds": 6, "max_block_len": 100000, "gas_limit": 30000000,
                "gas_target": 15000000, "gas_per_byte": 300,
                "min_base_fee": "0.000000001", "community_percent": 30
            }}}}
        ]"#
    );
    let expected = [
        Upgrade {
            slot: 5,
            rules: None,
            validators: Some(vec![validator().public_key()]),
            contracts: false,
            staking: None,
            extended: false,
            services: false,
            revised: true,
        },
        Upgrade {
            slot: 9,
            rules: Some(Rules::default()),
            validators: None,
            contracts: false,
            staking: None,
            extended: false,
            services: false,
            revised: false,
        },
    ];
    assert_eq!(genesis_file::parse_upgrades(&json).unwrap(), expected);
    assert_eq!(genesis_file::parse_upgrades("[]").unwrap(), []);
    // A typo must not silently leave out a rule
    assert!(genesis_file::parse_upgrades(&json.replace("rules", "rule")).is_err());
}
