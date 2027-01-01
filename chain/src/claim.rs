//! Lets a validator run where the same wallet may be open on several devices, and
//! where the storage can vanish: in browsers.
//!
//! The chain itself decides which device may vote. A key can check in only once per
//! period, and every device makes its check-ins a little different. So all devices
//! see whose check-in was included. Only that one votes once the key is elected
//! because of it, and it stops as soon as the check-in of another device follows.

use anyhow::Result;
use borsh::{BorshDeserialize, BorshSerialize};
use kisi_core::{
    Action, Address, ValidatorSet,
    block::Block,
    crypto::{Hash, SecretKey},
};

use crate::{Device, Fault, Node, Storage, round::Guard};

/// Enough for a check-in that arrives a period late.
const MAX_SENT: usize = 4;

/// What a device remembers about its check-ins. Losing it is safe, because then none
/// of them seems to be its own.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Claim {
    validator: Address,
    /// Ids of the newest check-ins that this device has sent.
    sent: Vec<Hash>,
    /// The last period that has one of them.
    accepted: Option<u64>,
    /// Whether this device votes for the validator now.
    holds: bool,
}

impl Claim {
    fn new(validator: Address) -> Self {
        Self {
            validator,
            sent: Vec::new(),
            accepted: None,
            holds: false,
        }
    }

    pub fn holds(&self) -> bool {
        self.holds
    }

    fn remember(&mut self, id: Hash) {
        self.sent.push(id);
        let old = self.sent.len().saturating_sub(MAX_SENT);
        self.sent.drain(..old);
    }

    /// Takes the next block into account. `period` is the one after it, and
    /// `elected` whether the validator decides from then on. Returns whether another
    /// device has checked in.
    fn follow(
        &mut self,
        period: u64,
        elected: bool,
        check_ins: impl Iterator<Item = Hash>,
    ) -> bool {
        // The first block of a period elects those who checked in before
        let won = self.accepted.is_some_and(|accepted| accepted + 1 == period);
        self.holds = elected && (self.holds || won);
        let mut others = false;
        for id in check_ins {
            if self.sent.contains(&id) {
                self.accepted = Some(period);
            } else {
                (self.accepted, self.holds, others) = (None, false, true);
            }
        }
        others
    }
}

/// How far a validator is that votes carefully.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Duty {
    /// Whether the key belongs to one of the validators that decide now.
    pub elected: bool,
    /// Whether this node votes with it. Another device may do that instead.
    pub votes: bool,
    /// Whether it has checked in, and so belongs to the validators of the next period.
    pub checked_in: bool,
    /// Whether another device has done that, so this one has to wait for one more
    /// election.
    pub elsewhere: bool,
    /// Whether it does not check in anymore, see [`Node::leave`].
    pub leaving: bool,
}

impl Duty {
    /// Whether nobody would miss this validator.
    pub fn is_free(&self) -> bool {
        !self.elected && !self.checked_in
    }
}

fn is_check_in(action: &Action) -> bool {
    matches!(action, Action::Stake(action) if action.is_check_in())
}

impl<S: Storage> Node<S> {
    /// Like [`Node::vote_with`], but safe even if other devices have the same key, or
    /// if this storage was empty a moment ago. Only votes after being elected because
    /// of a check-in from this device.
    pub fn vote_carefully(&mut self, key: SecretKey, seed: [u8; 32], device: Device) -> Result<()> {
        let validator = Address::from_first_key(&key.public_key());
        self.claim.take_if(|claim| claim.validator != validator);
        self.claim.get_or_insert_with(|| Claim::new(validator));
        self.begin_to_vote(key, seed, Guard::Claim, device)
    }

    /// Starts again like a device that has never checked in, after blocks were skipped.
    pub(crate) fn forget_claim(&mut self) {
        let careful = self.signer.as_ref().filter(|s| s.guard == Guard::Claim);
        let me = careful.map(|s| Address::from_first_key(&s.key.public_key()));
        self.claim = me.map(Claim::new);
    }

    /// Stops to check in, so that this validator is not elected again. It still has to
    /// vote until [`Duty::is_free`], or its votes will be missing.
    pub fn leave(&mut self) {
        self.set_leaving(true);
    }

    /// Changes its mind after [`Node::leave`].
    pub fn stay(&mut self) {
        self.set_leaving(false);
    }

    fn set_leaving(&mut self, leaving: bool) {
        if let Some(signer) = &mut self.signer {
            signer.leaving = leaving;
        }
    }

    /// `None` if this node has no key to vote with.
    pub fn duty(&self) -> Result<Option<Duty>> {
        let Some(signer) = &self.signer else {
            return Ok(None);
        };
        let me = Address::from_first_key(&signer.key.public_key());
        let waiting = self.mempool.checks_in(me);
        let present = self.is_present(me)?;
        let period = self.ledger().staking()?.map(|overview| overview.period);
        let own = self.claim.as_ref().and_then(|claim| claim.accepted);
        Ok(Some(Duty {
            elected: self.is_validator(),
            votes: self.is_validator() && self.may_vote(self.validators()),
            checked_in: waiting || present,
            elsewhere: present && signer.guard == Guard::Claim && own != period,
            leaving: signer.leaving,
        }))
    }

    fn is_present(&self, validator: Address) -> Result<bool> {
        let ledger = self.ledger();
        let Some(overview) = ledger.staking()? else {
            return Ok(false);
        };
        let validator = ledger.validator(validator)?;
        Ok(validator.is_some_and(|validator| validator.checked_in == overview.period))
    }

    /// Whether the validator is active, but this device may not vote for it.
    pub(crate) fn is_newcomer(&self) -> bool {
        self.is_validator() && !self.may_vote(self.validators())
    }

    /// Whether the network counts on votes from this storage, although nobody has
    /// given the key to this node yet.
    pub fn is_missed(&self) -> Result<bool> {
        let claim = self.claim.as_ref().filter(|_| self.signer.is_none());
        let Some(claim) = claim else {
            return Ok(false);
        };
        let checked_in = claim.accepted.is_some() && self.is_present(claim.validator)?;
        Ok(claim.holds || checked_in)
    }

    /// Has to see every block before this node votes on the next one, even while it
    /// has no key.
    pub(crate) fn follow_claim(&mut self, block: &Block, next: &ValidatorSet) -> Result<()> {
        let Some(mut claim) = self.claim.clone() else {
            return Ok(());
        };
        let Some(overview) = self.ledger().staking()? else {
            return Ok(());
        };
        let elected =
            next.is_elected() && next.addresses().any(|address| address == claim.validator);
        let bodies = block.transactions.iter().map(|tx| &tx.body);
        let own = bodies.filter(|b| b.sender == claim.validator && is_check_in(&b.action));
        let ids: Vec<Hash> = own.map(|body| body.id()).collect();
        let others = claim.follow(overview.period, elected, ids.into_iter());
        // Older blocks tell nothing about what is going on now
        let slot = block.header.slot;
        let is_news = |since: Option<u64>| since.is_some_and(|since| slot > since);
        if others && self.signer.as_ref().is_some_and(|s| is_news(s.since)) {
            self.report(Fault::SameKey);
        }
        self.keep_claim(claim)
    }

    /// Has to be called before a check-in leaves this machine.
    pub(crate) fn claim_check_in(&mut self, id: Hash) -> Result<()> {
        let Some(mut claim) = self.claim.clone() else {
            return Ok(());
        };
        claim.remember(id);
        self.keep_claim(claim)
    }

    fn keep_claim(&mut self, claim: Claim) -> Result<()> {
        if self.claim.as_ref() != Some(&claim) {
            self.store.save_claim(&borsh::to_vec(&claim)?)?;
            self.claim = Some(claim);
        }
        Ok(())
    }
}

/// Reads what [`Storage::save_claim`] has stored. Anything unreadable is as good as
/// nothing.
pub(crate) fn read(saved: Option<Vec<u8>>) -> Option<Claim> {
    borsh::from_slice(&saved?).ok()
}
