use std::collections::{BTreeMap, btree_map::Range};

use anyhow::{Context, Result};
use borsh::{BorshDeserialize, BorshSerialize};
use kisi_core::{
    Action, Address, Amount, Rules, Transaction, TransactionBody,
    block::{Block, Header},
    crypto::{Hash, Signature},
    ledger::intrinsic_gas,
    state::{StateStore, StateUpdate},
};

use crate::Storage;

/// Entries to write, or to delete where the value is `None`.
pub type Changes = BTreeMap<Vec<u8>, Option<Vec<u8>>>;

/// First byte of every key. Part of the stored format.
#[repr(u8)]
enum Table {
    /// Header of block 0, which proves the network that the data belongs to.
    Genesis = 0,
    /// Height to block.
    Blocks = 1,
    /// Key of a tree node to the node.
    Nodes = 2,
    /// Key of a value and version to the value, or `None` if deleted.
    Values = 3,
    /// Version and any other key, which is useless once no version before that
    /// one is needed.
    Stale = 4,
    /// Height and position to a transaction from or to the watched address.
    Own = 5,
    /// Id to a transaction of the user that is not in a block yet.
    Waiting = 6,
}

impl Table {
    fn key(self, parts: &[&[u8]]) -> Vec<u8> {
        let mut key = vec![self as u8];
        parts.iter().for_each(|part| key.extend_from_slice(part));
        key
    }
}

/// Keeps the current state, but only recent blocks. For browsers and phones.
///
/// All data stays in memory, since a browser can only store it asynchronously.
/// After every step, the caller writes [`RecentStore::take_changes`] to the disk
/// in a single transaction. A crash in between only loses the newest blocks.
pub struct RecentStore {
    entries: BTreeMap<Vec<u8>, Vec<u8>>,
    changes: Changes,
    /// The user's address, whose transactions are kept forever.
    watched: Address,
    own_version: u64,
    /// Number and total size of the stored blocks.
    blocks: usize,
    block_bytes: usize,
    max_blocks: usize,
}

/// A transaction from or to the watched address.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct OwnTransaction {
    /// Copied from the block, which may be gone by the time somebody asks.
    pub height: u64,
    pub slot: u64,
    pub base_fee: Amount,
    /// Encoded size, which decides the fee.
    pub len: u32,
    pub body: TransactionBody,
}

impl OwnTransaction {
    /// What the sender has paid on top of the value.
    pub fn fee(&self, rules: &Rules) -> Option<Amount> {
        let above_base = self.body.max_fee_per_gas.checked_sub(self.base_fee)?;
        let tip = self.body.max_tip_per_gas.min(above_base);
        let price = self.base_fee.checked_add(tip)?;
        price.checked_mul(intrinsic_gas(rules, self.len as usize))
    }
}

impl RecentStore {
    /// Blocks to keep. Another node that was offline for less time than this can
    /// catch up from this one.
    pub const MAX_BLOCKS: usize = 1_000;
    const MAX_BLOCK_BYTES: usize = 16_000_000;

    pub fn new(watched: Address, max_blocks: usize) -> Self {
        Self::load(watched, max_blocks, [])
    }

    /// Continues from entries that were written earlier, in any order.
    pub fn load(
        watched: Address,
        max_blocks: usize,
        entries: impl IntoIterator<Item = (Vec<u8>, Vec<u8>)>,
    ) -> Self {
        let mut store = Self {
            entries: entries.into_iter().collect(),
            changes: Changes::new(),
            watched,
            own_version: 0,
            blocks: 0,
            block_bytes: 0,
            max_blocks: max_blocks.max(1),
        };
        let sizes = store.table(Table::Blocks).map(|(_, block)| block.len());
        (store.blocks, store.block_bytes) = (sizes.clone().count(), sizes.sum());
        store
    }

    /// Everything that changed since the last call.
    pub fn take_changes(&mut self) -> Changes {
        std::mem::take(&mut self.changes)
    }

    /// Grows whenever `own_transactions` or `kept_waiting` changes, which are slow
    /// to read once there are thousands.
    pub fn own_version(&self) -> u64 {
        self.own_version
    }

    /// Transactions of the watched address, newest first.
    pub fn own_transactions(&self) -> Result<Vec<OwnTransaction>> {
        let own = self.table(Table::Own).rev();
        own.map(|(_, transaction)| decode(transaction)).collect()
    }

    /// Remembers a transaction until a block includes it, so that it can be sent
    /// again after a restart.
    pub fn keep_waiting(&mut self, tx: &Transaction) {
        self.put(Table::Waiting.key(&[&tx.body.id()]), encode(tx));
        self.own_version += 1;
    }

    pub fn drop_waiting(&mut self, id: &Hash) {
        if self.delete(Table::Waiting.key(&[id])) {
            self.own_version += 1;
        }
    }

    /// Transactions of the user that were not in a block yet, in nonce order.
    pub fn kept_waiting(&self) -> Result<Vec<Transaction>> {
        let waiting = self.table(Table::Waiting).map(|(_, tx)| decode(tx));
        let mut waiting = waiting.collect::<Result<Vec<Transaction>>>()?;
        waiting.sort_by_key(|tx| tx.body.nonce);
        Ok(waiting)
    }

    fn table(&self, table: Table) -> Range<'_, Vec<u8>, Vec<u8>> {
        let first = table as u8;
        self.entries.range(vec![first]..vec![first + 1])
    }

    fn put(&mut self, key: Vec<u8>, value: Vec<u8>) {
        self.changes.insert(key.clone(), Some(value.clone()));
        self.entries.insert(key, value);
    }

    /// Returns whether there was something to delete.
    fn delete(&mut self, key: Vec<u8>) -> bool {
        let existed = self.entries.remove(&key).is_some();
        if existed {
            self.changes.insert(key, None);
        }
        existed
    }

    fn write_state(&mut self, update: StateUpdate) {
        let version = update.version.to_be_bytes();
        for (key, node) in update.nodes {
            self.put(Table::Nodes.key(&[&key]), node);
        }
        for key in update.stale_nodes {
            let stale = Table::Nodes.key(&[&key]);
            self.put(Table::Stale.key(&[&version, &stale]), Vec::new());
        }
        for (key, value) in update.values {
            let new = Table::Values.key(&[&key, &version]);
            let first = Table::Values.key(&[&key, &[0; 8]]);
            let previous = self.entries.range(first..new.clone()).next_back();
            if let Some((previous, _)) = previous {
                let stale = Table::Stale.key(&[&version, previous]);
                self.put(stale, Vec::new());
            }
            if value.is_none() {
                // The marker itself is useless once older values are gone
                self.put(Table::Stale.key(&[&version, &new]), Vec::new());
            }
            self.put(new, encode(&value));
        }
    }

    fn drop_old_blocks(&mut self) {
        while self.blocks > 1
            && (self.blocks > self.max_blocks || self.block_bytes > Self::MAX_BLOCK_BYTES)
        {
            let oldest = self.table(Table::Blocks).next();
            let (key, len) = oldest
                .map(|(key, block)| (key.clone(), block.len()))
                .expect("there is more than one block");
            self.delete(key);
            self.blocks -= 1;
            self.block_bytes -= len;
        }
    }
}

impl Storage for RecentStore {
    // Most entries belong to the state, and a browser reads them all at once
    const KEPT_STATES: u64 = 100;

    fn header(&self, height: u64) -> Result<Option<Header>> {
        if height == 0 {
            let header = self.entries.get(&Table::Genesis.key(&[]));
            return header.map(|bytes| decode(bytes)).transpose();
        }
        Ok(self.block(height)?.map(|block| block.header))
    }

    fn tip(&self) -> Result<Option<Header>> {
        match self.table(Table::Blocks).next_back() {
            Some((_, block)) => Ok(Some(decode::<Block>(block)?.header)),
            None => self.header(0),
        }
    }

    fn signature(&self, height: u64) -> Result<Option<Signature>> {
        Ok(self.block(height)?.map(|block| block.signature))
    }

    fn block(&self, height: u64) -> Result<Option<Block>> {
        let bytes = self
            .entries
            .get(&Table::Blocks.key(&[&height.to_be_bytes()]));
        bytes.map(|bytes| decode(bytes)).transpose()
    }

    fn first_block(&self) -> Result<u64> {
        let first = self.table(Table::Blocks).next();
        let height = first.and_then(|(key, _)| key[1..].first_chunk());
        Ok(height.map_or(1, |height| u64::from_be_bytes(*height)))
    }

    fn append_genesis(&mut self, header: &Header, update: StateUpdate) -> Result<()> {
        self.put(Table::Genesis.key(&[]), encode(header));
        self.write_state(update);
        Ok(())
    }

    fn append(&mut self, block: &Block, update: StateUpdate) -> Result<()> {
        let height = block.header.height.to_be_bytes();
        let bytes = encode(block);
        self.blocks += 1;
        self.block_bytes += bytes.len();
        self.put(Table::Blocks.key(&[&height]), bytes);
        for (position, tx) in (0u32..).zip(&block.transactions) {
            let body = &tx.body;
            let receives = matches!(&body.action, Action::Call { to, .. } if *to == self.watched);
            if body.sender == self.watched || receives {
                let key = Table::Own.key(&[&height, &position.to_be_bytes()]);
                let own = OwnTransaction {
                    height: block.header.height,
                    slot: block.header.slot,
                    base_fee: block.header.base_fee,
                    len: tx.encode().len() as u32,
                    body: body.clone(),
                };
                self.put(key, encode(&own));
                self.own_version += 1;
            }
            self.drop_waiting(&body.id());
        }
        self.write_state(update);
        self.drop_old_blocks();
        Ok(())
    }

    fn prune_state(&mut self, oldest: u64) -> Result<()> {
        let end = Table::Stale.key(&[&oldest.saturating_add(1).to_be_bytes()]);
        let old = self.entries.range(vec![Table::Stale as u8]..end);
        let old: Vec<_> = old.map(|(key, _)| key.clone()).collect();
        for key in old {
            self.delete(key[9..].to_vec());
            self.delete(key);
        }
        Ok(())
    }
}

impl StateStore for RecentStore {
    fn node(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self.entries.get(&Table::Nodes.key(&[key])).cloned())
    }

    fn value(&self, key: &Hash, version: u64) -> Result<Option<Vec<u8>>> {
        let first = Table::Values.key(&[key, &[0; 8]]);
        let last = Table::Values.key(&[key, &version.to_be_bytes()]);
        let newest = self.entries.range(first..=last).next_back();
        Ok(newest
            .map(|(_, value)| decode(value))
            .transpose()?
            .flatten())
    }
}

fn encode<T: BorshSerialize>(value: &T) -> Vec<u8> {
    borsh::to_vec(value).expect("writing to a Vec cannot fail")
}

fn decode<T: BorshDeserialize>(bytes: &[u8]) -> Result<T> {
    borsh::from_slice(bytes).context("the data is damaged")
}
