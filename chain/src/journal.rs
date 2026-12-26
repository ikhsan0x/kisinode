//! What a browser keeps on its disk: a log with one record per step, which packs
//! everything that the step has changed. Applying all records in the order of
//! their numbers gives back the store, and a later one wins. Writing one large
//! record takes a fraction of the time of writing each entry on its own.
//!
//! The log would grow forever. So once it is much larger than the store, a sweep
//! begins: every step also copies the next entries into the log, until all of
//! them are behind its start, and then everything before it goes. A crash loses
//! nothing, because nothing goes before the last copy is there, in the same
//! transaction. A deleted entry does not come back, because its copies are older
//! than the deletion, and a changed one keeps its newest value for the same reason.
//! The copies say where the sweep stands, so that it goes on after a restart. Or a
//! large store that is never open for long would never get to the end of one.

use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Bound,
};

use anyhow::{Context, Result, bail, ensure};
use borsh::{BorshDeserialize, BorshSerialize};

/// First byte of the key of a record. Entries that were written before there was
/// a log have keys that start with their table, which is a small number.
const RECORD: u8 = 0xff;
/// First byte of a record with the changes of a step.
const STEP: u8 = 1;
/// First byte of a record with copies of a sweep. Its start and the size of what
/// comes before follow, as two numbers of 8 bytes.
const COPIES: u8 = 2;

pub(crate) type Entries = BTreeMap<Vec<u8>, Vec<u8>>;

/// The key under which a record is stored.
pub fn record_key(number: u64) -> Vec<u8> {
    [&[RECORD][..], &number.to_be_bytes()].concat()
}

/// What to write to the disk, all of it in one transaction.
#[derive(Debug, PartialEq, Eq)]
pub struct Writes {
    /// Number and content of new records.
    pub records: Vec<(u64, Vec<u8>)>,
    /// Everything before the record with this number is useless now, also entries
    /// from before there was a log.
    pub forget_before: Option<u64>,
}

impl Writes {
    /// Does to a disk in memory what a browser does to its own.
    pub fn apply(self, disk: &mut BTreeMap<Vec<u8>, Vec<u8>>) {
        if let Some(number) = self.forget_before {
            *disk = disk.split_off(&record_key(number));
        }
        for (number, record) in self.records {
            disk.insert(record_key(number), record);
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Limits {
    /// Bytes that the log may have on top of twice the size of the store.
    pub slack: usize,
    /// Largest record, except for one that holds a single larger entry.
    pub record: usize,
    /// Fewest bytes that one step of a sweep copies.
    pub copied: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            slack: 8_000_000,
            record: 4_000_000,
            copied: 1_000_000,
        }
    }
}

/// A sweep that is under way.
struct Sweep {
    /// Records before this number go once it is done.
    start: u64,
    /// Their total size.
    older: usize,
    /// The last key that was copied.
    after: Option<Vec<u8>>,
}

#[derive(Default)]
pub(crate) struct Journal {
    pub limits: Limits,
    /// Number of the next record.
    next: u64,
    /// Total size of the records on the disk.
    logged: usize,
    /// Total size of the keys and values of the store.
    pub live: usize,
    sweep: Option<Sweep>,
    /// The disk has entries from before there was a log.
    moving: bool,
}

impl Journal {
    /// Reads what is on the disk, in the order of its keys.
    pub fn open(stored: impl IntoIterator<Item = (Vec<u8>, Vec<u8>)>) -> Result<(Entries, Self)> {
        let mut entries = Entries::new();
        let mut journal = Self::default();
        let mut first = None;
        for (key, value) in stored {
            if key.first() == Some(&RECORD) {
                let number = key[1..].try_into().context("the data is damaged")?;
                let number = u64::from_be_bytes(number);
                if let Some(sweep) = apply(&value, &mut entries)? {
                    journal.sweep = Some(sweep);
                }
                first.get_or_insert(number);
                journal.next = number.saturating_add(1);
                journal.logged += value.len();
            } else {
                entries.insert(key, value);
                journal.moving = true;
            }
        }
        // A sweep that is done has removed everything before its start
        journal
            .sweep
            .take_if(|sweep| first.is_none_or(|first| first >= sweep.start));
        journal.live = entries.iter().map(|(k, v)| k.len() + v.len()).sum();
        Ok((entries, journal))
    }

    /// Packs the entries with these keys, which have changed in one step. `None` if
    /// there is nothing to write.
    pub fn write(&mut self, changed: BTreeSet<Vec<u8>>, entries: &Entries) -> Option<Writes> {
        // Entries of an old version move into the log as a whole, at once
        if std::mem::take(&mut self.moving) {
            let first = self.next;
            self.sweep = None;
            self.logged = 0;
            let all = entries
                .iter()
                .map(|(k, v)| (k.as_slice(), Some(v.as_slice())));
            return Some(Writes {
                records: self.pack(&[STEP], all),
                forget_before: Some(first),
            });
        }
        if changed.is_empty() {
            return None;
        }
        let logged = self.logged;
        let changes = changed
            .iter()
            .map(|key| (key.as_slice(), entries.get(key).map(Vec::as_slice)));
        let mut records = self.pack(&[STEP], changes);
        let mut forget_before = None;
        if let Some(mut sweep) = self.sweep.take() {
            let least = self.limits.copied.max(2 * (self.logged - logged));
            let done = self.copy(&mut sweep, least, entries, &mut records);
            if done {
                forget_before = Some(sweep.start);
                self.logged = self.logged.saturating_sub(sweep.older);
            } else {
                self.sweep = Some(sweep);
            }
        } else if self.logged > 2 * self.live + self.limits.slack {
            self.sweep = Some(Sweep {
                start: self.next,
                older: self.logged,
                after: None,
            });
        }
        Some(Writes {
            records,
            forget_before,
        })
    }

    /// Adds records with the next entries of a sweep, of at least this size.
    /// Returns whether these were the last ones.
    fn copy(
        &mut self,
        sweep: &mut Sweep,
        least: usize,
        entries: &Entries,
        records: &mut Vec<(u64, Vec<u8>)>,
    ) -> bool {
        let from = match &sweep.after {
            Some(key) => Bound::Excluded(key.as_slice()),
            None => Bound::Unbounded,
        };
        let mut rest = entries.range::<[u8], _>((from, Bound::Unbounded));
        let mut part = Vec::new();
        let mut size = 0;
        while size < least
            && let Some((key, value)) = rest.next()
        {
            size += key.len() + value.len();
            part.push((key.as_slice(), Some(value.as_slice())));
        }
        let done = rest.next().is_none();
        if !done {
            sweep.after = part.last().map(|(key, _)| key.to_vec());
        }
        let head = [
            &[COPIES][..],
            &sweep.start.to_le_bytes(),
            &(sweep.older as u64).to_le_bytes(),
        ];
        records.extend(self.pack(&head.concat(), part.into_iter()));
        done
    }

    /// Makes records out of changes and numbers them. A record is its head and
    /// then the borsh encoding of a map from keys to values, or `None` where one
    /// is deleted.
    fn pack<'a>(
        &mut self,
        head: &[u8],
        changes: impl Iterator<Item = (&'a [u8], Option<&'a [u8]>)>,
    ) -> Vec<(u64, Vec<u8>)> {
        // The number of changes is only known at the end
        let empty = [head, &[0; 4]].concat();
        let mut records = Vec::new();
        let (mut record, mut count) = (empty.clone(), 0u32);
        let mut finish = |record: &mut Vec<u8>, count: u32| {
            record[head.len()..empty.len()].copy_from_slice(&count.to_le_bytes());
            self.logged += record.len();
            records.push((self.next, std::mem::replace(record, empty.clone())));
            self.next += 1;
        };
        for (key, value) in changes {
            let size = 9 + key.len() + value.map_or(0, <[u8]>::len);
            if count > 0 && record.len() + size > self.limits.record {
                finish(&mut record, count);
                count = 0;
            }
            let written = key
                .serialize(&mut record)
                .and_then(|()| value.serialize(&mut record));
            written.expect("writing to a Vec cannot fail");
            count += 1;
        }
        if count > 0 {
            finish(&mut record, count);
        }
        records
    }
}

/// Applies a record to the entries. For copies, returns where their sweep stands.
fn apply(record: &[u8], entries: &mut Entries) -> Result<Option<Sweep>> {
    let (kind, mut rest) = record.split_first().context("the data is damaged")?;
    let mut sweep = match *kind {
        STEP => None,
        COPIES => Some(Sweep {
            start: read(&mut rest)?,
            older: usize::try_from(read::<u64>(&mut rest)?).context("the data is damaged")?,
            after: None,
        }),
        _ => bail!("the data is damaged"),
    };
    let count = read::<u32>(&mut rest)?;
    for _ in 0..count {
        let key = read::<Vec<u8>>(&mut rest)?;
        if let Some(sweep) = &mut sweep {
            sweep.after = Some(key.clone());
        }
        match read::<Option<Vec<u8>>>(&mut rest)? {
            Some(value) => entries.insert(key, value),
            None => entries.remove(&key),
        };
    }
    ensure!(rest.is_empty(), "the data is damaged");
    Ok(sweep)
}

fn read<T: BorshDeserialize>(bytes: &mut &[u8]) -> Result<T> {
    T::deserialize(bytes).context("the data is damaged")
}

#[cfg(test)]
mod tests {
    use borsh::BorshDeserialize;
    use kisi_core::{Address, ValidatorSet, block::Header, crypto::SecretKey, state::StateUpdate};

    use super::*;
    use crate::{RecentStore, Storage};

    type Disk = BTreeMap<Vec<u8>, Vec<u8>>;

    /// Small enough for sweeps and several records within a few steps.
    const SMALL: Limits = Limits {
        slack: 2_000,
        record: 300,
        copied: 200,
    };

    fn load(disk: &Disk) -> Result<RecentStore> {
        let me = Address::from_bytes([1; 20]);
        let mut store = RecentStore::load(me, 10, disk.clone())?;
        store.journal.limits = SMALL;
        Ok(store)
    }

    /// A dice with a seed, so that a failure can be repeated.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, below: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (self.0 >> 33) % below
        }

        /// Few enough different ones, so that they are often changed again.
        fn key(&mut self) -> Vec<u8> {
            vec![self.roll(14) as u8, self.roll(12) as u8]
        }

        fn value(&mut self) -> Vec<u8> {
            vec![self.roll(256) as u8; self.roll(60) as usize]
        }
    }

    fn restore(store: &mut RecentStore, dice: &mut Dice) {
        let header = Header::deserialize(&mut &[0; 512][..]).unwrap();
        let keys = vec![SecretKey::ml_dsa_44(&[1; 32]).public_key()];
        let state = StateUpdate {
            version: dice.roll(100),
            root: [0; 32],
            nodes: vec![(dice.key(), dice.value())],
            values: vec![([2; 32], Some(dice.value()))],
            stale_nodes: Vec::new(),
        };
        let electorate = ValidatorSet::from(keys);
        store.restore(&header, &header, &electorate, state).unwrap();
    }

    #[test]
    fn the_log_gives_back_the_store_at_any_point() {
        let (mut sweeps, mut crashes_while_sweeping, mut restores) = (0, 0, 0);
        for seed in 0..60 {
            let mut dice = Dice(seed);
            let mut disk = Disk::new();
            let mut store = load(&disk).unwrap();
            for step in 0..300 {
                if dice.roll(100) == 0 {
                    restore(&mut store, &mut dice);
                    restores += 1;
                }
                // Now and then nearly nothing is left to copy
                let deletes = if step % 100 < 80 { 3 } else { 9 };
                for _ in 0..dice.roll(8) {
                    let key = dice.key();
                    if dice.roll(10) < deletes {
                        store.delete(key);
                    } else {
                        store.put(key, dice.value());
                    }
                }
                if let Some(writes) = store.take_writes() {
                    assert!(writes.records.iter().all(|(_, r)| r.len() <= SMALL.record));
                    sweeps += u32::from(writes.forget_before.is_some());
                    writes.apply(&mut disk);
                }
                assert_eq!(store.take_writes(), None);
                let mut reloaded = load(&disk).unwrap();
                assert!(
                    reloaded.entries == store.entries,
                    "seed {seed}, step {step}"
                );
                assert_eq!(reloaded.journal.live, store.journal.live);
                assert_eq!(reloaded.journal.logged, store.journal.logged);
                assert_eq!(reloaded.take_writes(), None);
                let most = 4 * store.journal.live + 4 * SMALL.slack;
                assert!(store.journal.logged < most, "{}", store.journal.logged);
                // The tab closes, and everything that was not written is lost
                if dice.roll(20) == 0 {
                    crashes_while_sweeping += u32::from(store.journal.sweep.is_some());
                    store = reloaded;
                }
            }
        }
        assert!(sweeps > 100, "{sweeps}");
        assert!(crashes_while_sweeping > 20, "{crashes_while_sweeping}");
        assert!(restores > 20, "{restores}");
    }

    #[test]
    fn entries_of_an_old_version_move_into_the_log() {
        let mut dice = Dice(1);
        let old: Disk = (0..100).map(|_| (dice.key(), dice.value())).collect();
        let mut disk = old.clone();
        let mut store = load(&disk).unwrap();
        assert!(store.entries == old);
        let writes = store.take_writes().unwrap();
        assert!(writes.records.len() > 1);
        writes.apply(&mut disk);
        assert!(disk.keys().all(|key| key[0] == RECORD));
        assert!(load(&disk).unwrap().entries == old);
        assert_eq!(store.take_writes(), None);
    }

    #[test]
    fn a_damaged_record_is_an_error() {
        let mut store = load(&Disk::new()).unwrap();
        store.put(vec![1, 2], vec![3; 10]);
        store.delete(vec![1, 2]);
        store.put(vec![1, 3], vec![3; 10]);
        let record = store.take_writes().unwrap().records.remove(0).1;
        let damaged =
            |key: Vec<u8>, record: Vec<u8>| load(&Disk::from([(key, record)])).err().is_some();
        assert!(!damaged(record_key(0), record.clone()));
        for len in 0..record.len() {
            assert!(damaged(record_key(0), record[..len].to_vec()), "{len}");
        }
        assert!(damaged(record_key(0), [&record[..], &[0]].concat()));
        assert!(damaged(record_key(0), [&[3], &record[1..]].concat()));
        assert!(damaged(record_key(0), vec![STEP, 255, 255, 255, 255]));
        let huge_key = vec![STEP, 1, 0, 0, 0, 255, 255, 255, 255];
        assert!(damaged(record_key(0), huge_key));
        assert!(damaged(vec![RECORD, 0], record));
    }
}
