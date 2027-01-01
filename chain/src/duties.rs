//! What a validator does for its stake besides voting: it tells once per period that
//! it is still there, and reports others that cheat.

use anyhow::Result;
use kisi_core::{
    Action, Address, Amount, Transaction, TransactionBody,
    ledger::{ApplyError, check_stake, required_gas},
    randomness::Links,
    staking::{DoubleVote, StakeAction},
};

use crate::{
    Node, Storage, SubmitError,
    round::Guard,
    transfer::{Witness, transaction_len},
};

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
        let period = rules.period_slots;
        let mut from = period / 2;
        if self.is_newcomer() {
            // The device that votes already goes first, and keeps its place
            from += period / 8;
        }
        let time_to_check_in = slot % period >= from;
        let leaving = match &mut self.signer {
            Some(signer) if signer.last_duty < slot => {
                signer.last_duty = slot;
                signer.leaving
            }
            _ => return Ok(()),
        };
        // Kept until the chain has no more use for them, since a report can get lost
        for proof in std::mem::take(&mut self.proofs) {
            if self.send_own(StakeAction::Report(Box::new(proof.clone())))? {
                self.proofs.push(proof);
            }
        }
        if time_to_check_in && !leaving {
            let action = self.check_in(slot)?;
            self.send_own(action)?;
        }
        Ok(())
    }

    /// What a check-in in this slot looks like.
    fn check_in(&self, slot: u64) -> Result<StakeAction> {
        let overview = self.ledger().staking()?;
        Ok(match (&self.signer, overview) {
            (Some(signer), Some(overview)) if self.spec.extended_at(slot) => {
                let period = overview.period;
                let links = Links::new(&signer.key, &self.spec.hash(), period);
                StakeAction::CheckInWithLink {
                    period,
                    link: links.commitment(),
                }
            }
            _ => StakeAction::CheckIn,
        })
    }

    pub(crate) fn keep_proof(&mut self, proof: DoubleVote) {
        let known = |other: &DoubleVote| other.validator == proof.validator;
        if self.signer.is_some() && self.proofs.len() < MAX_PROOFS && !self.proofs.iter().any(known)
        {
            self.proofs.push(proof);
        }
    }

    /// Queues a free transaction of this validator, unless it would be pointless.
    /// Returns `false` if the chain would not take it.
    fn send_own(&mut self, action: StakeAction) -> Result<bool> {
        let Some(signer) = &self.signer else {
            return Ok(false);
        };
        let key = signer.key.public_key();
        let sender = Address::from_first_key(&key);
        let slot = self.next_slot();
        let wanted = (sender, Some(&key));
        match check_stake(&self.spec, &self.tip, &self.store, slot, wanted, &action) {
            Ok(()) => {}
            Err(ApplyError::Storage(error)) => return Err(error),
            Err(_) => return Ok(false),
        }
        let is_check_in = action.is_check_in();
        let action = Action::Stake(action);
        let pending = self.pending(sender)?;
        // The account may have got another key since
        let replaced = pending.key.as_ref().is_some_and(|known| *known != key);
        if replaced || self.mempool.contains(sender, &action) {
            return Ok(true);
        }
        let first = pending.key.is_none();
        let len = transaction_len(&action, Witness::of_account(first));
        let gas = required_gas(self.spec.rules_at(slot), &action, len);
        let chain_id = self.genesis().chain_id;
        // Payments that are still waiting come first
        let balance = self.account(sender)?.balance;
        let balance = balance
            .checked_sub(pending.reserved)
            .unwrap_or(Amount::ZERO);
        let Some(signer) = &mut self.signer else {
            return Ok(false);
        };
        let slack = match signer.guard {
            Guard::Listening(_) => 0,
            // Two devices must never send the same transaction, or both would believe
            // that it was their own which came into a block
            Guard::Claim => {
                let random = signer.randomness();
                u64::from(u32::from_le_bytes([random[0], random[1], random[2], 0]))
            }
        };
        let gas_limit = gas + slack;
        let price = if is_check_in {
            signer.device.as_price(gas_limit, balance)
        } else {
            Amount::ZERO
        };
        let body = TransactionBody {
            chain_id,
            nonce: pending.next_nonce,
            sender,
            gas_limit,
            max_fee_per_gas: price,
            max_tip_per_gas: Amount::ZERO,
            action,
        };
        let randomness = signer.randomness();
        let tx = Transaction::sign(body, &signer.key, first, &randomness);
        match self.submit(tx) {
            Ok(id) if is_check_in => self.claim_check_in(id)?,
            Err(SubmitError::Storage(error)) => return Err(error),
            // Tries again in the next slot
            _ => {}
        }
        Ok(true)
    }
}
