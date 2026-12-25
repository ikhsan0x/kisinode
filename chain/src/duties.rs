//! What a validator does for its stake besides voting: it tells once per period that
//! it is still there, and reports others that cheat.

use anyhow::Result;
use kisi_core::{
    Action, Address, Amount, Transaction, TransactionBody,
    ledger::{ApplyError, check_stake, required_gas},
    staking::{DoubleVote, StakeAction},
};

use crate::{Node, Storage, SubmitError, transfer::transaction_len};

/// Proofs that wait to be reported. A validator can only be punished once.
const MAX_PROOFS: usize = 32;

impl<S: Storage> Node<S> {
    /// Has to be called several times per second, but only while this node is up to
    /// date.
    pub(crate) fn do_duties(&mut self, slot: u64) -> Result<()> {
        let Some(rules) = self.spec.staking_at(slot) else {
            return Ok(());
        };
        // Everybody has the second half of a period, so that nobody who starts one
        // finds that the others were too late
        let time_to_check_in = slot % rules.period_slots >= rules.period_slots / 2;
        match &mut self.signer {
            Some(signer) if signer.last_duty < slot => signer.last_duty = slot,
            _ => return Ok(()),
        }
        for proof in std::mem::take(&mut self.proofs) {
            self.send_own(StakeAction::Report(Box::new(proof)))?;
        }
        if time_to_check_in {
            self.send_own(StakeAction::CheckIn)?;
        }
        Ok(())
    }

    pub(crate) fn keep_proof(&mut self, proof: DoubleVote) {
        let known = |other: &DoubleVote| other.validator == proof.validator;
        if self.signer.is_some() && self.proofs.len() < MAX_PROOFS && !self.proofs.iter().any(known)
        {
            self.proofs.push(proof);
        }
    }

    /// Queues a free transaction of this validator, unless it would be pointless.
    fn send_own(&mut self, action: StakeAction) -> Result<()> {
        let Some(signer) = &self.signer else {
            return Ok(());
        };
        let key = signer.key.public_key();
        let sender = Address::from_first_key(&key);
        let slot = self.next_slot();
        let wanted = (sender, Some(&key));
        match check_stake(&self.spec, &self.tip, &self.store, slot, wanted, &action) {
            Ok(()) => {}
            Err(ApplyError::Storage(error)) => return Err(error),
            Err(_) => return Ok(()),
        }
        let action = Action::Stake(action);
        let pending = self.pending(sender)?;
        // The account may have got another key since
        let replaced = pending.key.as_ref().is_some_and(|known| *known != key);
        if replaced || self.mempool.contains(sender, &action) {
            return Ok(());
        }
        let first = pending.key.is_none();
        let len = transaction_len(&action, first);
        let body = TransactionBody {
            chain_id: self.genesis().chain_id,
            nonce: pending.next_nonce,
            sender,
            gas_limit: required_gas(self.spec.rules_at(slot), &action, len),
            max_fee_per_gas: Amount::ZERO,
            max_tip_per_gas: Amount::ZERO,
            action,
        };
        let Some(signer) = &mut self.signer else {
            return Ok(());
        };
        let randomness = signer.randomness();
        let tx = Transaction::sign(body, &signer.key, first, &randomness);
        match self.submit(tx) {
            Err(SubmitError::Storage(error)) => Err(error),
            // Tries again in the next slot
            _ => Ok(()),
        }
    }
}
