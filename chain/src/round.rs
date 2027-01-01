//! Connects the voting rules in `kisi-consensus` with the blocks of a node.

use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use borsh::{BorshDeserialize, BorshSerialize};
use kisi_consensus::{Added, Decision, Memory, Polka, Voter};
use kisi_core::staking::DoubleVote;
use kisi_core::{
    Address, ValidatorSet,
    block::{Block, Header},
    consensus::{Ballot, Certificate, Proposal, Vote, VoteKind},
    crypto::{Hash, SecretKey, Signature, sha3_256},
    ledger::{
        BlockError, BlockResult, build_block_with, next_base_fee, validators_after, verify_block,
        verify_header,
    },
    randomness::Links,
};
use kisi_net::{ImportError, Message, NewProposal, Relevance};

use crate::{Device, Node, Storage, claim::Claim};

/// The vote on the next block, as this node sees it.
pub(crate) struct Round {
    voter: Voter<Signature>,
    validators: ValidatorSet,
    /// Fingerprint of the validators, which takes a while to compute.
    root: Hash,
    /// Blocks that may become final, with what they change. All were checked.
    candidates: BTreeMap<Hash, (Block, BlockResult)>,
    /// The newest one, for nodes that connect later.
    proposal: Option<NewProposal>,
}

/// Votes in the name of a validator.
pub(crate) struct Signer {
    pub key: SecretKey,
    seed: [u8; 32],
    signed: u64,
    /// The slot in which this program started.
    pub since: Option<u64>,
    pub guard: Guard,
    pub device: Device,
    /// Whether it does not check in anymore, see [`Node::leave`].
    pub leaving: bool,
    pub last_duty: u64,
}

/// What keeps two machines with the same key from voting against each other.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Guard {
    /// The operator. A node that has never voted also listens for a while, and this is
    /// `true` until then. See [`Node::vote_with`].
    Listening(bool),
    /// The chain. See [`Node::vote_carefully`].
    Claim,
}

impl Signer {
    /// Never the same twice, as long as the seed is new for every start.
    pub fn randomness(&mut self) -> [u8; 32] {
        self.signed += 1;
        sha3_256(&[&self.seed, &self.signed.to_le_bytes()])
    }
}

/// The stored form of everything a validator must not forget.
#[derive(BorshSerialize, BorshDeserialize)]
struct SavedBallot {
    height: u64,
    memory: Memory<Signature>,
    /// The block it is locked on. If all validators crash at the same moment,
    /// nobody else may have it, and they could never agree on anything again.
    block: Option<Block>,
}

/// Something that no honest validator does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Voted for two blocks in the same slot. The signatures prove it.
    DoubleVote {
        validator: Address,
        first: Box<Vote>,
        second: Box<Vote>,
    },
    /// Another machine votes with the key of this node. Both must stop at once, or
    /// they will vote against each other, and lose a part of the stake.
    SameKey,
    /// Proposed a block that breaks the rules.
    InvalidBlock {
        validator: Address,
        slot: u64,
        reason: String,
    },
}

/// Nobody reads more than a few of these.
const MAX_FAULTS: usize = 100;

impl Round {
    /// Votes with `key`, if there is one, and if it belongs to a validator.
    pub fn new(
        validators: ValidatorSet,
        key: Option<&SecretKey>,
        slot: u64,
        memory: Memory<Signature>,
    ) -> Self {
        let me = key.and_then(|key| validators.number_of(&key.public_key()));
        Self {
            voter: Voter::new(me, validators.weights().clone(), slot, memory),
            root: validators.root(),
            validators,
            candidates: BTreeMap::new(),
            proposal: None,
        }
    }

    pub fn slot(&self) -> u64 {
        self.voter.slot()
    }

    pub fn candidate(&self, id: &Hash) -> Option<&Block> {
        self.candidates.get(id).map(|(block, _)| block)
    }

    pub fn take_candidate(&mut self, id: &Hash) -> Option<(Block, BlockResult)> {
        self.candidates.remove(id)
    }

    /// Everything a validator that connects now may have missed.
    pub fn messages(&self, height: u64) -> Vec<Message> {
        let proposal = self.proposal.iter().cloned().map(Message::Proposal);
        let recent = self.voter.slot().saturating_sub(1);
        let votes = self.voter.votes().filter(|(_, slot, ..)| *slot >= recent);
        let votes = votes.map(|(kind, slot, validator, block, signature)| {
            let ballot = Ballot {
                height,
                slot,
                block,
            };
            Message::Vote(Vote {
                kind,
                ballot,
                validator,
                signature: signature.clone(),
            })
        });
        proposal.chain(votes).collect()
    }
}

fn polka(certificate: &Certificate, block: Hash) -> Polka<Signature> {
    Polka {
        slot: certificate.slot,
        block,
        votes: certificate.signatures.iter().cloned().collect(),
    }
}

fn certificate(slot: u64, votes: BTreeMap<u16, Signature>) -> Certificate {
    Certificate {
        slot,
        signatures: votes.into_iter().collect(),
    }
}

impl<S: Storage> Node<S> {
    /// Makes this node vote with `key` whenever it belongs to a validator.
    ///
    /// `seed` has to be random, and new for every start.
    ///
    /// The same key must never run on two nodes: they could vote against each other.
    /// People do it anyway when they move to another machine, so a node that has never
    /// voted only listens for a while. See [`Fault::SameKey`].
    pub fn vote_with(&mut self, key: SecretKey, seed: [u8; 32]) -> Result<()> {
        // Not even after a restart, as long as it has never given a vote
        let listening = self.store().ballot()?.is_none();
        self.begin_to_vote(key, seed, Guard::Listening(listening), Device::Server)
    }

    pub(crate) fn begin_to_vote(
        &mut self,
        key: SecretKey,
        seed: [u8; 32],
        guard: Guard,
        device: Device,
    ) -> Result<()> {
        let signer = Signer {
            key,
            seed,
            signed: 0,
            since: None,
            guard,
            device,
            leaving: false,
            last_duty: 0,
        };
        let next = self.tip().height + 1;
        let saved = self.store().ballot()?;
        let saved = saved.map(|bytes| borsh::from_slice::<SavedBallot>(&bytes));
        let saved = saved.transpose().context("the stored votes are damaged")?;
        // Votes on earlier blocks do not matter anymore
        let saved = saved.filter(|saved| saved.height >= next);
        let mut memory = Memory::default();
        let mut locked = None;
        if let Some(saved) = saved {
            ensure!(
                saved.height == next,
                "this validator has already voted on block {}, but only has {}",
                saved.height,
                next - 1
            );
            (memory, locked) = (saved.memory, saved.block);
        }
        self.signer = Some(signer);
        let validators = validators_after(&self.spec, &self.tip, &self.store)?;
        self.begin_round(validators, memory);
        if let Some(block) = locked {
            let update = verify_block(&self.spec, &self.tip, &self.store, &block)
                .context("the block this validator voted for is damaged")?;
            self.add_candidate(block, update);
        }
        Ok(())
    }

    /// For [`Fault::SameKey`]. The node only follows the others from then on.
    pub fn stop_voting(&mut self) -> Result<()> {
        self.signer = None;
        self.restart_round()
    }

    /// Forgets that this node has already made sure of being the only one with its key,
    /// as if it had just been started.
    pub(crate) fn listen_first(&mut self) {
        if let Some(signer) = &mut self.signer {
            signer.since = None;
            if let Guard::Listening(listening) = &mut signer.guard {
                *listening = true;
            }
        }
    }

    /// Whether this validator waits until it can be sure to be the only one with its
    /// key.
    pub fn is_listening(&self) -> bool {
        let mut guards = self.signer.iter().map(|signer| signer.guard);
        self.round.validators.is_elected() && guards.any(|guard| guard == Guard::Listening(true))
    }

    /// Whether nothing speaks against voting with the key of this node.
    pub(crate) fn may_vote(&self, validators: &ValidatorSet) -> bool {
        match self.signer.as_ref().map(|signer| signer.guard) {
            None => false,
            // Appointed validators have voted all the time
            Some(Guard::Listening(listening)) => !(listening && validators.is_elected()),
            Some(Guard::Claim) => self.claim.as_ref().is_some_and(Claim::holds),
        }
    }

    /// Begins to decide on the block after the tip, without having voted before.
    pub(crate) fn start_round(&mut self, validators: ValidatorSet) {
        self.begin_round(validators, Memory::default());
    }

    fn restart_round(&mut self) -> Result<()> {
        let validators = validators_after(&self.spec, &self.tip, &self.store)?;
        self.start_round(validators);
        Ok(())
    }

    fn begin_round(&mut self, validators: ValidatorSet, memory: Memory<Signature>) {
        let may_vote = self.may_vote(&validators);
        let key = self.signer.as_ref().filter(|_| may_vote);
        let key = key.map(|signer| &signer.key);
        self.round = Round::new(validators, key, self.round.slot(), memory);
    }

    /// Everybody votes at least once per period, since the check-ins make blocks.
    fn listen(&mut self, slot: u64) -> Result<()> {
        let Some(signer) = &mut self.signer else {
            return Ok(());
        };
        let since = *signer.since.get_or_insert(slot);
        let period = self.spec.staking_at(slot).map(|rules| rules.period_slots);
        let is_over = slot > since.saturating_add(period.unwrap_or(0) * 3 / 2);
        if signer.guard == Guard::Listening(true) && is_over {
            signer.guard = Guard::Listening(false);
            // Appointed validators have voted all the time, and must not forget it
            if self.round.validators.is_elected() {
                self.restart_round()?;
            }
        }
        Ok(())
    }

    /// Whether somebody else voted with the key of this node.
    fn is_from_same_key(&self, vote: &Vote) -> bool {
        let Some(signer) = &self.signer else {
            return false;
        };
        let me = self.round.validators.number_of(&signer.key.public_key());
        let slot = vote.ballot.slot;
        // Older ones may be from before a crash
        me == Some(vote.validator)
            && signer.since.is_some_and(|since| slot > since)
            && !self
                .round
                .voter
                .votes()
                .any(|(kind, s, number, _, signature)| {
                    (kind, s, number) == (vote.kind, slot, vote.validator)
                        && *signature == vote.signature
                })
    }

    fn add_candidate(&mut self, block: Block, result: BlockResult) {
        let id = block.header.id();
        self.round.voter.add_block(id);
        self.round.candidates.insert(id, (block, result));
    }

    /// Has to be called several times per second. `slot` is the current one, and
    /// `may_propose` is false if a proposal would come too late or be pointless.
    pub fn tick(&mut self, slot: u64, may_propose: bool) -> Result<()> {
        self.listen(slot)?;
        let round = &mut self.round;
        if slot > round.voter.slot() {
            round.voter.start_slot(slot);
            let voter = &round.voter;
            round.candidates.retain(|id, _| voter.needs(id));
            // A proposal may have come early
            self.decide()?;
        }
        let round = &self.round;
        let my_turn = self.signer.as_ref().is_some_and(|signer| {
            let proposer = round.validators.proposer(slot);
            round.validators.number_of(&signer.key.public_key()) == Some(proposer)
        });
        if may_propose && my_turn && slot == round.voter.slot() && round.voter.may_propose() {
            self.propose(slot)?;
        }
        Ok(())
    }

    fn propose(&mut self, slot: u64) -> Result<()> {
        let polka = self.round.voter.valid().cloned();
        let id = match &polka {
            Some(polka) => polka.block,
            None => match self.build(slot)? {
                Some(id) => id,
                None => return Ok(()),
            },
        };
        let ballot = Ballot {
            height: self.tip.height + 1,
            slot,
            block: id,
        };
        let polka = polka.map(|polka| certificate(polka.slot, polka.votes));
        let signer = self.signer.as_mut().context("only validators propose")?;
        let randomness = signer.randomness();
        let network = self.spec.hash();
        let proposal = Proposal::sign(ballot, polka, &network, &signer.key, &randomness);
        let block = self.round.candidate(&id).context("the block is missing")?;
        let message = NewProposal::new(proposal.clone(), block);
        self.outbox.push(Message::Proposal(message.clone()));
        self.add_proposal(&proposal, message);
        self.decide()
    }

    /// Builds a new block from the waiting transactions, if there are any or if the
    /// block would make a call by itself.
    fn build(&mut self, slot: u64) -> Result<Option<Hash>> {
        if slot <= self.tip.slot || self.mempool.len() == 0 && !self.has_due_calls(slot)? {
            return Ok(None);
        }
        let base_fee = next_base_fee(&self.spec, &self.tip, slot);
        let candidates = self.mempool.best(base_fee);
        let link = self.own_link(slot)?;
        let new = build_block_with(&self.spec, &self.tip, &self.store, slot, link, candidates)?;
        for (id, _) in &new.rejected {
            self.mempool.remove(id);
        }
        if new.block.transactions.is_empty() && new.result.automatic.is_none() {
            return Ok(None);
        }
        let id = new.block.header.id();
        self.add_candidate(new.block, new.result);
        Ok(Some(id))
    }

    /// The secret that a block of this validator has to show, if it owes one.
    fn own_link(&self, slot: u64) -> Result<Option<Hash>> {
        let Some(signer) = self.signer.as_ref().filter(|_| self.spec.extended_at(slot)) else {
            return Ok(None);
        };
        let me = Address::from_first_key(&signer.key.public_key());
        let shown = self.ledger().links(me)?;
        Ok(shown.map(|shown| {
            let links = Links::new(&signer.key, &self.spec.hash(), shown.period);
            links.reveal(shown.left)
        }))
    }

    fn add_proposal(&mut self, proposal: &Proposal, message: NewProposal) {
        let ballot = &proposal.ballot;
        let polka = proposal.polka.as_ref().map(|c| polka(c, ballot.block));
        let voter = &mut self.round.voter;
        voter.add_proposal(ballot.slot, ballot.block, polka);
        self.round.proposal = Some(message);
    }

    /// Checks everything about a proposal that does not need its transactions.
    pub(crate) fn check_proposal(&self, new: &NewProposal) -> Result<Relevance, ImportError> {
        let invalid = |reason: String| Err(ImportError::Invalid(reason));
        let NewProposal {
            header, proposal, ..
        } = new;
        let ballot = &proposal.ballot;
        let voter = &self.round.voter;
        match self.relevance(ballot.height) {
            Relevance::New
                if !voter.accepts(ballot.slot)
                    || voter.has_proposal(ballot.slot)
                    || self.contradicts_checkpoint(header) =>
            {
                return Ok(Relevance::NotNeeded);
            }
            Relevance::New => {}
            other => return Ok(other),
        }
        if header.id() != ballot.block || header.height != ballot.height {
            return invalid("the proposal is about another block".into());
        }
        if let Err(error) = proposal.verify(&self.spec.hash(), &self.round.validators) {
            return invalid(error.to_string());
        }
        // A new block belongs to the slot of its proposal. An older one needs a
        // reason to come back
        let timely = match &proposal.polka {
            None => header.slot == ballot.slot,
            Some(polka) => header.slot <= polka.slot && polka.slot < ballot.slot,
        };
        if !timely {
            return invalid("the block belongs to another slot".into());
        }
        match verify_header(&self.spec, &self.tip, &self.round.validators, header) {
            Ok(()) => Ok(Relevance::New),
            // Either node may be outdated. A final block will prove which one
            Err(BlockError::WrongVersion { .. } | BlockError::WrongValidators) => {
                Ok(Relevance::NotNeeded)
            }
            Err(error) => invalid(error.to_string()),
        }
    }

    /// Votes on a proposal that passed [`Node::check_proposal`].
    pub(crate) fn consider(&mut self, new: NewProposal, block: Block) -> Result<()> {
        let ballot = new.proposal.ballot;
        if self.round.candidate(&ballot.block).is_none() {
            match verify_block(&self.spec, &self.tip, &self.store, &block) {
                Ok(update) => self.add_candidate(block, update),
                Err(BlockError::Storage(error)) => return Err(error),
                // Still counts as the proposal of this slot. Otherwise the
                // validator could keep everyone busy with one after the other
                Err(error) => self.report(Fault::InvalidBlock {
                    validator: self.round.validators.proposer_address(ballot.slot),
                    slot: ballot.slot,
                    reason: error.to_string(),
                }),
            }
        }
        let proposal = new.proposal.clone();
        self.add_proposal(&proposal, new);
        self.decide()
    }

    pub(crate) fn add_vote(&mut self, vote: Vote) -> Result<Relevance, ImportError> {
        let Ballot {
            height,
            slot,
            block,
        } = vote.ballot;
        let same_key = self.is_from_same_key(&vote);
        let voter = &self.round.voter;
        match self.relevance(height) {
            Relevance::New if same_key && voter.accepts(slot) => {}
            Relevance::New
                if !voter.accepts(slot)
                    || voter.has_vote(vote.kind, slot, vote.validator, &block) =>
            {
                return Ok(Relevance::NotNeeded);
            }
            Relevance::New => {}
            other => return Ok(other),
        }
        vote.verify(&self.spec.hash(), &self.round.validators)
            .map_err(|error| ImportError::Invalid(error.to_string()))?;
        if same_key {
            self.report(Fault::SameKey);
            return Ok(Relevance::NotNeeded);
        }
        let signature = vote.signature.clone();
        let added = self
            .round
            .voter
            .add_vote(vote.kind, slot, vote.validator, block, signature);
        match added {
            Added::New => {
                self.decide().map_err(ImportError::Storage)?;
                Ok(Relevance::New)
            }
            Added::Known => Ok(Relevance::NotNeeded),
            Added::Conflict(other, signature) => {
                let mut first = vote.clone();
                (first.ballot.block, first.signature) = (other, signature);
                let key = self.round.validators.key(vote.validator);
                let validator = Address::from_first_key(key.expect("the vote is valid"));
                if let Some(proof) = DoubleVote::new(validator, &first, &vote) {
                    self.keep_proof(proof);
                }
                self.report(Fault::DoubleVote {
                    validator,
                    first: first.into(),
                    second: vote.into(),
                });
                Ok(Relevance::NotNeeded)
            }
        }
    }

    /// Whether messages about this height matter now.
    fn relevance(&self, height: u64) -> Relevance {
        match height.checked_sub(self.tip.height) {
            Some(1) => Relevance::New,
            // The others are one block ahead, which this node will have soon
            Some(2) => Relevance::Early,
            _ => Relevance::NotNeeded,
        }
    }

    /// Does what the votes allow: vote, or store the block that is final now.
    ///
    /// The outbox is only sent after this has returned, so everything in it is
    /// stored by then.
    fn decide(&mut self) -> Result<()> {
        let height = self.tip.height + 1;
        let network = self.spec.hash();
        let mut voted = false;
        while let Some(decision) = self.round.voter.decide() {
            match decision {
                Decision::Vote { kind, slot, block } => {
                    let signer = self.signer.as_mut().context("only validators vote")?;
                    let me = self.round.validators.number_of(&signer.key.public_key());
                    let me = me.context("only validators vote")?;
                    let ballot = Ballot {
                        height,
                        slot,
                        block,
                    };
                    let randomness = signer.randomness();
                    let vote = Vote::sign(kind, ballot, &network, (me, &signer.key), &randomness);
                    let signature = vote.signature.clone();
                    self.round.voter.add_vote(kind, slot, me, block, signature);
                    self.outbox.push(Message::Vote(vote));
                    voted = true;
                }
                Decision::Final {
                    slot,
                    block,
                    precommits,
                } => {
                    let candidate = self.round.take_candidate(&block);
                    let (block, result) = candidate.context("a final block is missing")?;
                    self.append(&block, Some(&certificate(slot, precommits)), result)?;
                    // Replaces the ballot: nobody votes on this height again
                    return Ok(());
                }
            }
        }
        if voted { self.save_ballot() } else { Ok(()) }
    }

    fn save_ballot(&mut self) -> Result<()> {
        let memory = self.round.voter.memory().clone();
        let locked = memory.lock.as_ref();
        let ballot = SavedBallot {
            height: self.tip.height + 1,
            block: locked.and_then(|lock| self.round.candidate(&lock.block).cloned()),
            memory,
        };
        self.store.save_ballot(&borsh::to_vec(&ballot)?)
    }

    pub(crate) fn report(&mut self, fault: Fault) {
        if self.faults.len() < MAX_FAULTS && !self.faults.contains(&fault) {
            self.faults.push(fault);
        }
    }

    /// What validators did wrong since the last call.
    pub fn take_faults(&mut self) -> Vec<Fault> {
        std::mem::take(&mut self.faults)
    }

    /// Whether this node itself decides on the next block.
    pub fn is_validator(&self) -> bool {
        let signer = self.signer.as_ref();
        signer.is_some_and(|signer| {
            let key = signer.key.public_key();
            self.round.validators.number_of(&key).is_some()
        })
    }

    /// Id of the block that is being decided, if there is one.
    pub fn round_block(&self) -> Option<Hash> {
        let proposal = self.round.proposal.as_ref();
        proposal.map(|new| new.proposal.ballot.block)
    }

    /// The validators that decide on the next block.
    pub fn validators(&self) -> &ValidatorSet {
        &self.round.validators
    }

    /// Checks that the certificate makes this block final. Works for any height, as
    /// long as the validators named in the header are known.
    pub(crate) fn check_certificate(
        &self,
        header: &Header,
        certificate: &Certificate,
    ) -> Result<(), ImportError> {
        if self.contradicts_checkpoint(header) {
            return Err(ImportError::OtherBranch);
        }
        let validators = self
            .validators_with_root(&header.validators_root)
            .ok_or(ImportError::UnknownValidators)?;
        let block = (header.height, header.id());
        certificate
            .verify(VoteKind::Precommit, block, &self.spec.hash(), validators)
            .map_err(|error| ImportError::Invalid(error.to_string()))
    }

    fn validators_with_root(&self, root: &Hash) -> Option<&ValidatorSet> {
        let current = &self.round.validators;
        if *root == self.round.root {
            return Some(current);
        }
        // Once others were elected, nobody may decide by appointment anymore, and
        // neither may those whom an upgrade has replaced. The keys of those people may
        // be in other hands by then
        let appointed = self.spec.appointed_from_with_root(self.tip.slot, root);
        appointed.filter(|_| !current.is_elected())
    }

    /// Everybody who could decide on this block, with their weights. Empty if that
    /// is not known anymore.
    pub fn electorate(&self, header: &Header) -> Result<Vec<(Address, u64)>> {
        let root = &header.validators_root;
        Ok(match self.spec.appointed_with_root(root) {
            Some(appointed) => appointed.members().collect(),
            None => self.store.electorate(root)?.unwrap_or_default(),
        })
    }
}
