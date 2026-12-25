//! Copies of the whole state, cut into parts that can be checked one by one.
//!
//! The state root is the hash of a binary tree over the bits of all keys. A part of it
//! holds all entries whose keys start with the same bits. An [`Outline`] names the hash
//! of every part, and together they give the state root. So whoever knows the root can
//! tell at once whether a part is right, no matter who has sent it.

use std::collections::BTreeMap;

use anyhow::Result;
use borsh::{BorshDeserialize, BorshSerialize};
use jmt::proof::{INTERNAL_DOMAIN_SEPARATOR, LEAF_DOMAIN_SEPARATOR};

use super::{MemoryStore, StateUpdate, tree::commit};
use crate::crypto::{Hash, sha3_256};

/// Hash of a key and its value.
pub type Entry = (Hash, Vec<u8>);

/// What `jmt` takes as the hash of a tree without entries.
const NOTHING: Hash = *b"SPARSE_MERKLE_PLACEHOLDER_HASH__";
/// An outline of 2^11 parts still fits into one message.
const MAX_BITS: u32 = 11;
/// Size of a part, unless a single entry is larger.
const MAX_PART_LEN: usize = 100_000;
/// Length of an encoded entry without its value.
const ENTRY_OVERHEAD: usize = 32 + 4;

/// All entries whose keys start with the same bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Subtree {
    Empty,
    /// A single entry, which counts as if it was further up in the tree. Names the key
    /// and the hash of the value. With only the hash of both, somebody could claim that
    /// a whole branch is a single entry.
    Leaf {
        key: Hash,
        value: Hash,
    },
    Branch(Hash),
}

impl Subtree {
    /// `leaves` have to be sorted, without repetition, and have the first `depth` bits
    /// in common.
    fn new(leaves: &[(Hash, Hash)], depth: usize) -> Self {
        match *leaves {
            [] => Self::Empty,
            [(key, value)] => Self::Leaf { key, value },
            _ => {
                let middle = leaves.partition_point(|(key, _)| !bit(key, depth));
                let (left, right) = leaves.split_at(middle);
                Self::join(Self::new(left, depth + 1), Self::new(right, depth + 1))
            }
        }
    }

    fn join(left: Self, right: Self) -> Self {
        match (left, right) {
            (Self::Empty, Self::Empty) => Self::Empty,
            (leaf @ Self::Leaf { .. }, Self::Empty) | (Self::Empty, leaf @ Self::Leaf { .. }) => {
                leaf
            }
            _ => Self::Branch(sha3_256(&[
                INTERNAL_DOMAIN_SEPARATOR,
                &left.hash(),
                &right.hash(),
            ])),
        }
    }

    fn hash(&self) -> Hash {
        match self {
            Self::Empty => NOTHING,
            Self::Leaf { key, value } => sha3_256(&[LEAF_DOMAIN_SEPARATOR, key, value]),
            Self::Branch(hash) => *hash,
        }
    }
}

fn bit(key: &Hash, number: usize) -> bool {
    key[number / 8] & (0x80 >> (number % 8)) != 0
}

fn hash_values(entries: &[Entry]) -> Vec<(Hash, Hash)> {
    let hashes = entries
        .iter()
        .map(|(key, value)| (*key, sha3_256(&[value])));
    hashes.collect()
}

/// The hashes of all parts of a state, in the order of their keys.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Outline {
    parts: Vec<Subtree>,
}

impl Outline {
    /// Cuts a state into as few parts as possible. `entries` returns those between two
    /// keys, both included, sorted.
    pub fn new(mut entries: impl FnMut(&Hash, &Hash) -> Result<Vec<Entry>>) -> Result<Self> {
        let mut parts = Vec::new();
        for number in 0..1 << MAX_BITS {
            let (first, last) = range(number, MAX_BITS);
            let entries = entries(&first, &last)?;
            let len = entries
                .iter()
                .map(|(_, value)| ENTRY_OVERHEAD + value.len());
            let subtree = Subtree::new(&hash_values(&entries), MAX_BITS as usize);
            parts.push((len.sum::<usize>(), subtree));
        }
        while parts.len() > 1 {
            let (pairs, _) = parts.as_chunks();
            let joined = pairs.iter().map(|[left, right]| {
                let subtree = Subtree::join(left.1, right.1);
                (left.0 + right.0, subtree)
            });
            let joined: Vec<(usize, Subtree)> = joined.collect();
            if joined.iter().any(|(len, _)| *len > MAX_PART_LEN) {
                break;
            }
            parts = joined;
        }
        let parts = parts.into_iter().map(|(_, subtree)| subtree).collect();
        Ok(Self { parts })
    }

    pub fn len(&self) -> u32 {
        self.parts.len() as u32
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    fn bits(&self) -> u32 {
        self.parts.len().trailing_zeros()
    }

    /// The state root that these parts give. `None` if they cannot be the parts of any
    /// state.
    pub fn root(&self) -> Option<Hash> {
        let bits = self.bits();
        if !self.parts.len().is_power_of_two() || bits > MAX_BITS {
            return None;
        }
        let mut numbers = (0..).zip(&self.parts);
        let in_place = numbers.all(|(number, part)| {
            let (first, last) = range(number, bits);
            !matches!(part, Subtree::Leaf { key, .. } if !(first..=last).contains(key))
        });
        let mut parts = self.parts.clone();
        while parts.len() > 1 {
            let (pairs, _) = parts.as_chunks();
            parts = pairs.iter().map(|[l, r]| Subtree::join(*l, *r)).collect();
        }
        in_place.then(|| parts[0].hash())
    }

    /// First and last key that a part can have. `None` if there is no such part.
    pub fn range(&self, number: u32) -> Option<(Hash, Hash)> {
        (number < self.len()).then(|| range(number, self.bits()))
    }

    /// Whether these are exactly the entries of a part. The outline itself has to be
    /// right, see [`Outline::root`].
    pub fn accepts(&self, number: u32, entries: &[Entry]) -> bool {
        let Some((first, last)) = self.range(number) else {
            return false;
        };
        let sorted = entries.windows(2).all(|two| two[0].0 < two[1].0);
        let mut ends = entries.first().into_iter().chain(entries.last());
        let inside = ends.all(|(key, _)| (first..=last).contains(key));
        sorted && inside && {
            let part = Subtree::new(&hash_values(entries), self.bits() as usize);
            part.hash() == self.parts[number as usize].hash()
        }
    }
}

/// First and last key that starts with these bits.
fn range(number: u32, bits: u32) -> (Hash, Hash) {
    // Pushes the bits to the front, without shifting by the whole width
    let start = (u64::from(number) << (32 - bits)) as u32;
    let rest = ((1u64 << (32 - bits)) - 1) as u32;
    let (mut first, mut last) = ([0; 32], [0xff; 32]);
    first[..4].copy_from_slice(&start.to_be_bytes());
    last[..4].copy_from_slice(&(start | rest).to_be_bytes());
    (first, last)
}

/// Builds the tree of the state after block `height` from all of its entries, for a
/// storage that is empty. The caller has to compare its root.
pub fn rebuild(height: u64, entries: BTreeMap<Hash, Vec<u8>>) -> Result<StateUpdate> {
    let changes = entries.into_iter().map(|(key, value)| (key, Some(value)));
    commit(&MemoryStore::default(), changes.collect(), height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::StateStore;

    /// Pseudorandom, the same in every run.
    fn random(seed: u32) -> Hash {
        sha3_256(&[b"snapshot", &seed.to_le_bytes()])
    }

    /// A state with a history: entries are added, changed and deleted.
    struct History {
        store: MemoryStore,
        entries: BTreeMap<Hash, Vec<u8>>,
        update: StateUpdate,
    }

    fn history(blocks: u32, keys: u32, seed: u32, key: impl Fn(u32) -> Hash) -> History {
        let mut store = MemoryStore::default();
        let mut entries = BTreeMap::new();
        let mut update = None;
        for block in 0..blocks {
            let mut changes = BTreeMap::new();
            for i in 0..1 + keys / 4 {
                let dice = random(seed + block * 1_000 + i);
                let key = key(u32::from_le_bytes(*dice.first_chunk().unwrap()) % keys);
                let value = (!dice[4].is_multiple_of(3))
                    .then(|| dice[5..5 + usize::from(dice[6] % 20)].to_vec());
                match &value {
                    Some(value) => entries.insert(key, value.clone()),
                    None => entries.remove(&key),
                };
                changes.insert(key, value);
            }
            let next = commit(&store, changes, u64::from(block)).unwrap();
            store.write(next.clone());
            update = Some(next);
        }
        let update = update.expect("there is at least one block");
        History {
            store,
            entries,
            update,
        }
    }

    fn outline(entries: &BTreeMap<Hash, Vec<u8>>) -> Outline {
        Outline::new(|first, last| {
            let range = entries.range::<Hash, _>(first..=last);
            Ok(range.map(|(key, value)| (*key, value.clone())).collect())
        })
        .unwrap()
    }

    fn part(outline: &Outline, number: u32, entries: &BTreeMap<Hash, Vec<u8>>) -> Vec<Entry> {
        let (first, last) = outline.range(number).unwrap();
        let range = entries.range(first..=last);
        range.map(|(key, value)| (*key, value.clone())).collect()
    }

    /// Keys that share many of their first bits, which hashes hardly ever do.
    fn crowded(number: u32) -> Hash {
        let mut key = [0xff; 32];
        key[number as usize % 32] ^= 1 << (number % 8);
        key
    }

    #[test]
    fn gives_the_same_root_as_a_tree_that_has_grown() {
        for seed in 0..60 {
            let keys = 1 + seed * 7 % 90;
            let kinds: [fn(u32) -> Hash; 2] = [random, crowded];
            for (kind, key) in kinds.into_iter().enumerate() {
                let history = history(1 + seed % 12, keys, seed * 100_000, key);
                let what = format!("seed {seed}, kind {kind}");
                assert_eq!(
                    outline(&history.entries).root(),
                    Some(history.update.root),
                    "{what}"
                );
                let height = history.update.version + 5;
                let rebuilt = rebuild(height, history.entries.clone()).unwrap();
                assert_eq!(rebuilt.root, history.update.root, "{what}");
                assert_eq!(rebuilt.version, height);
            }
        }
    }

    #[test]
    fn a_rebuilt_state_goes_on_like_the_original() {
        for seed in 0..20 {
            let mut old = history(8, 40, seed * 100_000, random);
            let mut new = MemoryStore::default();
            let height = old.update.version;
            new.write(rebuild(height, old.entries.clone()).unwrap());
            for block in 1..6 {
                let changes: BTreeMap<_, _> = (0..12)
                    .map(|i| {
                        let dice = random(seed * 777 + block * 50 + i);
                        let key = random(u32::from(dice[0]) % 40);
                        (
                            key,
                            (!dice[1].is_multiple_of(2)).then(|| dice[2..9].to_vec()),
                        )
                    })
                    .collect();
                let version = height + u64::from(block);
                let ours = commit(&new, changes.clone(), version).unwrap();
                let theirs = commit(&old.store, changes, version).unwrap();
                assert_eq!(ours.root, theirs.root);
                new.write(ours);
                old.store.write(theirs);
            }
            let last = height + 5;
            for key in (0..40).map(random) {
                assert_eq!(
                    new.value(&key, last).unwrap(),
                    old.store.value(&key, last).unwrap()
                );
            }
        }
    }

    #[test]
    fn parts_are_accepted_only_as_they_are() {
        // Large values, so that there are several parts
        let entries: BTreeMap<_, _> = (0..300)
            .map(|i| (random(i), vec![i as u8; 3_000]))
            .collect();
        let outline = outline(&entries);
        assert_eq!(outline.len(), 16);
        assert_eq!(
            outline.root(),
            Some(rebuild(9, entries.clone()).unwrap().root)
        );
        let mut seen = 0;
        for number in 0..outline.len() {
            let part = part(&outline, number, &entries);
            seen += part.len();
            assert!(outline.accepts(number, &part));
            assert!(!outline.accepts((number + 1) % 16, &part));
            for i in 0..part.len() {
                let mut wrong = part.clone();
                wrong[i].1[0] ^= 1;
                assert!(!outline.accepts(number, &wrong), "a changed value");
                wrong[i].1[0] ^= 1;
                wrong[i].0[31] ^= 1;
                assert!(!outline.accepts(number, &wrong), "a changed key");
                let mut fewer = part.clone();
                fewer.remove(i);
                assert!(!outline.accepts(number, &fewer), "a missing entry");
                let mut twice = part.clone();
                twice.insert(i, part[i].clone());
                assert!(!outline.accepts(number, &twice), "a repeated entry");
            }
            let mut more = part.clone();
            more.push((outline.range(number).unwrap().1, vec![1]));
            assert!(!outline.accepts(number, &more), "an added entry");
        }
        assert_eq!(seen, entries.len());
        assert!(!outline.accepts(16, &[]));
    }

    #[test]
    fn nobody_can_hide_entries_behind_a_false_outline() {
        let entries: BTreeMap<_, _> = (0..300).map(|i| (random(i), vec![0; 3_000])).collect();
        let honest = outline(&entries);
        let root = honest.root().unwrap();
        // The whole state as one branch is true, and has to be delivered at once
        let whole = Outline {
            parts: vec![Subtree::Branch(root)],
        };
        assert_eq!(whole.root(), Some(root));
        assert!(whole.accepts(0, &part(&whole, 0, &entries)));
        assert!(!whole.accepts(0, &[]));
        // The root cannot be the hash of a single entry
        for number in 0..2 {
            let mut parts = vec![Subtree::Empty; 2];
            parts[number] = Subtree::Branch(root);
            assert_ne!(Outline { parts }.root(), Some(root));
        }
        // An entry in the wrong part
        let single: BTreeMap<_, _> = [(random(1), vec![7])].into();
        let Outline { parts } = outline(&single);
        let leaf = parts[0];
        let place = usize::from(bit(&random(1), 0));
        let mut parts = vec![Subtree::Empty; 2];
        parts[place] = leaf;
        assert_eq!(
            Outline {
                parts: parts.clone()
            }
            .root(),
            outline(&single).root()
        );
        parts.swap(0, 1);
        assert_eq!(Outline { parts }.root(), None);
        for parts in [
            vec![],
            vec![Subtree::Empty; 3],
            vec![Subtree::Empty; 1 << 12],
        ] {
            assert_eq!(Outline { parts }.root(), None);
        }
    }

    #[test]
    fn ranges_cover_every_key_once() {
        for bits in 0..=MAX_BITS {
            let mut expected = [0; 32];
            for number in 0..1u32 << bits {
                let (first, last) = range(number, bits);
                assert_eq!(first, expected);
                assert!(first < last);
                // One more than the last key
                expected = last;
                for byte in expected.iter_mut().rev() {
                    *byte = byte.wrapping_add(1);
                    if *byte != 0 {
                        break;
                    }
                }
            }
            assert_eq!(expected, [0; 32], "the last range ends with the last key");
        }
    }
}
