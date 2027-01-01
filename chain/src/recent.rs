use std::collections::{BTreeMap, BTreeSet, btree_map::Range};

use anyhow::{Context, Result};
use borsh::{BorshDeserialize, BorshSerialize};
use kisi_core::{
    Action, Address, Amount, Transaction, TransactionBody, ValidatorSet,
    block::{Block, Header},
    consensus::Certificate,
    crypto::Hash,
    evm::{Log, Outcome},
    ledger::{Automatic, BlockResult, automatic_id},
    state::{Entry, StateStore, StateUpdate},
};

use crate::{
    Storage, Writes,
    explorer::{dispersal, helpers},
    journal::{Entries, Journal},
    keeps_certificate,
    token::address_in,
};

/// First byte of every key. Part of the stored format.
#[derive(Clone, Copy)]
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
    /// Height to certificate.
    Certificates = 7,
    /// Height to the numbers of the validators that signed the certificate.
    Signers = 8,
    /// Votes of this validator, only while it decides on the next block.
    Ballot = 9,
    /// Height to what the transactions of the block did. Missing for blocks from
    /// before contracts existed.
    Outcomes = 10,
    /// Fingerprint of elected validators to their addresses and weights.
    Electorates = 11,
    /// What this validator remembers about its check-ins.
    Claim = 12,
    /// Height of a snapshot and any other key that nothing but it and older ones need.
    Kept = 13,
    /// Height of a snapshot to the header of its block, once that block is gone.
    /// Until then, and in the data of older versions, to nothing.
    Snapshots = 14,
    /// Header of the block whose state this node has started from.
    Base = 15,
    /// Height to the calls that the block has made by itself, if it has made any.
    Automatic = 16,
    /// Height to what these calls did for the watched address.
    Paid = 17,
}

/// Everything about the chain itself, and not about the user.
const CHAIN: [Table; 15] = [
    Table::Genesis,
    Table::Blocks,
    Table::Nodes,
    Table::Values,
    Table::Stale,
    Table::Certificates,
    Table::Signers,
    Table::Ballot,
    Table::Outcomes,
    Table::Electorates,
    Table::Claim,
    Table::Kept,
    Table::Snapshots,
    Table::Base,
    Table::Automatic,
];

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
/// After every step, the caller writes [`RecentStore::take_writes`] to the disk
/// in a single transaction. A crash in between only loses the newest blocks. While
/// the node votes, its messages have to wait until that is done.
pub struct RecentStore {
    pub(crate) entries: Entries,
    /// Keys that were written or deleted since the last write.
    changed: BTreeSet<Vec<u8>>,
    pub(crate) journal: Journal,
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
    pub len: u32,
    pub body: TransactionBody,
    /// Logs only if they mention the watched address. `None` for a transfer from
    /// before contracts existed. Stored behind the rest, if it is there.
    #[borsh(skip)]
    pub outcome: Option<Outcome>,
}

/// What the calls that a block has made by itself did for the watched address. No
/// transaction tells it, so it is kept forever like one.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct OwnCalls {
    pub height: u64,
    pub slot: u64,
    /// The `automatic_id` of the block, which tools know the receipt by.
    pub id: Hash,
    /// Contract that has paid, and how much.
    pub payments: Vec<(Address, Amount)>,
    /// Only those that mention the watched address.
    pub logs: Vec<Log>,
}

/// Longer data in a log of a transaction that is kept forever is cut off.
const MAX_LOG_DATA: usize = 1_024;
/// Likewise for more logs than this.
pub const MAX_LOGS: usize = 64;
/// What strangers have sent and is larger than this...
const LARGE: usize = 4_096;
/// ...is not kept forever, but only the newest ones. Else they could fill up a phone. A
/// payment has less than 500 bytes, and only one to many people at once gets so large.
const MAX_LARGE: usize = 200;

impl OwnTransaction {
    fn encode(&self) -> Vec<u8> {
        let mut bytes = encode(self);
        if let Some(outcome) = &self.outcome {
            bytes.extend(encode(outcome));
        }
        bytes
    }

    fn decode(mut bytes: &[u8]) -> Result<Self> {
        let mut own = Self::deserialize(&mut bytes).context("the data is damaged")?;
        if !bytes.is_empty() {
            own.outcome = Some(decode(bytes)?);
        }
        Ok(own)
    }
}

/// Whether a log names an address in one of its topics, like a payment of a token.
pub fn mentions(log: &Log, address: Address) -> bool {
    let mut addresses = log.topics.iter().filter_map(address_in);
    addresses.any(|found| found == address)
}

/// Places of logs in the order in which they matter: first one of each contract, then a
/// second one of each. Or one contract could hide with its logs what others have done.
pub fn in_turns<'a>(contracts: impl IntoIterator<Item = &'a Address>) -> Vec<usize> {
    let mut counts = BTreeMap::new();
    let turns = contracts.into_iter().enumerate().map(|(place, contract)| {
        let turn: &mut usize = counts.entry(contract).or_default();
        *turn += 1;
        (*turn, place)
    });
    let mut turns: Vec<_> = turns.collect();
    turns.sort_unstable();
    turns.into_iter().map(|(_, place)| place).collect()
}

/// Leaves what is kept forever: only logs that mention the address, and not too much.
fn keep_own_logs(logs: &mut Vec<Log>, address: Address) {
    logs.retain(|log| mentions(log, address));
    if logs.len() > MAX_LOGS {
        let mut kept = in_turns(logs.iter().map(|log| &log.address));
        kept.truncate(MAX_LOGS);
        let kept: BTreeSet<_> = kept.into_iter().collect();
        let mut place = 0..;
        logs.retain(|_| place.next().is_some_and(|place| kept.contains(&place)));
    }
    logs.iter_mut()
        .for_each(|log| log.data.truncate(MAX_LOG_DATA));
}

/// Whether a payment to many pays this address.
fn is_paid_by_many(body: &TransactionBody, address: Address) -> bool {
    let Some(dispersal) = dispersal(body) else {
        return false;
    };
    let mut payments = dispersal.payments.iter();
    payments.any(|(to, units)| *to == address && *units != Hash::default())
}

impl RecentStore {
    /// Blocks to keep. Another node that was offline for less time than this can
    /// catch up from this one.
    pub const MAX_BLOCKS: usize = 1_000;
    const MAX_BLOCK_BYTES: usize = 16_000_000;

    pub fn new(watched: Address, max_blocks: usize) -> Self {
        Self::with_entries(watched, max_blocks, (Entries::new(), Journal::default()))
    }

    /// Continues from what was written earlier: records of the log, or entries of
    /// an older version, in the order of their keys. Fails if they are damaged.
    pub fn load(
        watched: Address,
        max_blocks: usize,
        stored: impl IntoIterator<Item = (Vec<u8>, Vec<u8>)>,
    ) -> Result<Self> {
        Journal::open(stored).map(|opened| Self::with_entries(watched, max_blocks, opened))
    }

    fn with_entries(watched: Address, max_blocks: usize, opened: (Entries, Journal)) -> Self {
        let (entries, journal) = opened;
        let mut store = Self {
            entries,
            changed: BTreeSet::new(),
            journal,
            watched,
            own_version: 0,
            blocks: 0,
            block_bytes: 0,
            max_blocks: max_blocks.max(1),
        };
        let blocks = store.table(Table::Blocks);
        let results = store.table(Table::Outcomes);
        let all = blocks.clone().chain(results);
        let all = all.chain(store.table(Table::Automatic));
        let bytes = all.map(|(_, value)| value.len()).sum();
        (store.blocks, store.block_bytes) = (blocks.count(), bytes);
        store
    }

    /// What to write to the disk since the last call, if anything changed.
    pub fn take_writes(&mut self) -> Option<Writes> {
        let changed = std::mem::take(&mut self.changed);
        self.journal.write(changed, &self.entries)
    }

    /// Grows whenever `own_transactions` or `kept_waiting` changes, which are slow
    /// to read once there are thousands.
    pub fn own_version(&self) -> u64 {
        self.own_version
    }

    /// Transactions of the watched address, newest first.
    pub fn own_transactions(&self) -> Result<Vec<OwnTransaction>> {
        let own = self.table(Table::Own).rev();
        own.map(|(_, transaction)| OwnTransaction::decode(transaction))
            .collect()
    }

    /// What automatic calls did for the watched address, newest first.
    pub fn own_calls(&self) -> Result<Vec<OwnCalls>> {
        let own = self.table(Table::Paid).rev();
        own.map(|(_, calls)| decode(calls)).collect()
    }

    /// Forgets the oldest large ones of strangers instead.
    fn keep_own(&mut self, key: Vec<u8>, own: &OwnTransaction) -> Result<()> {
        let bytes = own.encode();
        let is_large = bytes.len() > LARGE && own.body.sender != self.watched;
        self.put(key, bytes);
        self.own_version += 1;
        if !is_large {
            return Ok(());
        }
        let mut large = Vec::new();
        for (key, bytes) in self.table(Table::Own).rev() {
            if bytes.len() > LARGE && OwnTransaction::decode(bytes)?.body.sender != self.watched {
                large.push(key.to_vec());
            }
        }
        for key in large.into_iter().skip(MAX_LARGE) {
            self.delete(key);
        }
        Ok(())
    }

    /// Keeps what the automatic calls of a block did for the watched address.
    fn keep_own_calls(&mut self, header: &Header, automatic: &Automatic) {
        let received = automatic.calls.iter().flat_map(|call| {
            let own = call.received.iter().filter(|(to, _)| *to == self.watched);
            own.map(|(_, amount)| (call.to, *amount))
        });
        // One contract can pay in as many parts as it likes
        let mut payments: Vec<(Address, Amount)> = Vec::new();
        for (from, amount) in received {
            match payments.iter_mut().find(|(known, _)| *known == from) {
                Some((_, sum)) => *sum = sum.checked_add(amount).unwrap_or(*sum),
                None => payments.push((from, amount)),
            }
        }
        let mut logs = automatic.receipt.logs.clone();
        keep_own_logs(&mut logs, self.watched);
        if payments.is_empty() && logs.is_empty() {
            return;
        }
        let own = OwnCalls {
            height: header.height,
            slot: header.slot,
            id: automatic_id(header),
            payments,
            logs,
        };
        let key = Table::Paid.key(&[&header.height.to_be_bytes()]);
        self.put(key, encode(&own));
        self.own_version += 1;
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

    pub(crate) fn put(&mut self, key: Vec<u8>, value: Vec<u8>) {
        self.changed.insert(key.clone());
        let len = key.len();
        self.journal.live += len + value.len();
        if let Some(old) = self.entries.insert(key, value) {
            self.journal.live -= len + old.len();
        }
    }

    /// Returns whether there was something to delete.
    pub(crate) fn delete(&mut self, key: Vec<u8>) -> bool {
        let Some(old) = self.entries.remove(&key) else {
            return false;
        };
        self.journal.live -= key.len() + old.len();
        self.changed.insert(key);
        true
    }

    /// Header of the block whose state this node has started from, if it has not checked
    /// the blocks before.
    pub fn base(&self) -> Result<Option<Header>> {
        let base = self.entries.get(&Table::Base.key(&[]));
        base.map(|bytes| decode(bytes)).transpose()
    }

    fn put_electorate(&mut self, elected: &ValidatorSet) {
        let members: Vec<_> = elected.members().collect();
        self.put(Table::Electorates.key(&[&elected.root()]), encode(&members));
    }

    /// Lets a value live until this snapshot is dropped.
    fn keep_for(&mut self, snapshot: u64, value: &[u8]) {
        let key = Table::Kept.key(&[&snapshot.to_be_bytes(), value]);
        self.put(key, Vec::new());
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
            for table in [Table::Certificates, Table::Signers] {
                self.delete(table.key(&[&key[1..]]));
            }
            // Nobody could start from a snapshot without its header
            let snapshot = Table::Snapshots.key(&[&key[1..]]);
            if self.entries.contains_key(&snapshot) {
                let header = header_of(&self.entries[&key]);
                self.put(snapshot, header.map_or_else(Vec::new, |h| encode(&h)));
            }
            // No two elections have the same result, so nobody else needs it
            let mut blocks = self.table(Table::Blocks).map(|(_, block)| root_of(block));
            if let (Some(root), Some(next)) = (blocks.next(), blocks.next())
                && root != next
            {
                self.delete(Table::Electorates.key(&[&root]));
            }
            let mut results_len = 0;
            for table in [Table::Outcomes, Table::Automatic] {
                let results = table.key(&[&key[1..]]);
                results_len += self.entries.get(&results).map_or(0, Vec::len);
                self.delete(results);
            }
            self.delete(key);
            self.blocks -= 1;
            self.block_bytes -= len + results_len;
        }
    }
}

impl Storage for RecentStore {
    // Most entries belong to the state, and a browser reads them all at once
    const KEPT_STATES: u64 = 100;
    // Enough for somebody who has just been told about the newest one
    const KEPT_SNAPSHOTS: usize = 2;

    fn header(&self, height: u64) -> Result<Option<Header>> {
        if height == 0 {
            let header = self.entries.get(&Table::Genesis.key(&[]));
            return header.map(|bytes| decode(bytes)).transpose();
        }
        if let Some(block) = self.block(height)? {
            return Ok(Some(block.header));
        }
        let snapshot = Table::Snapshots.key(&[&height.to_be_bytes()]);
        if let Some(header) = self.entries.get(&snapshot).filter(|h| !h.is_empty()) {
            return decode(header).map(Some);
        }
        Ok(self.base()?.filter(|base| base.height == height))
    }

    fn tip(&self) -> Result<Option<Header>> {
        match self.table(Table::Blocks).next_back() {
            Some((_, block)) => Ok(Some(decode::<Block>(block)?.header)),
            None => Ok(self.base()?.or(self.header(0)?)),
        }
    }

    fn block(&self, height: u64) -> Result<Option<Block>> {
        let bytes = self
            .entries
            .get(&Table::Blocks.key(&[&height.to_be_bytes()]));
        bytes.map(|bytes| decode(bytes)).transpose()
    }

    fn first_block(&self) -> Result<u64> {
        if let Some((key, _)) = self.table(Table::Blocks).next() {
            return Ok(height_in(key));
        }
        Ok(self.base()?.map_or(0, |base| base.height) + 1)
    }

    fn certificate(&self, height: u64) -> Result<Option<Certificate>> {
        let key = Table::Certificates.key(&[&height.to_be_bytes()]);
        self.entries
            .get(&key)
            .map(|bytes| decode(bytes))
            .transpose()
    }

    fn signers(&self, height: u64) -> Result<Option<Vec<u16>>> {
        let key = Table::Signers.key(&[&height.to_be_bytes()]);
        self.entries
            .get(&key)
            .map(|bytes| decode(bytes))
            .transpose()
    }

    fn electorate(&self, root: &Hash) -> Result<Option<Vec<(Address, u64)>>> {
        let bytes = self.entries.get(&Table::Electorates.key(&[root]));
        bytes.map(|bytes| decode(bytes)).transpose()
    }

    fn outcomes(&self, height: u64) -> Result<Option<Vec<Outcome>>> {
        let key = Table::Outcomes.key(&[&height.to_be_bytes()]);
        self.entries
            .get(&key)
            .map(|bytes| decode(bytes))
            .transpose()
    }

    fn automatic(&self, height: u64) -> Result<Option<Automatic>> {
        let key = Table::Automatic.key(&[&height.to_be_bytes()]);
        self.entries
            .get(&key)
            .map(|bytes| decode(bytes))
            .transpose()
    }

    fn append_genesis(&mut self, header: &Header, update: StateUpdate) -> Result<()> {
        self.put(Table::Genesis.key(&[]), encode(header));
        self.write_state(update);
        Ok(())
    }

    fn append(
        &mut self,
        block: &Block,
        certificate: Option<&Certificate>,
        result: BlockResult,
    ) -> Result<()> {
        let previous = self.tip()?;
        if let Some(previous) = previous.filter(|tip| !keeps_certificate(tip, &block.header)) {
            self.delete(Table::Certificates.key(&[&previous.height.to_be_bytes()]));
        }
        if let Some(elected) = &result.elected {
            self.put_electorate(elected);
        }
        let height = block.header.height.to_be_bytes();
        if let Some(certificate) = certificate {
            let signers: Vec<u16> = certificate.signers().collect();
            self.put(Table::Certificates.key(&[&height]), encode(certificate));
            self.put(Table::Signers.key(&[&height]), encode(&signers));
        }
        let (bytes, outcomes) = (encode(block), encode(&result.outcomes));
        self.blocks += 1;
        self.block_bytes += bytes.len() + outcomes.len();
        self.put(Table::Blocks.key(&[&height]), bytes);
        self.put(Table::Outcomes.key(&[&height]), outcomes);
        if let Some(automatic) = &result.automatic {
            self.keep_own_calls(&block.header, automatic);
            let automatic = encode(automatic);
            self.block_bytes += automatic.len();
            self.put(Table::Automatic.key(&[&height]), automatic);
        }
        let transactions = block.transactions.iter().zip(result.outcomes);
        for (position, (tx, mut outcome)) in (0u32..).zip(transactions) {
            let body = &tx.body;
            let receives = matches!(&body.action, Action::Call { to, .. } if *to == self.watched)
                || helpers(body).any(|address| address == self.watched)
                // MultiSend announces nothing, so only the input tells who was paid
                || (outcome.receipt.success && is_paid_by_many(body, self.watched));
            let logs = &mut outcome.receipt.logs;
            keep_own_logs(logs, self.watched);
            if body.sender == self.watched || receives || !logs.is_empty() {
                let key = Table::Own.key(&[&height, &position.to_be_bytes()]);
                let own = OwnTransaction {
                    height: block.header.height,
                    slot: block.header.slot,
                    base_fee: block.header.base_fee,
                    len: tx.encode().len() as u32,
                    body: body.clone(),
                    outcome: Some(outcome),
                };
                self.keep_own(key, &own)?;
            }
            self.drop_waiting(&body.id());
        }
        self.write_state(result.update);
        self.drop_old_blocks();
        Ok(())
    }

    fn prune_state(&mut self, oldest: u64) -> Result<()> {
        let end = Table::Stale.key(&[&oldest.saturating_add(1).to_be_bytes()]);
        let old = self.entries.range(vec![Table::Stale as u8]..end);
        let old: Vec<_> = old.map(|(key, _)| key.clone()).collect();
        let snapshots: BTreeSet<u64> = self.snapshots()?.into_iter().collect();
        let mut deletions = Vec::new();
        for key in old {
            let (until, entry) = (height_in(&key), key[9..].to_vec());
            self.delete(key);
            if entry[0] != Table::Values as u8 {
                self.delete(entry);
                continue;
            }
            let since = version_in(&entry);
            if since == until {
                deletions.push(entry);
                continue;
            }
            match snapshots.range(since..until).next_back() {
                Some(snapshot) => self.keep_for(*snapshot, &entry),
                None => {
                    self.delete(entry);
                }
            }
        }
        // Without the marker of a deletion, an older value that a snapshot still needs
        // would seem to be the newest one
        for entry in deletions {
            let hidden = first_version(&entry)..entry.clone();
            match snapshots.range(..version_in(&entry)).next_back() {
                Some(snapshot) if self.entries.range(hidden).next().is_some() => {
                    self.keep_for(*snapshot, &entry);
                }
                _ => {
                    self.delete(entry);
                }
            }
        }
        Ok(())
    }

    fn snapshots(&self) -> Result<Vec<u64>> {
        let snapshots = self.table(Table::Snapshots);
        Ok(snapshots.map(|(key, _)| height_in(key)).collect())
    }

    fn keep_snapshot(&mut self, height: u64) -> Result<()> {
        self.put(Table::Snapshots.key(&[&height.to_be_bytes()]), Vec::new());
        let snapshots = self.snapshots()?;
        let old = snapshots.len().saturating_sub(Self::KEPT_SNAPSHOTS);
        for height in &snapshots[..old] {
            let prefix = Table::Kept.key(&[&height.to_be_bytes()]);
            let end = Table::Kept.key(&[&(height + 1).to_be_bytes()]);
            let kept = self.entries.range(prefix..end);
            let kept: Vec<_> = kept.map(|(key, _)| key.clone()).collect();
            for key in kept {
                self.delete(key[9..].to_vec());
                self.delete(key);
            }
            self.delete(Table::Snapshots.key(&[&height.to_be_bytes()]));
        }
        Ok(())
    }

    fn entries(&self, height: u64, first: &Hash, last: &Hash) -> Result<Vec<Entry>> {
        let from = Table::Values.key(&[first, &[0; 8]]);
        let to = Table::Values.key(&[last, &[0xff; 8]]);
        let mut newest: BTreeMap<Hash, &[u8]> = BTreeMap::new();
        for (key, value) in self.entries.range(from..=to) {
            if version_in(key) <= height {
                newest.insert(
                    *key[1..].first_chunk().context("a key is too short")?,
                    value,
                );
            }
        }
        let mut entries = Vec::new();
        for (key, value) in newest {
            if let Some(value) = decode(value)? {
                entries.push((key, value));
            }
        }
        Ok(entries)
    }

    fn restore(
        &mut self,
        genesis: &Header,
        base: &Header,
        electorate: &ValidatorSet,
        state: StateUpdate,
    ) -> Result<()> {
        for table in CHAIN {
            let keys: Vec<_> = self.table(table).map(|(key, _)| key.clone()).collect();
            for key in keys {
                self.delete(key);
            }
        }
        (self.blocks, self.block_bytes) = (0, 0);
        self.put(Table::Genesis.key(&[]), encode(genesis));
        self.put(Table::Base.key(&[]), encode(base));
        self.put_electorate(electorate);
        self.write_state(state);
        Ok(())
    }

    fn ballot(&self) -> Result<Option<Vec<u8>>> {
        Ok(self.entries.get(&Table::Ballot.key(&[])).cloned())
    }

    /// Only safe once the caller has written the changes. No message may leave the
    /// device before that.
    fn save_ballot(&mut self, ballot: &[u8]) -> Result<()> {
        self.put(Table::Ballot.key(&[]), ballot.to_vec());
        Ok(())
    }

    fn claim(&self) -> Result<Option<Vec<u8>>> {
        Ok(self.entries.get(&Table::Claim.key(&[])).cloned())
    }

    fn save_claim(&mut self, claim: &[u8]) -> Result<()> {
        self.put(Table::Claim.key(&[]), claim.to_vec());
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

fn header_of(block: &[u8]) -> Option<Header> {
    Header::deserialize(&mut &block[..]).ok()
}

/// Fingerprint of the validators of a stored block.
fn root_of(block: &[u8]) -> Hash {
    header_of(block).map_or_else(Hash::default, |header| header.validators_root)
}

/// The number right after the first byte of a key.
fn height_in(key: &[u8]) -> u64 {
    let bytes = key[1..].first_chunk().expect("the table has such keys");
    u64::from_be_bytes(*bytes)
}

/// The block that has written a value, from its key.
fn version_in(value: &[u8]) -> u64 {
    let bytes = value.last_chunk().expect("the table has such keys");
    u64::from_be_bytes(*bytes)
}

/// The smallest key that another version of the same value can have.
fn first_version(value: &[u8]) -> Vec<u8> {
    let mut key = value.to_vec();
    let end = key.len() - 8;
    key[end..].fill(0);
    key
}

fn encode<T: BorshSerialize>(value: &T) -> Vec<u8> {
    borsh::to_vec(value).expect("writing to a Vec cannot fail")
}

fn decode<T: BorshDeserialize>(bytes: &[u8]) -> Result<T> {
    borsh::from_slice(bytes).context("the data is damaged")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A contract can write any logs, so one alone must not take all places.
    #[test]
    fn many_logs_of_one_contract_do_not_hide_those_of_others() {
        let [me, real, fake] = [1, 2, 3].map(|byte| Address::from_bytes([byte; 20]));
        let mut topic = [0; 32];
        topic[12..].copy_from_slice(me.as_bytes());
        let log = |address, data: usize| Log {
            address,
            topics: vec![topic],
            data: (data as u32).to_be_bytes().to_vec(),
        };
        let mut logs: Vec<_> = (0..MAX_LOGS + 40).map(|i| log(fake, i)).collect();
        logs.push(log(real, 0));
        logs.push(log(fake, MAX_LOGS + 40));
        keep_own_logs(&mut logs, me);
        assert_eq!(logs.len(), MAX_LOGS);
        assert_eq!(logs.last(), Some(&log(real, 0)));
        let first: Vec<_> = (0..MAX_LOGS - 1).map(|i| log(fake, i)).collect();
        assert_eq!(logs[..MAX_LOGS - 1], first);
    }

    /// Strangers decide how much they send, and a phone has to keep it.
    #[test]
    fn only_some_large_transactions_of_strangers_stay() {
        let [me, stranger] = [1, 2].map(|byte| Address::from_bytes([byte; 20]));
        let mut store = RecentStore::new(me, 10);
        let mut add = |height: u64, sender, len: usize| {
            let body = TransactionBody {
                chain_id: 5,
                nonce: 6,
                sender,
                gas_limit: 8,
                max_fee_per_gas: Amount::ZERO,
                max_tip_per_gas: Amount::ZERO,
                action: Action::Call {
                    to: me,
                    value: Amount::ONE_KISI,
                    input: vec![0; len],
                },
            };
            let own = OwnTransaction {
                height,
                slot: height,
                base_fee: Amount::ZERO,
                len: 4,
                body,
                outcome: None,
            };
            store.keep_own(Table::Own.key(&[&height.to_be_bytes(), &[0; 4]]), &own)
        };
        add(1, me, 50_000).unwrap();
        add(2, stranger, 100).unwrap();
        for height in 3..3 + MAX_LARGE as u64 + 20 {
            add(height, stranger, 50_000).unwrap();
        }
        let kept = store.own_transactions().unwrap();
        let heights: Vec<u64> = kept.iter().rev().map(|own| own.height).collect();
        assert_eq!(heights.len(), MAX_LARGE + 2);
        assert_eq!(heights[..3], [1, 2, 23]);
    }

    /// Browsers keep these forever, and wrote them without a result before
    /// contracts existed.
    #[test]
    fn reads_own_transactions_of_older_versions() {
        let mut own = OwnTransaction {
            height: 1,
            slot: 2,
            base_fee: Amount::from_units(3),
            len: 4,
            body: TransactionBody {
                chain_id: 5,
                nonce: 6,
                sender: Address::from_bytes([7; 20]),
                gas_limit: 8,
                max_fee_per_gas: Amount::ZERO,
                max_tip_per_gas: Amount::ZERO,
                action: Action::Call {
                    to: Address::from_bytes([9; 20]),
                    value: Amount::ONE_KISI,
                    input: Vec::new(),
                },
            },
            outcome: None,
        };
        // Numbers, then the body with its action
        let old_len = 8 + 8 + 16 + 4 + 76 + 41;
        assert_eq!(own.encode().len(), old_len);
        assert_eq!(OwnTransaction::decode(&own.encode()).unwrap(), own);
        own.outcome = Some(Outcome::plain(21_000));
        assert_eq!(OwnTransaction::decode(&own.encode()).unwrap(), own);
        assert!(OwnTransaction::decode(&own.encode()[..old_len + 3]).is_err());
    }
}
