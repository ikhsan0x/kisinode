use std::collections::BTreeSet;

use anyhow::Result;
use kisi_core::{
    Transaction, TransactionError,
    block::{Block, Header},
    consensus::{Certificate, Vote},
    crypto::Hash,
    ledger::{BlockError, InvalidTransaction},
    staking::StakeError,
    state::{Entry, Outline},
};
use kisi_net::{Chain, ImportError, Message, NewProposal, Piece, Relevance, TransactionVerdict};

use crate::{MAX_PRIVATE_SECONDS, Node, Storage, SubmitError};

/// A node at one moment in time, as the network engine sees it.
pub struct ChainView<'a, S> {
    node: &'a mut Node<S>,
    /// Unix time in seconds.
    now: u64,
}

impl<'a, S: Storage> ChainView<'a, S> {
    /// `now` is the Unix time in seconds.
    pub fn at(node: &'a mut Node<S>, now: u64) -> Self {
        Self { node, now }
    }

    fn slot(&self) -> u64 {
        self.node.genesis().slot_at(self.now).unwrap_or(0)
    }

    /// The validators have accepted something that this node does not understand.
    fn outdated(&mut self) -> ImportError {
        self.node.outdated = true;
        ImportError::OtherRules
    }
}

impl<S: Storage> Chain for ChainView<'_, S> {
    fn genesis(&self) -> Hash {
        self.node.spec().hash()
    }

    fn rules(&self) -> Hash {
        self.node.spec().fingerprint(self.slot())
    }

    fn max_height(&self) -> u64 {
        // With the same tolerance for clocks as `check_final`
        self.slot() + 1
    }

    fn accepts_rules(&self, rules: &Hash) -> bool {
        // The message took a while, and no two clocks agree exactly
        let slot = self.slot();
        let mut near = slot.saturating_sub(1)..=slot + 1;
        near.any(|slot| self.node.spec().fingerprint(slot) == *rules)
    }

    fn tip(&self) -> &Header {
        self.node.tip()
    }

    fn header(&self, height: u64) -> Result<Option<Header>> {
        self.node.store().header(height)
    }

    fn block(&self, height: u64) -> Result<Option<Block>> {
        self.node.store().block(height)
    }

    fn block_with_id(&self, id: &Hash) -> Result<Option<Block>> {
        if let Some(block) = self.node.round.candidate(id) {
            return Ok(Some(block.clone()));
        }
        let tip = self.node.tip().height;
        for height in (tip.saturating_sub(2)..=tip).rev() {
            let header = self.header(height)?;
            if header.is_some_and(|header| header.id() == *id) {
                return self.block(height);
            }
        }
        Ok(None)
    }

    fn first_block(&self) -> Result<u64> {
        // Soon it will no longer have the older ones
        let first = self.node.wanted_snapshot().map(|wanted| wanted.height + 1);
        first.map_or_else(|| self.node.store().first_block(), Ok)
    }

    fn certified_tip(&self) -> Result<Option<(Header, Certificate)>> {
        // What it has may be false. Then nobody would talk to it
        if self.node.wanted_snapshot().is_some() {
            return Ok(None);
        }
        self.node.certified_tip()
    }

    fn certificate(&self, height: u64) -> Result<Option<Certificate>> {
        self.node.store().certificate(height)
    }

    fn check_final(
        &mut self,
        header: &Header,
        certificate: &Certificate,
    ) -> Result<(), ImportError> {
        // One slot of tolerance, since no two clocks agree exactly
        if header.slot.max(certificate.slot) > self.slot() + 1 {
            return Err(ImportError::Invalid("block from the future".into()));
        }
        self.node.check_certificate(header, certificate)?;
        let spec = self.node.spec();
        if header.version != spec.version_at(header.slot) {
            return Err(self.outdated());
        }
        Ok(())
    }

    fn import(
        &mut self,
        block: &Block,
        certificate: Option<&Certificate>,
    ) -> Result<(), ImportError> {
        if self.node.contradicts_checkpoint(&block.header) {
            return Err(ImportError::OtherBranch);
        }
        match self.node.import(block, certificate) {
            Ok(()) => Ok(()),
            Err(BlockError::Storage(error)) => Err(ImportError::Storage(error)),
            Err(BlockError::WrongParent) => Err(ImportError::OtherBranch),
            // The peer has changed the transactions
            Err(error @ BlockError::WrongRoot) => Err(ImportError::Invalid(error.to_string())),
            // More than two thirds of the validators found it valid
            Err(_) => Err(self.outdated()),
        }
    }

    fn tick(&mut self, behind: bool, connected: bool) -> Result<()> {
        self.node.notice_false_chain(self.now, connected);
        self.node.mempool().expire(self.now);
        let genesis = self.node.genesis();
        let Some(slot) = genesis.slot_at(self.now) else {
            return Ok(());
        };
        // The others need the second half of the slot to vote
        let elapsed = self.now.saturating_sub(genesis.slot_time(slot));
        let in_time = elapsed * 2 <= genesis.rules.slot_seconds;
        let outdated = self.node.is_outdated();
        self.node.tick(slot, in_time && !behind && !outdated)?;
        if behind || outdated {
            return Ok(());
        }
        self.node.do_duties(slot)
    }

    fn is_anchored(&self) -> bool {
        self.node.is_anchored()
    }

    fn doubt(&mut self) {
        self.node.doubt();
    }

    fn wanted_snapshot(&self) -> Option<Hash> {
        self.node.wanted_snapshot().map(|wanted| wanted.id)
    }

    fn next_piece(&self, requested: &BTreeSet<Piece>) -> Option<Piece> {
        self.node.next_piece(requested)
    }

    fn add_outline(&mut self, header: Header, outline: Outline) -> Result<(), ImportError> {
        self.node.add_outline(header, outline)
    }

    fn add_part(&mut self, number: u32, entries: Vec<Entry>) -> Result<(), ImportError> {
        self.node.add_part(number, entries)
    }

    fn give_up_snapshot(&mut self) {
        self.node.give_up_snapshot();
    }

    fn snapshot(&mut self, block: &Hash) -> Result<Option<(Header, Outline)>> {
        self.node.snapshot(block)
    }

    fn snapshot_part(&mut self, block: &Hash, number: u32) -> Result<Option<Vec<Entry>>> {
        self.node.snapshot_part(block, number)
    }

    fn check_proposal(&self, new: &NewProposal) -> Result<Relevance, ImportError> {
        self.node.check_proposal(new)
    }

    fn consider(&mut self, new: NewProposal, block: Block) -> Result<()> {
        self.node.consider(new, block)
    }

    fn vote(&mut self, vote: Vote) -> Result<Relevance, ImportError> {
        self.node.add_vote(vote)
    }

    fn round(&self) -> Vec<Message> {
        self.node.round.messages(self.node.tip().height + 1)
    }

    fn take_outbox(&mut self) -> Vec<Message> {
        std::mem::take(&mut self.node.outbox)
    }

    fn waiting(&self, id: &Hash) -> Option<&Transaction> {
        self.node.waiting_transaction(id)
    }

    fn waiting_ids(&self) -> Vec<Hash> {
        self.node.waiting_ids()
    }

    fn take_new_transactions(&mut self) -> Vec<Hash> {
        self.node.mempool().take_new()
    }

    fn submit(&mut self, tx: Transaction) -> Result<TransactionVerdict> {
        // Which key has to sign is then decided by transactions that wait, and the
        // peer may hold other ones than this node
        let rests_on_pool = tx.body.action.sponsor().is_some()
            || self.node.has_new_key(tx.body.sender)
            || tx.body.nonce > self.node.account(tx.body.sender)?.nonce;
        let result = self.node.submit(tx);
        verdict(result, rests_on_pool)
    }

    fn hidden(&self, id: &Hash) -> Option<&Transaction> {
        self.node.mempool.get(id)
    }

    fn own_private(&self) -> Vec<(Hash, u64)> {
        let own = self.node.mempool.own_private();
        own.map(|private| (private.id, private.until)).collect()
    }

    fn submit_private(&mut self, tx: Transaction, until: u64) -> Result<TransactionVerdict> {
        // Only those who build blocks need it. The clocks of two nodes differ a little
        let in_time = until > self.now && until <= self.now + MAX_PRIVATE_SECONDS + 30;
        let is_known = self.node.mempool.get(&tx.body.id()).is_some();
        if !self.node.is_validator() || !in_time || is_known {
            return Ok(TransactionVerdict::NotNeeded);
        }
        match self.node.submit_private(tx, until, false) {
            // The base fee may have risen since it was sent
            Err(SubmitError::Invalid(InvalidTransaction::FeeTooLow)) => {
                Ok(TransactionVerdict::NotNeeded)
            }
            result => verdict(result, true),
        }
    }
}

/// What the answer of the pool says about the peer that has sent the transaction.
/// `rests_on_pool` tells whether an honest one may think that the signature is right.
fn verdict(result: Result<Hash, SubmitError>, rests_on_pool: bool) -> Result<TransactionVerdict> {
    use InvalidTransaction as Invalid;
    match result {
        Ok(_) => Ok(TransactionVerdict::Accepted),
        Err(SubmitError::Invalid(Invalid::NonceTooHigh { .. })) => Ok(TransactionVerdict::TooEarly),
        Err(SubmitError::Invalid(Invalid::Stake(StakeError::InvalidProof))) => {
            Ok(TransactionVerdict::Invalid)
        }
        // Happens to honest nodes that are a block ahead or behind. One that already
        // knows a new account thinks that sending money there needs less gas
        Err(SubmitError::Invalid(
            Invalid::NonceTooLow { .. }
            | Invalid::InsufficientBalance
            | Invalid::GasLimitTooLow { .. }
            | Invalid::SponsorCannotPay
            | Invalid::Session(_)
            | Invalid::Malformed(TransactionError::NotSupported),
        ))
        | Err(SubmitError::Invalid(Invalid::Stake(_)))
        | Err(SubmitError::Pool(_)) => Ok(TransactionVerdict::NotNeeded),
        Err(SubmitError::Invalid(Invalid::Malformed(
            TransactionError::Signature(_)
            | TransactionError::MissingPublicKey
            | TransactionError::RedundantPublicKey
            | TransactionError::NoSession,
        ))) if rests_on_pool => Ok(TransactionVerdict::NotNeeded),
        Err(SubmitError::Invalid(_) | SubmitError::TooLargeForBlock) => {
            Ok(TransactionVerdict::Invalid)
        }
        Err(SubmitError::Storage(error)) => Err(error),
    }
}
