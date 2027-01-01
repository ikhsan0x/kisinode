//! Stakes as people want to see them: in KISI instead of shares, and in time instead
//! of periods.

use anyhow::{Context, Result};
use kisi_core::{
    Address, Amount,
    staking::{COMMUNITY_PERCENT, Staker},
};

use crate::{Node, Storage};

const DAY: u64 = 24 * 60 * 60;

/// The whole system after the newest block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stakes {
    pub period: u64,
    pub period_slots: u64,
    /// First slot in which the next period can start. It needs a block there.
    pub next_period: u64,
    pub unbonding_periods: u64,
    /// When elected validators took over. `None` as long as there is too little
    /// stake.
    pub rewards_from: Option<u64>,
    /// Everything that was paid as a reward so far.
    pub emitted: Amount,
    /// What all validators and their delegators get together on the next day.
    pub daily_rewards: Amount,
    pub min_stake: Amount,
    pub min_total_stake: Amount,
    /// Sorted by stake.
    pub validators: Vec<StakedValidator>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StakedValidator {
    pub address: Address,
    pub stake: Amount,
    /// Share of the rewards that it keeps, in percent.
    pub commission: u8,
    /// Its part of all votes on the next block, in hundredths of a percent. Zero if
    /// it does not vote now.
    pub votes: u16,
    /// Whether it has checked in since the period began.
    pub is_present: bool,
}

/// What belongs to one account. Everything is worth a little more after each period.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnStakes {
    pub delegations: Vec<(Address, Amount)>,
    /// The part of them that earns nothing before the next election.
    pub waiting: Vec<(Address, Amount)>,
    pub unbonding: Vec<OwnUnbonding>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnUnbonding {
    pub validator: Address,
    pub amount: Amount,
    /// Slot from which on it can be withdrawn, if every period is on time. `None` if
    /// that is possible already.
    pub ready: Option<u64>,
}

impl OwnStakes {
    pub fn delegated(&self) -> Amount {
        let units = self.delegations.iter().map(|(_, amount)| amount.units());
        Amount::from_units(units.sum())
    }
}

impl<S: Storage> Node<S> {
    /// `None` before the first block with stakes.
    pub fn stakes(&self) -> Result<Option<Stakes>> {
        let slot = self.next_slot();
        let ledger = self.ledger();
        let (Some(rules), Some(overview)) = (self.spec().staking_at(slot), ledger.staking()?)
        else {
            return Ok(None);
        };
        let current = self.validators();
        let total = current.weights().total();
        let mut validators = Vec::new();
        for address in &overview.candidates {
            let validator = ledger.validator(*address)?;
            let validator = validator.context("a validator is missing")?;
            let weight = current.members().find(|(member, _)| member == address);
            let weight = weight.map_or(0, |(_, weight)| u128::from(weight));
            validators.push(StakedValidator {
                address: *address,
                stake: ledger.stake_of(*address)?,
                commission: validator.commission,
                votes: (weight * 10_000 / total.max(1)) as u16,
                is_present: validator.checked_in == overview.period,
            });
        }
        validators.sort_by_key(|v| (std::cmp::Reverse(v.stake), v.address));

        let start = overview.rewards_from.unwrap_or(slot);
        let day = DAY / self.genesis().rules.slot_seconds;
        let emitted = |slot| self.spec().emitted_at(slot, start).units();
        let shared = u128::from(100 - COMMUNITY_PERCENT);
        let daily = (emitted(slot + day) - emitted(slot)) / 100 * shared;
        let length = rules.period_slots;
        let border = (overview.started / length + 1) * length;
        Ok(Some(Stakes {
            period: overview.period,
            period_slots: length,
            next_period: border.max(overview.started + length / 2),
            unbonding_periods: rules.unbonding_periods,
            rewards_from: overview.rewards_from,
            emitted: overview.emitted,
            daily_rewards: Amount::from_units(daily),
            min_stake: rules.min_stake,
            min_total_stake: rules.min_total_stake,
            validators,
        }))
    }

    pub fn stakes_of(&self, address: Address) -> Result<OwnStakes> {
        let ledger = self.ledger();
        let Some(overview) = ledger.staking()? else {
            return Ok(OwnStakes::default());
        };
        let Staker {
            delegations,
            unbonding,
        } = ledger.staker(address)?;
        let mut own = OwnStakes::default();
        for (validator, shares) in delegations {
            let stake = ledger.validator(validator)?;
            let stake = stake.context("a validator is missing")?.stake;
            own.delegations.push((validator, stake.value_of(shares)));
        }
        for new in ledger.new_stakes(address)? {
            let validator = new.validator;
            let amount = ledger.newcomers(validator)?.value_of(new.shares);
            own.waiting.push((validator, amount));
            let mut known = own.delegations.iter_mut();
            match known.find(|(other, _)| *other == validator) {
                Some((_, all)) => *all = all.checked_add(amount).context("too much stake")?,
                None => own.delegations.push((validator, amount)),
            }
        }
        let rules = self.spec().staking_at(self.next_slot());
        let (periods, length) = rules.map_or((0, 1), |rules| {
            (rules.unbonding_periods, rules.period_slots)
        });
        for entry in unbonding {
            let left = (entry.period + periods).saturating_sub(overview.period);
            own.unbonding.push(OwnUnbonding {
                validator: entry.validator,
                amount: ledger.unbonding(&entry)?,
                ready: (left > 0).then(|| (overview.started / length + left) * length),
            });
        }
        Ok(own)
    }
}
