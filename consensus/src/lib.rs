//! Decides when a validator votes, and when a block is final.
//!
//! The rules are those of Tendermint, adapted to slots that follow the clock. See
//! docs/CONSENSUS.md for the rules and why they are safe.
//!
//! Like `kisi-net`, this crate has no clock, no network and no storage. It does
//! not even check signatures or blocks: the caller does that first and only
//! passes on what is valid. That keeps the rules small enough to try out every
//! possible order of events, see `exhaustive.rs`.

#[cfg(all(test, not(target_arch = "wasm32")))]
mod exhaustive;

use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use kisi_core::{Weights, consensus::VoteKind, crypto::Hash};

/// Votes older than this many slots no longer count. Late ones are still useful,
/// because they can complete a certificate.
const KEPT_SLOTS: u64 = 8;

/// Prevotes of validators with more than two thirds of the weight for one block in
/// one slot.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct Polka<S> {
    pub slot: u64,
    pub block: Hash,
    /// Signatures by number of the validator. None of them could be left out.
    pub votes: BTreeMap<u16, S>,
}

/// What a validator must never forget. It has to be on the disk before any vote
/// leaves the machine. Otherwise a validator that crashes could vote for another
/// block after it restarts, and help to make two blocks final.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct Memory<S> {
    /// Slot and block of the newest prevote.
    pub prevote: Option<(u64, Hash)>,
    /// The block that this validator has precommitted to, and why it was allowed
    /// to. The slot is the one of the newest precommit.
    pub lock: Option<Polka<S>>,
}

impl<S> Default for Memory<S> {
    fn default() -> Self {
        Self {
            prevote: None,
            lock: None,
        }
    }
}

/// Something that the caller has to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision<S> {
    /// Sign this vote and pass it back with [`Voter::add_vote`]. Send it to the
    /// others only after [`Voter::memory`] was stored.
    Vote {
        kind: VoteKind,
        slot: u64,
        block: Hash,
    },
    /// The block is final. This voter has done its work, and the next height
    /// needs a new one.
    Final {
        slot: u64,
        block: Hash,
        precommits: BTreeMap<u16, S>,
    },
}

/// What happened to a vote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Added<S> {
    New,
    /// Seen before, or from a slot that no longer matters.
    Known,
    /// The validator has voted for another block in the same slot, which no honest
    /// one does. Contains that block and the signature.
    Conflict(Hash, S),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Proposed {
    block: Hash,
    /// Slot of the polka that came with it.
    polka: Option<u64>,
}

/// Everything one node knows about the vote on the next block.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Voter<S> {
    /// Number of this validator, or `None` for a node that only watches.
    me: Option<u16>,
    weights: Weights,
    slot: u64,
    memory: Memory<S>,
    /// Newest polka for a block that this node has. Whoever proposes next has to
    /// propose this block again.
    valid: Option<Polka<S>>,
    /// Blocks that this node has and found valid.
    blocks: BTreeSet<Hash>,
    /// First proposal of each slot.
    proposals: BTreeMap<u64, Proposed>,
    votes: BTreeMap<(u64, VoteKind), BTreeMap<u16, (Hash, S)>>,
}

impl<S: Clone> Voter<S> {
    /// Starts to decide on one height. `memory` is what was stored for this
    /// height, if anything. The block it is locked on has to be added again.
    pub fn new(me: Option<u16>, weights: Weights, slot: u64, memory: Memory<S>) -> Self {
        Self {
            me,
            weights,
            slot,
            valid: memory.lock.clone(),
            memory,
            blocks: BTreeSet::new(),
            proposals: BTreeMap::new(),
            votes: BTreeMap::new(),
        }
    }

    pub fn slot(&self) -> u64 {
        self.slot
    }

    pub fn memory(&self) -> &Memory<S> {
        &self.memory
    }

    /// The block that has to be proposed again, if any.
    pub fn valid(&self) -> Option<&Polka<S>> {
        self.valid.as_ref()
    }

    /// Whether this block may still become final here. The caller can forget all
    /// others.
    pub fn needs(&self, block: &Hash) -> bool {
        let polkas = [&self.valid, &self.memory.lock].into_iter().flatten();
        polkas.map(|polka| polka.block).any(|b| b == *block)
            || self.proposals.values().any(|p| p.block == *block)
    }

    /// Moves on to a later slot. Never goes back, even if the clock does.
    pub fn start_slot(&mut self, slot: u64) {
        if slot > self.slot {
            self.slot = slot;
            let oldest = slot.saturating_sub(KEPT_SLOTS);
            self.votes = self.votes.split_off(&(oldest, VoteKind::Prevote));
            self.proposals = self.proposals.split_off(&oldest);
            let mut blocks = std::mem::take(&mut self.blocks);
            blocks.retain(|block| self.needs(block));
            self.blocks = blocks;
        }
    }

    /// Whether messages about this slot matter. Allows one slot into the future,
    /// since no two clocks agree exactly.
    pub fn accepts(&self, slot: u64) -> bool {
        slot.saturating_add(KEPT_SLOTS) >= self.slot && slot <= self.slot.saturating_add(1)
    }

    /// Whether a proposal for this slot has already arrived.
    pub fn has_proposal(&self, slot: u64) -> bool {
        self.proposals.contains_key(&slot)
    }

    /// Whether this validator can still propose in the current slot. The caller
    /// has to know whose turn it is.
    pub fn may_propose(&self) -> bool {
        // The own proposal is always followed by a prevote. After a crash, that
        // one tells that there was a proposal
        self.me.is_some() && !self.has_proposal(self.slot) && self.is_after_prevote(self.slot)
    }

    fn is_after_prevote(&self, slot: u64) -> bool {
        self.memory.prevote.is_none_or(|(last, _)| slot > last)
    }

    /// Adds a block that was checked and is valid.
    pub fn add_block(&mut self, block: Hash) {
        self.blocks.insert(block);
    }

    /// Adds a proposal of the validator whose turn it was. Only the first one of
    /// each slot counts. Its block has to be added before.
    pub fn add_proposal(&mut self, slot: u64, block: Hash, polka: Option<Polka<S>>) {
        if !self.accepts(slot) || self.has_proposal(slot) {
            return;
        }
        let polka = polka.filter(|polka| polka.block == block && polka.slot < slot);
        let proposed = Proposed {
            block,
            polka: polka.as_ref().map(|polka| polka.slot),
        };
        self.proposals.insert(slot, proposed);
        if let Some(polka) = polka {
            self.consider(polka);
        }
    }

    /// Whether exactly this vote is already here. Saves the caller from checking
    /// its signature again.
    pub fn has_vote(&self, kind: VoteKind, slot: u64, validator: u16, block: &Hash) -> bool {
        let vote = self
            .votes
            .get(&(slot, kind))
            .and_then(|v| v.get(&validator));
        vote.is_some_and(|(known, _)| known == block)
    }

    pub fn add_vote(
        &mut self,
        kind: VoteKind,
        slot: u64,
        validator: u16,
        block: Hash,
        signature: S,
    ) -> Added<S> {
        if !self.accepts(slot) {
            return Added::Known;
        }
        let votes = self.votes.entry((slot, kind)).or_default();
        match votes.get(&validator) {
            None => {
                votes.insert(validator, (block, signature));
                Added::New
            }
            Some((earlier, _)) if *earlier == block => Added::Known,
            Some((earlier, signature)) => Added::Conflict(*earlier, signature.clone()),
        }
    }

    /// All votes that others may still need: kind, slot, validator, block and
    /// signature.
    pub fn votes(&self) -> impl Iterator<Item = (VoteKind, u64, u16, Hash, &S)> {
        self.votes.iter().flat_map(|((slot, kind), votes)| {
            let votes = votes.iter();
            votes.map(|(validator, (block, s))| (*kind, *slot, *validator, *block, s))
        })
    }

    /// Call this after every change, until it returns `None`.
    pub fn decide(&mut self) -> Option<Decision<S>> {
        for (block, slot, polka) in self.majorities(VoteKind::Prevote) {
            self.consider(Polka {
                slot,
                block,
                votes: polka,
            });
        }
        if self.me.is_some() {
            if let Some(block) = self.prevote() {
                self.memory.prevote = Some((self.slot, block));
                return Some(Decision::Vote {
                    kind: VoteKind::Prevote,
                    slot: self.slot,
                    block,
                });
            }
            if let Some(polka) = self.precommit() {
                let block = polka.block;
                self.memory.lock = Some(polka);
                return Some(Decision::Vote {
                    kind: VoteKind::Precommit,
                    slot: self.slot,
                    block,
                });
            }
        }
        let decided = self.majorities(VoteKind::Precommit).pop();
        decided.map(|(block, slot, precommits)| Decision::Final {
            slot,
            block,
            precommits,
        })
    }

    /// The block to prevote for now, if any.
    fn prevote(&self) -> Option<Hash> {
        let proposed = self.proposals.get(&self.slot)?;
        let allowed = match &self.memory.lock {
            None => true,
            Some(lock) => {
                // Somebody else has seen enough prevotes for another block since.
                // Then the locked one cannot have become final
                lock.block == proposed.block || proposed.polka.is_some_and(|slot| slot >= lock.slot)
            }
        };
        // Never twice in a slot, nor in an older one
        let first = self.is_after_prevote(self.slot);
        (allowed && first && self.blocks.contains(&proposed.block)).then_some(proposed.block)
    }

    /// The polka that allows a precommit now, if any.
    fn precommit(&self) -> Option<Polka<S>> {
        let polka = self.valid.as_ref().filter(|v| v.slot == self.slot)?;
        let locked_before = self.memory.lock.as_ref().is_none_or(|l| l.slot < self.slot);
        let prevoted_before = self
            .memory
            .prevote
            .is_none_or(|(last, _)| last <= self.slot);
        (locked_before && prevoted_before).then(|| polka.clone())
    }

    fn consider(&mut self, polka: Polka<S>) {
        let newer = self.valid.as_ref().is_none_or(|v| v.slot < polka.slot);
        if newer && self.blocks.contains(&polka.block) {
            self.valid = Some(polka);
        }
    }

    /// Blocks that this node has and that enough validators voted for in one slot.
    fn majorities(&self, wanted: VoteKind) -> Vec<(Hash, u64, BTreeMap<u16, S>)> {
        let mut found = Vec::new();
        for ((slot, kind), votes) in &self.votes {
            if *kind != wanted {
                continue;
            }
            let mut blocks: BTreeMap<Hash, Vec<u16>> = BTreeMap::new();
            for (validator, (block, _)) in votes {
                blocks.entry(*block).or_default().push(*validator);
            }
            for (block, voters) in blocks {
                if !self.blocks.contains(&block) {
                    continue;
                }
                if let Some(chosen) = self.weights.majority(voters.into_iter()) {
                    let signatures = chosen.into_iter().map(|n| (n, votes[&n].1.clone()));
                    found.push((block, *slot, signatures.collect()));
                }
            }
        }
        found
    }
}
