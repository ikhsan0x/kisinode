//! Both storages have to keep exactly those parts of old states that somebody still
//! needs. Compares them with a model that keeps everything.

use std::collections::{BTreeMap, BTreeSet};

use kisi_chain::{ChainView, Node, RecentStore, Storage};
use kisi_core::{
    Address, Amount, ChainSpec, Genesis, Rules, ValidatorSet,
    block::{Block, Header},
    crypto::{Hash, SecretKey, sha3_256},
    ledger::BlockResult,
    randomness::Random,
    state::{Entry, StateStore, StateUpdate},
};
use kisi_net::Chain;
use kisinode::Store;

const KEYS: u8 = 12;
/// How many states stay available in this test.
const KEPT_STATES: u64 = 5;

type State = BTreeMap<Hash, Vec<u8>>;

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 += 1;
        let hash = sha3_256(&[b"store", &self.0.to_le_bytes()]);
        u64::from_le_bytes(*hash.first_chunk().unwrap()) % sides
    }
}

fn key(number: u8) -> Hash {
    // Neighbours, or values of one key could be mistaken for those of the next
    let mut key = [0xff; 32];
    key[31] = 0xf8 + number % 8;
    key[0] = number / 8;
    key
}

fn header(height: u64) -> Header {
    Header {
        version: 1,
        height,
        slot: height,
        parent: [0; 32],
        state_root: [0; 32],
        transactions_root: [0; 32],
        witness_root: [0; 32],
        results_root: [0; 32],
        validators_root: [0; 32],
        proposer: Address::from_bytes([0; 20]),
        gas_used: 0,
        base_fee: Amount::ZERO,
        random: Random::default(),
    }
}

fn update(version: u64, values: Vec<(Hash, Option<Vec<u8>>)>) -> StateUpdate {
    StateUpdate {
        version,
        root: [0; 32],
        nodes: Vec::new(),
        values,
        stale_nodes: Vec::new(),
    }
}

fn append(store: &mut impl Storage, update: StateUpdate) {
    append_and_prune(store, update, None);
}

fn append_and_prune(store: &mut impl Storage, update: StateUpdate, oldest: Option<u64>) {
    let block = Block {
        header: header(update.version),
        transactions: Vec::new(),
    };
    let result = BlockResult {
        update,
        outcomes: Vec::new(),
        automatic: None,
        elected: None,
        accounts: Vec::new(),
    };
    store
        .append_and_prune(&block, None, result, oldest)
        .unwrap();
}

fn all_entries(store: &impl Storage, height: u64) -> Vec<Entry> {
    store.entries(height, &[0; 32], &[0xff; 32]).unwrap()
}

fn assert_state(store: &impl Storage, height: u64, expected: &State, what: &str) {
    let expected_entries: Vec<Entry> = expected.clone().into_iter().collect();
    assert_eq!(
        all_entries(store, height),
        expected_entries,
        "{what}, block {height}"
    );
    for key in (0..KEYS).map(key) {
        let value = store.value(&key, height).unwrap();
        assert_eq!(value.as_ref(), expected.get(&key), "{what}, block {height}");
    }
    let (first, last) = (key(3), key(9));
    let some = store.entries(height, &first, &last).unwrap();
    let range = expected.range::<Hash, _>(&first..=&last);
    let range: Vec<Entry> = range.map(|(key, value)| (*key, value.clone())).collect();
    assert_eq!(some, range, "{what}, a part of block {height}");
}

/// Lives through a random history. `count` returns how many values are stored.
fn check<S: Storage>(store: &mut S, count: impl Fn(&mut S) -> usize, seed: u64) {
    let mut dice = Dice(seed * 1_000_000);
    let what = format!("seed {seed}");
    let mut state = State::new();
    let mut states: Vec<State> = Vec::new();
    let change = |dice: &mut Dice, state: &mut State| {
        let mut changes = BTreeMap::new();
        for _ in 0..dice.roll(5) {
            let key = key(dice.roll(KEYS.into()) as u8);
            let value = (dice.roll(5) > 1).then(|| vec![dice.roll(256) as u8; 3]);
            match &value {
                Some(value) => state.insert(key, value.clone()),
                None => state.remove(&key),
            };
            changes.insert(key, value);
        }
        changes.into_iter().collect::<Vec<_>>()
    };
    let changes = change(&mut dice, &mut state);
    store
        .append_genesis(&header(0), update(0, changes))
        .unwrap();
    states.push(state.clone());
    let mut snapshots: Vec<u64> = Vec::new();
    for height in 1..120u64 {
        let changes = change(&mut dice, &mut state);
        let oldest = height.saturating_sub(KEPT_STATES);
        // Sometimes several blocks at once
        let prunes = height > KEPT_STATES && dice.roll(3) > 0;
        // Together with the block or on its own
        let together = dice.roll(2) == 0;
        let with_the_block = (prunes && together).then_some(oldest);
        append_and_prune(store, update(height, changes), with_the_block);
        states.push(state.clone());
        if dice.roll(4) == 0 {
            // Not always the newest one, as after an update of the program
            let snapshot = height - dice.roll(KEPT_STATES.min(height));
            if !snapshots.contains(&snapshot) && snapshots.last().is_none_or(|s| *s < snapshot) {
                store.keep_snapshot(snapshot).unwrap();
                snapshots.push(snapshot);
                let old = snapshots.len().saturating_sub(S::KEPT_SNAPSHOTS);
                snapshots.drain(..old);
            }
        }
        if prunes && !together {
            store.prune_state(oldest).unwrap();
        }
        assert_eq!(store.snapshots().unwrap(), snapshots, "{what}");
        for height in snapshots.iter().copied().chain(oldest..=height) {
            assert_state(store, height, &states[height as usize], &what);
        }
    }
    // Nothing stays behind once the snapshots are gone
    let mut height = 120;
    while snapshots.first().is_some_and(|first| *first < 120) || height < 130 {
        append(store, update(height, Vec::new()));
        store.keep_snapshot(height).unwrap();
        snapshots.push(height);
        let old = snapshots.len().saturating_sub(S::KEPT_SNAPSHOTS);
        snapshots.drain(..old);
        store.prune_state(height).unwrap();
        height += 1;
    }
    assert_state(store, height - 1, &state, &what);
    assert_eq!(
        count(store),
        state.len(),
        "{what}: something was left behind"
    );

    // Starting over from somewhere else forgets all of it
    let other: State = (0..KEYS).step_by(2).map(|i| (key(i), vec![i])).collect();
    let values = other.iter().map(|(key, value)| (*key, Some(value.clone())));
    let base = height + 1_000;
    let validators = ValidatorSet::elected(Vec::new(), [7; 32]);
    let new = update(base, values.collect());
    store
        .restore(&header(0), &header(base), &validators, new)
        .unwrap();
    assert_eq!(count(store), other.len());
    assert_state(store, base, &other, "restored");
    assert_eq!(store.tip().unwrap(), Some(header(base)));
    assert_eq!(store.header(0).unwrap(), Some(header(0)));
    assert_eq!(store.header(base).unwrap(), Some(header(base)));
    assert_eq!(store.header(5).unwrap(), None);
    assert_eq!(store.first_block().unwrap(), base + 1);
    assert_eq!(store.block(base).unwrap(), None);
    assert_eq!(
        store.electorate(&validators.root()).unwrap(),
        Some(Vec::new())
    );
    assert!(store.snapshots().unwrap().is_empty());
    append(store, update(base + 1, vec![(key(0), None)]));
    assert_eq!(store.first_block().unwrap(), base + 1);
    assert_eq!(
        store.block(base + 1).unwrap().unwrap().header,
        header(base + 1)
    );
    store.prune_state(base + 1).unwrap();
    assert_eq!(count(store), other.len() - 1);
}

#[test]
fn servers_keep_what_snapshots_need() {
    for seed in 0..12 {
        let mut store = Store::in_memory().unwrap();
        check(
            &mut store,
            |store| store.state_size().unwrap().1 as usize,
            seed,
        );
    }
}

#[test]
fn browsers_keep_what_snapshots_need() {
    for seed in 0..40 {
        let disk = std::cell::RefCell::new(BTreeMap::new());
        let mut store = RecentStore::new(Address::from_bytes([1; 20]), 1_000);
        // Counts what is on the disk, which has to agree with the memory
        let count = |store: &mut RecentStore| {
            let mut disk = disk.borrow_mut();
            if let Some(writes) = store.take_writes() {
                writes.apply(&mut disk);
            }
            const VALUES: u8 = 3;
            let mut values = BTreeSet::new();
            for record in disk.values() {
                let changes: BTreeMap<Vec<u8>, Option<Vec<u8>>> =
                    borsh::from_slice(&record[1..]).unwrap();
                for (key, value) in changes {
                    if key[0] != VALUES {
                        continue;
                    }
                    match value {
                        Some(_) => values.insert(key),
                        None => values.remove(&key),
                    };
                }
            }
            values.len()
        };
        check(&mut store, count, seed);
    }
}

#[test]
fn a_reader_sees_one_moment() {
    assert!(Store::in_memory().unwrap().reader().unwrap().is_none());
    let folder = tempfile::tempdir().unwrap();
    let mut store = Store::open(&folder.path().join("chain.sqlite")).unwrap();
    let value = |number: u8| vec![(key(0), Some(vec![number]))];
    store
        .append_genesis(&header(0), update(0, value(0)))
        .unwrap();
    append(&mut store, update(1, value(1)));
    let reader = store.reader().unwrap().unwrap();
    // The writer neither waits for the reader nor changes what it sees
    for height in 2..50 {
        append_and_prune(&mut store, update(height, value(2)), Some(height));
    }
    assert_eq!(reader.tip().unwrap(), Some(header(1)));
    assert_eq!(reader.value(&key(0), 1).unwrap(), Some(vec![1]));
    assert_eq!(reader.value(&key(0), 0).unwrap(), Some(vec![0]));
    assert_eq!(store.value(&key(0), 1).unwrap(), None);
    let later = store.reader().unwrap().unwrap();
    assert_eq!(later.tip().unwrap(), Some(header(49)));
}

/// Nobody else may stop a node by asking for something that is damaged.
#[test]
fn a_damaged_snapshot_is_not_offered() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chain.sqlite");
    let genesis = Genesis {
        chain_id: 1,
        start_time: 1_800_000_000,
        rules: Rules::default(),
        community_pool: Address::from_bytes([9; 20]),
        validators: vec![SecretKey::ml_dsa_44(&[1; 32]).public_key()],
        balances: (1..60)
            .map(|i| (Address::from_bytes([i; 20]), Amount::ONE_KISI))
            .collect(),
        nonces: Vec::new(),
    };
    let spec = ChainSpec::new(genesis, Vec::new()).unwrap();
    let mut node = Node::with_store(spec.clone(), Store::open(&path).unwrap()).unwrap();
    let id = node.tip().id();
    node.store_mut().keep_snapshot(0).unwrap();
    let (_, outline) = ChainView::at(&mut node, 0).snapshot(&id).unwrap().unwrap();
    let part = ChainView::at(&mut node, 0).snapshot_part(&id, 0).unwrap();
    assert!(outline.accepts(0, &part.unwrap()));
    assert_eq!(
        ChainView::at(&mut node, 0).snapshot(&[7; 32]).unwrap(),
        None
    );
    drop(node);

    let db = rusqlite::Connection::open(&path).unwrap();
    let delete = "DELETE FROM state_values WHERE key = (SELECT min(key) FROM state_values)";
    assert_eq!(db.execute(delete, []).unwrap(), 1);
    drop(db);
    let mut node = Node::with_store(spec, Store::open(&path).unwrap()).unwrap();
    let mut chain = ChainView::at(&mut node, 0);
    assert_eq!(chain.snapshot(&id).unwrap(), None);
    assert_eq!(chain.snapshot_part(&id, 0).unwrap(), None);
}

/// Others name heights, and a database holds no number above `i64::MAX`.
#[test]
fn a_height_that_no_database_can_hold_is_simply_absent() {
    let mut store = Store::in_memory().unwrap();
    append(&mut store, update(0, vec![(key(0), Some(vec![1]))]));
    append(&mut store, update(1, vec![]));
    for height in [i64::MAX as u64 + 1, u64::MAX] {
        assert!(store.header(height).unwrap().is_none());
        assert!(store.block(height).unwrap().is_none());
        assert!(store.certificate(height).unwrap().is_none());
        assert!(store.signers(height).unwrap().is_none());
        assert!(store.outcomes(height).unwrap().is_none());
        assert!(store.automatic(height).unwrap().is_none());
        assert_eq!(all_entries(&store, height), []);
        assert!(store.touched_accounts(height).unwrap().is_empty());
        assert!(store.transaction_ids(height).unwrap().is_empty());
        let logs = store.transactions_with_logs(height..=height, &[], &[], 10);
        assert_eq!(logs.unwrap(), []);
    }
}
