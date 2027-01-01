//! Stake that was delegated since the last election. It earns nothing yet, because the
//! rewards of a period are for those who were there when it began. See kips/kip-20.md.
//!
//! It lies in a pot of its own. In the next period, that pot becomes part of the stake of
//! the validator. Nobody knows all of its owners then, so a note stays behind that tells
//! them what their shares have become. Each one reads it when something happens to them.

use anyhow::{Context, Result};
use borsh::{BorshDeserialize, BorshSerialize};

use super::{Pot, Staker, Validator};
use crate::{
    Address, Amount,
    state::{State, StateStore},
};

/// New stake of one validator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Waiting {
    /// When it was delegated.
    pub period: u64,
    pub pot: Pot,
}

/// New stake of one account.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Newcomer {
    pub validator: Address,
    pub period: u64,
    /// Of everything that was delegated to this validator in the same period.
    pub shares: u128,
}

/// Makes waiting stake a part of the others. Returns the note: a pot whose money is the
/// shares that all of it has become.
pub(crate) fn join(validator: &mut Validator, pot: Pot) -> Option<Pot> {
    let shares = validator.stake.add(pot.money)?;
    Some(Pot {
        money: Amount::from_units(shares),
        shares: pot.shares,
    })
}

/// Adds shares to those that an account has already.
pub(super) fn give(staker: &mut Staker, validator: Address, shares: u128) -> Option<()> {
    if shares == 0 {
        return Some(());
    }
    let mut known = staker.delegations.iter_mut();
    match known.find(|(other, _)| *other == validator) {
        Some((_, owned)) => *owned = owned.checked_add(shares)?,
        None => staker.delegations.push((validator, shares)),
    }
    Some(())
}

/// Shows stakes as if everybody had read their notes already. For those who only look.
pub(crate) struct Settled<'a, S> {
    state: State<'a, S>,
    period: u64,
}

impl<'a, S: StateStore> Settled<'a, S> {
    pub fn new(state: State<'a, S>, period: u64) -> Self {
        Self { state, period }
    }

    /// With the stake that still waits.
    pub fn validator(&self, address: Address) -> Result<Option<(Validator, Pot)>> {
        let Some(mut validator) = self.state.validator(address)? else {
            return Ok(None);
        };
        let waiting = self.state.waiting(address)?.unwrap_or_default();
        if waiting.period >= self.period {
            return Ok(Some((validator, waiting.pot)));
        }
        join(&mut validator, waiting.pot).context("too much stake")?;
        Ok(Some((validator, Pot::default())))
    }

    /// With what still waits.
    pub fn staker(&self, address: Address) -> Result<(Staker, Vec<Newcomer>)> {
        let mut staker = self.state.staker(address)?;
        let (waiting, ready): (Vec<_>, Vec<_>) = (self.state.newcomers(address)?.into_iter())
            .partition(|entry| entry.period >= self.period);
        for entry in ready {
            let note = match self.state.waiting(entry.validator)? {
                // Nobody has touched this validator since
                Some(waiting) if waiting.period == entry.period => {
                    let validator = self.state.validator(entry.validator)?;
                    join(
                        &mut validator.context("a validator is missing")?,
                        waiting.pot,
                    )
                    .context("too much stake")?
                }
                _ => self.state.joined(entry.validator, entry.period)?,
            };
            let shares = note.value_of(entry.shares).units();
            give(&mut staker, entry.validator, shares).context("too much stake")?;
        }
        Ok((staker, waiting))
    }
}
