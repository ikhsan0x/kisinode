//! Starts a node from the state after one block, instead of checking all blocks before.
//!
//! Certificates alone cannot protect a node that was never connected: validators that
//! have taken their stake back could sign a false history without losing anything. So
//! a node also needs a [`Checkpoint`] from somebody whom its user trusts anyway, such
//! as the website or the program itself. Everything else can come from strangers.

use std::{collections::BTreeMap, collections::BTreeSet, fmt, str::FromStr};

use anyhow::{Context, Result, ensure};
use kisi_core::{
    ChainSpec,
    block::Header,
    crypto::Hash,
    ledger::validators_after,
    state::{Entry, MemoryStore, Outline, rebuild},
};
use kisi_net::{ImportError, MAX_MESSAGE_LEN, Piece};

use crate::{Node, Storage, hex, mempool::Mempool, unhex};

/// Every node keeps the first state of so many periods, so that they all have the same.
const PERIODS: u64 = 6;
/// The same in slots, as long as there are no periods.
const SLOTS: u64 = 3_600;
/// After so many seconds without a new block, a node that has not reached its checkpoint
/// yet may be on a false chain.
const STUCK_AFTER: u64 = 120;
/// The same if so many others have different blocks.
const MAX_DOUBTS: u32 = 3;
/// A part that is too large for one message is sent in pieces of this size. Anybody can
/// choose storage slots whose keys start with the same bits, and so make a part grow.
/// The number of the piece stands in the upper half of the number of the part.
const PIECE_LEN: usize = 200_000;
/// What a message has besides the entries, rounded up.
const MESSAGE_OVERHEAD: usize = 100;
/// More than this is never collected for one part. The fee rises with every full block
/// that somebody needs to fill a part, so none gets this large.
const MAX_COLLECTED: usize = 32_000_000;

/// A block that is known to belong to the chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    pub height: u64,
    pub id: Hash,
}

impl From<&Header> for Checkpoint {
    fn from(header: &Header) -> Self {
        Self {
            height: header.height,
            id: header.id(),
        }
    }
}

/// Height and id, such as `1200:9f86d0...`.
impl fmt::Display for Checkpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.height, hex(&self.id))
    }
}

impl FromStr for Checkpoint {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self> {
        let parts = text.trim().split_once(':');
        let (height, id) = parts.context("a checkpoint is written as HEIGHT:ID")?;
        let id = id.strip_prefix("0x").unwrap_or(id);
        Ok(Self {
            height: height.parse().context("the height is not a number")?,
            id: unhex(id).context("the id must have 64 hexadecimal digits")?,
        })
    }
}

impl Checkpoint {
    /// Whether this block cannot be a part of the chain.
    fn contradicts(&self, header: &Header) -> bool {
        header.height == self.height && header.id() != self.id
    }
}

/// How old a checkpoint may be, in slots. Whoever could vote at that block has a stake
/// that can still be punished for a longer time than this, so that there are two days
/// left to notice and report it.
pub fn trusted_slots(spec: &ChainSpec, slot: u64) -> u64 {
    match spec.staking_at(slot) {
        Some(rules) => rules.unbonding_periods * rules.period_slots * 5 / 7,
        // Appointed validators have nothing to lose anyway
        None => u64::MAX,
    }
}

/// What this node knows about the chain without having checked it.
#[derive(Default)]
pub(crate) struct Trust {
    checkpoint: Option<Checkpoint>,
    /// Whether to throw the blocks away if they lead nowhere.
    may_start_over: bool,
    /// The snapshot that this node waits for.
    arriving: Option<Arriving>,
    /// Outlines of own snapshots, for others.
    outlines: BTreeMap<Hash, (Header, Outline)>,
    /// Own snapshots whose content is not what it should be.
    misfits: BTreeSet<Hash>,
    /// Height of this node and since when it has it, in Unix seconds. `None` before it had
    /// a chance to get blocks.
    progress: Option<(u64, u64)>,
    /// How many others had different blocks since the last new one.
    doubts: u32,
    /// Whether nobody had the snapshot. Then only a node that is stuck tries again.
    in_vain: bool,
}

struct Arriving {
    checkpoint: Checkpoint,
    content: Option<(Header, Outline)>,
    parts: BTreeMap<u32, Vec<Entry>>,
    /// The first pieces of large parts, all from the same node.
    pieces: BTreeMap<u32, Pieces>,
}

#[derive(Default)]
struct Pieces {
    count: u32,
    len: usize,
    entries: Vec<Entry>,
}

impl<S: Storage> Node<S> {
    /// From now on, only a chain with this block is right. Until this node has reached it,
    /// it counts as incomplete and does not vote. `may_start_over` allows it to start from
    /// the snapshot by itself if the blocks do not lead there.
    ///
    /// Fails if the stored chain has another block there.
    pub fn trust(&mut self, checkpoint: Checkpoint, may_start_over: bool) -> Result<()> {
        if let Some(own) = self.store.header(checkpoint.height)? {
            ensure!(
                !checkpoint.contradicts(&own),
                "the stored chain is false: block {} should be {}",
                checkpoint.height,
                hex(&checkpoint.id)
            );
        }
        self.trust.checkpoint = Some(checkpoint);
        self.trust.may_start_over = may_start_over;
        Ok(())
    }

    /// Whether this node is on the right chain, as far as anybody has told it.
    pub fn is_anchored(&self) -> bool {
        let checkpoint = self.trust.checkpoint.as_ref();
        checkpoint.is_none_or(|checkpoint| self.tip.height >= checkpoint.height)
    }

    /// Asks others for the state at the checkpoint, unless this node is further already.
    /// As soon as it is complete, it replaces everything that this node has.
    pub fn start_from_checkpoint(&mut self) {
        self.trust.arriving = self
            .trust
            .checkpoint
            .filter(|checkpoint| checkpoint.height > self.tip.height)
            .map(|checkpoint| Arriving {
                checkpoint,
                content: None,
                parts: BTreeMap::new(),
                pieces: BTreeMap::new(),
            });
    }

    /// How much of the snapshot has arrived, from 0 to 1. `None` if this node does not
    /// wait for one.
    pub fn arrived(&self) -> Option<f64> {
        let arriving = self.trust.arriving.as_ref()?;
        let content = arriving.content.as_ref();
        let share =
            content.map(|(_, outline)| arriving.parts.len() as f64 / f64::from(outline.len()));
        Some(share.unwrap_or(0.0))
    }

    /// The newest block that others can start from. A checkpoint for those who trust the
    /// owner of this node.
    pub fn newest_snapshot(&self) -> Result<Option<Header>> {
        for height in self.store.snapshots()?.into_iter().rev() {
            if let Some(header) = self.store.header(height)? {
                return Ok(Some(header));
            }
        }
        Ok(None)
    }

    /// Whether the user has been told about another block at this height.
    pub(crate) fn contradicts_checkpoint(&self, header: &Header) -> bool {
        let checkpoint = self.trust.checkpoint.as_ref();
        checkpoint.is_some_and(|checkpoint| checkpoint.contradicts(header))
    }

    /// Has to be called after every block. The state after the first one of every sixth
    /// period stays available as a whole.
    pub(crate) fn follow_snapshots(&mut self, parent: &Header) -> Result<()> {
        self.trust.doubts = 0;
        if part_of_day(&self.spec, self.tip.slot) != part_of_day(&self.spec, parent.slot) {
            self.store.keep_snapshot(self.tip.height)?;
        }
        Ok(())
    }

    /// Finds the snapshot that an earlier version of this program would have kept.
    pub(crate) fn find_snapshot(&mut self) -> Result<()> {
        if !self.store.snapshots()?.is_empty() {
            return Ok(());
        }
        let mut header = self.tip.clone();
        let oldest = self.tip.height.saturating_sub(S::KEPT_STATES).max(1);
        while header.height > oldest.max(self.store.first_block()?) {
            let parent = self.store.header(header.height - 1)?;
            let parent = parent.context("a header is missing")?;
            if part_of_day(&self.spec, header.slot) != part_of_day(&self.spec, parent.slot) {
                return self.store.keep_snapshot(header.height);
            }
            header = parent;
        }
        Ok(())
    }

    /// Has to be called regularly. `connected` tells whether there is anybody to get
    /// blocks from. Before the checkpoint, they may all have the same false ones.
    pub(crate) fn notice_false_chain(&mut self, now: u64, connected: bool) {
        let trust = &mut self.trust;
        if !connected || trust.arriving.is_some() {
            trust.progress = None;
            return;
        }
        let height = self.tip.height;
        let progress = trust.progress.filter(|(before, _)| *before == height);
        let (_, since) = *trust.progress.insert(progress.unwrap_or((height, now)));
        let stuck = now.saturating_sub(since) > STUCK_AFTER;
        if stuck {
            self.start_over();
        }
    }

    /// Anybody can claim to have other blocks. So this may bring this node to the snapshot,
    /// which it can check, but not take it away again, or keep the node from the blocks if
    /// nobody has that snapshot.
    pub(crate) fn doubt(&mut self) {
        if self.trust.arriving.is_some() || self.trust.in_vain {
            return;
        }
        self.trust.doubts += 1;
        if self.trust.doubts >= MAX_DOUBTS {
            self.start_over();
        }
    }

    fn start_over(&mut self) {
        if self.trust.may_start_over && !self.is_anchored() {
            self.trust.doubts = 0;
            self.start_from_checkpoint();
        }
    }

    pub(crate) fn wanted_snapshot(&self) -> Option<Checkpoint> {
        let arriving = self.trust.arriving.as_ref();
        arriving.map(|arriving| arriving.checkpoint)
    }

    pub(crate) fn next_piece(&self, requested: &BTreeSet<Piece>) -> Option<Piece> {
        let arriving = self.trust.arriving.as_ref()?;
        let Some((_, outline)) = &arriving.content else {
            return Some(Piece::Outline).filter(|piece| !requested.contains(piece));
        };
        (0..outline.len())
            .filter(|number| !arriving.parts.contains_key(number))
            .map(|number| {
                let pieces = arriving.pieces.get(&number);
                Piece::Part(number | pieces.map_or(0, |pieces| pieces.count) << 16)
            })
            .find(|piece| !requested.contains(piece))
    }

    pub(crate) fn add_outline(
        &mut self,
        header: Header,
        outline: Outline,
    ) -> Result<(), ImportError> {
        let Some(arriving) = &mut self.trust.arriving else {
            return Ok(());
        };
        if header.id() != arriving.checkpoint.id || outline.root() != Some(header.state_root) {
            return Err(ImportError::Invalid("another snapshot".into()));
        }
        if header.version != self.spec.version_at(header.slot) {
            self.outdated = true;
            return Err(ImportError::OtherRules);
        }
        // The same state can be cut in several ways, and parts of one do not fit another
        if (arriving.content.as_ref()).is_some_and(|(_, old)| *old != outline) {
            arriving.parts.clear();
        }
        // Pieces can only be checked together, so they have to come from one node
        arriving.pieces.clear();
        arriving.content = Some((header, outline));
        Ok(())
    }

    pub(crate) fn add_part(&mut self, number: u32, entries: Vec<Entry>) -> Result<(), ImportError> {
        let Some(arriving) = &mut self.trust.arriving else {
            return Ok(());
        };
        let Some((_, outline)) = &arriving.content else {
            return Ok(());
        };
        let (number, piece) = (number & 0xffff, number >> 16);
        let pieces = arriving.pieces.entry(number).or_default();
        if piece != pieces.count {
            return Ok(());
        }
        let len = encoded_len(&entries);
        pieces.count += 1;
        pieces.len += len;
        pieces.entries.extend(entries);
        // Whoever sends less than a piece has nothing left. To hash all of them each time
        // would take long
        let may_be_all = piece == 0 || len <= PIECE_LEN / 2;
        if !may_be_all || !outline.accepts(number, &pieces.entries) {
            let goes_on = len > PIECE_LEN / 2 && pieces.len <= MAX_COLLECTED && piece < 0xffff;
            if goes_on {
                return Ok(());
            }
            return Err(ImportError::Invalid("a wrong part of a snapshot".into()));
        }
        let pieces = arriving.pieces.remove(&number);
        let entries = pieces.map_or(Vec::new(), |pieces| pieces.entries);
        arriving.parts.insert(number, entries);
        if arriving.parts.len() == outline.len() as usize {
            self.finish_snapshot().map_err(ImportError::Storage)?;
        }
        Ok(())
    }

    /// Nobody has it. Goes on with blocks.
    pub(crate) fn give_up_snapshot(&mut self) {
        self.trust.arriving = None;
        self.trust.in_vain = true;
    }

    fn finish_snapshot(&mut self) -> Result<()> {
        let arriving = self.trust.arriving.take();
        let Some(Arriving { content, parts, .. }) = arriving else {
            return Ok(());
        };
        let (header, _) = content.context("the outline is missing")?;
        let state = rebuild(header.height, parts.into_values().flatten().collect())?;
        ensure!(
            state.root == header.state_root,
            "all parts are right, but the whole is not"
        );
        let mut memory = MemoryStore::default();
        memory.write(state.clone());
        let validators = validators_after(&self.spec, &header, &memory)?;
        let genesis = self.store.header(0)?.context("block 0 is missing")?;
        self.store.restore(&genesis, &header, &validators, state)?;
        self.store.keep_snapshot(header.height)?;
        self.tip = header;
        // Others may have voted with the same key in the blocks that are skipped
        self.forget_claim();
        self.listen_first();
        self.mempool = Mempool::default();
        self.proofs.clear();
        self.trust.outlines.clear();
        self.trust.misfits.clear();
        self.start_round(validators);
        Ok(())
    }

    /// The outline of an own snapshot, or `None` if there is no such snapshot.
    pub(crate) fn snapshot(&mut self, block: &Hash) -> Result<Option<(Header, Outline)>> {
        if let Some(known) = self.trust.outlines.get(block) {
            return Ok(Some(known.clone()));
        }
        // Or everybody who asks for it would make this node read the whole state again
        if self.trust.misfits.contains(block) {
            return Ok(None);
        }
        let heights = self.store.snapshots()?;
        let mut found = None;
        let mut ids = BTreeSet::new();
        for height in heights {
            // Older versions of this program have dropped some in browsers
            let Some(header) = self.store.header(height)? else {
                continue;
            };
            let id = header.id();
            ids.insert(id);
            if id == *block {
                found = Some(header);
            }
        }
        self.trust.outlines.retain(|id, _| ids.contains(id));
        self.trust.misfits.retain(|id| ids.contains(id));
        let Some(header) = found else {
            return Ok(None);
        };
        let outline = Outline::new(|first, last| self.store.entries(header.height, first, last))?;
        // An older version of this program does not know what it has to keep. If somebody
        // went back to one for a while, that is no reason to stop
        if outline.root() != Some(header.state_root) {
            self.trust.misfits.insert(*block);
            return Ok(None);
        }
        let snapshot = (header, outline);
        self.trust.outlines.insert(*block, snapshot.clone());
        Ok(Some(snapshot))
    }

    pub(crate) fn snapshot_part(
        &mut self,
        block: &Hash,
        number: u32,
    ) -> Result<Option<Vec<Entry>>> {
        let Some((header, outline)) = self.snapshot(block)? else {
            return Ok(None);
        };
        let Some((first, last)) = outline.range(number & 0xffff) else {
            return Ok(None);
        };
        let entries = self.store.entries(header.height, &first, &last)?;
        Ok(Some(piece(entries, number >> 16)))
    }
}

fn encoded_len(entries: &[Entry]) -> usize {
    entries
        .iter()
        .map(|(key, value)| key.len() + 4 + value.len())
        .sum()
}

/// What fits into one message. Older versions of this program know only piece 0, so that
/// one has all entries if possible. The last piece is a short one, or empty.
fn piece(entries: Vec<Entry>, number: u32) -> Vec<Entry> {
    if encoded_len(&entries) + MESSAGE_OVERHEAD <= MAX_MESSAGE_LEN {
        return if number == 0 { entries } else { Vec::new() };
    }
    let (mut at, mut len) = (0, 0);
    let mut found = Vec::new();
    for entry in entries {
        let own = encoded_len(std::slice::from_ref(&entry));
        if len > 0 && len + own > PIECE_LEN {
            (at, len) = (at + 1, 0);
        }
        if at > number {
            break;
        }
        len += own;
        if at == number {
            found.push(entry);
        }
    }
    found
}

/// Changes several times per day, at the same moment for everybody.
fn part_of_day(spec: &ChainSpec, slot: u64) -> u64 {
    slot / spec
        .staking_at(slot)
        .map_or(SLOTS, |rules| rules.period_slots * PERIODS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_give_the_whole_part_again() {
        for (count, value, pieces) in [
            (0, 9, 1),
            (5_000, 9, 1),
            (9_000, 9, 3),
            (7_500, 9, 3),
            (12_000, 9, 4),
        ] {
            let entry = |number: u32| ([number as u8; 32], vec![0; value]);
            let entries: Vec<Entry> = (0..count).map(entry).collect();
            let mut found = Vec::new();
            let mut number = 0;
            loop {
                let next = piece(entries.clone(), number);
                let len = encoded_len(&next);
                found.extend(next);
                number += 1;
                // As the receiver decides
                if (number == 1 && found.len() == entries.len()) || len <= PIECE_LEN / 2 {
                    break;
                }
            }
            assert!(found == entries);
            assert_eq!(number, pieces, "{count}");
        }
    }
}
