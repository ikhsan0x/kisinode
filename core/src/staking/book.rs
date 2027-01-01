use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

use anyhow::{Context, Result};

use super::{
    COMMUNITY_PERCENT, DoubleVote, LEAVING_PART, MAX_CANDIDATES, MAX_COMMISSION, MAX_ENTRIES,
    MIN_DELEGATION, Newcomer, Overview, PENALTY_PERCENT, Pot, REGISTRATION_FEE, REPORTER_PERCENT,
    StakeAction, StakeError, Staker, StakingRules, Unbonding, Validator, Waiting, join, mul_div,
    percent_of, waiting::give,
};
use crate::{
    Address, Amount, ValidatorSet,
    crypto::{Hash, PublicKey},
    ledger::{ApplyError, InvalidTransaction},
    state::{State, StateKey, StateStore},
};

const CORRUPT: &str = "the stakes do not add up, so the stored state is corrupt";

/// All stakes during one block: the state before it, and what has changed since.
pub(crate) struct Book<'a, S> {
    state: State<'a, S>,
    rules: &'a StakingRules,
    /// Whether the rules of KIP-20 apply.
    is_revised: bool,
    /// As it is in the state. `None` before the first block with stakes.
    stored: Option<Overview>,
    overview: Overview,
    validators: BTreeMap<Address, Validator>,
    stakers: BTreeMap<Address, Staker>,
    /// Stake that is on its way back, by validator and period.
    unbonding: BTreeMap<(Address, u64), Pot>,
    /// Stake that waits for the next election, by validator and by owner.
    waiting: BTreeMap<Address, Waiting>,
    newcomers: BTreeMap<Address, Vec<Newcomer>>,
    /// What such stake has become, by validator and period.
    joined: BTreeMap<(Address, u64), Pot>,
    elected: Option<ValidatorSet>,
}

// Deriving this would demand a storage that can be cloned
impl<S> Clone for Book<'_, S> {
    fn clone(&self) -> Self {
        Self {
            state: self.state,
            rules: self.rules,
            is_revised: self.is_revised,
            stored: self.stored.clone(),
            overview: self.overview.clone(),
            validators: self.validators.clone(),
            stakers: self.stakers.clone(),
            unbonding: self.unbonding.clone(),
            waiting: self.waiting.clone(),
            newcomers: self.newcomers.clone(),
            joined: self.joined.clone(),
            elected: self.elected.clone(),
        }
    }
}

/// New values. `None` deletes the key.
type Changes = Vec<(StateKey, Option<Vec<u8>>)>;

/// Money that leaves the stakes.
#[derive(Default)]
pub(crate) struct Payout {
    pub community: Amount,
    pub accounts: Vec<(Address, Amount)>,
    /// How much the sender got or took back, for those who look at it later.
    pub told: Option<Amount>,
}

/// Who wants something, and when.
pub(crate) struct Request<'a> {
    pub sender: Address,
    /// Current key of the sender.
    pub key: Option<&'a PublicKey>,
    pub slot: u64,
    /// Votes before this slot do not count, because nobody had a stake yet.
    pub stakes_since: u64,
    pub network: Hash,
}

impl<'a, S: StateStore> Book<'a, S> {
    /// `appointed` are the validators before the first election. They take part in
    /// it without having to register.
    pub fn open(
        state: State<'a, S>,
        rules: &'a StakingRules,
        appointed: &ValidatorSet,
        slot: u64,
        is_revised: bool,
    ) -> Result<Self> {
        let stored = state.overview()?;
        let mut book = Self {
            state,
            rules,
            is_revised,
            overview: stored.clone().unwrap_or(Overview {
                period: 1,
                started: slot,
                rewards_from: None,
                emitted: Amount::ZERO,
                candidates: Vec::new(),
            }),
            stored,
            validators: BTreeMap::new(),
            stakers: BTreeMap::new(),
            unbonding: BTreeMap::new(),
            waiting: BTreeMap::new(),
            newcomers: BTreeMap::new(),
            joined: BTreeMap::new(),
            elected: None,
        };
        if book.stored.is_none() {
            for (key, address) in appointed.keys().iter().zip(appointed.addresses()) {
                book.validators.insert(address, new_validator(key, 0));
                book.overview.candidates.push(address);
            }
            book.overview.candidates.sort();
        }
        Ok(book)
    }

    /// Whether a block in `slot` starts a new period. Never too early, or some
    /// validators might not have had the time to check in.
    pub fn is_period_over(&self, slot: u64) -> bool {
        let length = self.rules.period_slots;
        let Overview { started, .. } = self.overview;
        slot / length > started / length && slot >= started.saturating_add(length / 2)
    }

    pub fn period(&self) -> u64 {
        self.overview.period
    }

    pub fn rewards_from(&self) -> Option<u64> {
        self.overview.rewards_from
    }

    /// Pays everybody who was there in the last period, and elects new validators.
    /// `emitted` is the sum of all rewards until now.
    pub fn start_period(
        &mut self,
        current: &ValidatorSet,
        slot: u64,
        emitted: Amount,
        seed: Hash,
    ) -> Result<Payout> {
        let payout = self.pay_rewards(current, emitted)?;
        if self.is_revised {
            self.drop_replaced_keys()?;
        }
        if let Some(next) = self.elect(current, seed)? {
            self.overview.rewards_from.get_or_insert(slot);
            // Every change costs those who catch up a round trip
            if !current.is_elected() || !next.is_similar_to(current) {
                self.elected = Some(next);
            }
        }
        self.overview.period += 1;
        self.overview.started = slot;
        Ok(payout)
    }

    fn pay_rewards(&mut self, current: &ValidatorSet, emitted: Amount) -> Result<Payout> {
        let reward = emitted
            .checked_sub(self.overview.emitted)
            .context(CORRUPT)?;
        self.overview.emitted = emitted;
        let community = percent_of(COMMUNITY_PERCENT, reward);
        let shared = reward.checked_sub(community).context(CORRUPT)?;
        let total = current.weights().total();
        let mut payout = Payout {
            community: reward,
            ..Payout::default()
        };
        for (address, weight) in current.members() {
            let Some(mut validator) = self.validator(address)? else {
                continue;
            };
            // The share of those who are absent goes to the community
            if !self.is_present(&validator) || validator.stake.shares == 0 {
                continue;
            }
            let mut earned = mul_div(shared.units(), weight.into(), total);
            if self.is_revised {
                // Votes that have lost their stake earn nothing
                let one = Amount::ONE_KISI.units();
                let backed = (u128::from(weight) * one).min(validator.stake.money.units());
                earned = mul_div(shared.units(), backed, total * one);
            }
            let earned = Amount::from_units(earned);
            let commission = percent_of(validator.commission, earned);
            let growth = earned.checked_sub(commission).context(CORRUPT)?;
            let stake = &mut validator.stake;
            stake.money = stake.money.checked_add(growth).context(CORRUPT)?;
            self.validators.insert(address, validator);
            payout.community = payout.community.checked_sub(earned).context(CORRUPT)?;
            payout.accounts.push((address, commission));
        }
        Ok(payout)
    }

    /// A validator signs with the first key of its account. Whoever has replaced that one
    /// may fear that somebody else knows it, so nobody should vote with it anymore.
    fn drop_replaced_keys(&mut self) -> Result<()> {
        let mut kept = Vec::new();
        for address in self.overview.candidates.clone() {
            let validator = self.validator(address)?.context(CORRUPT)?;
            let key = self.state.public_key(address)?;
            // Nobody knows a key before the first transaction
            if key.is_none_or(|key| key == validator.key) {
                kept.push(address);
            }
        }
        self.overview.candidates = kept;
        Ok(())
    }

    /// `None` if the current validators should remain.
    fn elect(&mut self, current: &ValidatorSet, seed: Hash) -> Result<Option<ValidatorSet>> {
        let mut candidates = Vec::new();
        for address in self.overview.candidates.clone() {
            let validator = self.validator(address)?.context(CORRUPT)?;
            let stake = self.total_stake(address, &validator)?;
            if self.is_present(&validator) && stake >= self.rules.min_stake {
                candidates.push((Reverse(stake), address, validator.key));
            }
        }
        candidates.sort_by_key(|(stake, address, _)| (*stake, *address));
        candidates.truncate(self.rules.max_validators.into());
        // In this order, equal stakes do not swap places all the time
        candidates.sort_by_key(|(_, address, _)| *address);
        let weight = |stake: Amount| (stake.units() / Amount::ONE_KISI.units()) as u64;
        let members = candidates
            .into_iter()
            .map(|(Reverse(stake), _, key)| (key, weight(stake)));
        let next = ValidatorSet::elected(members.collect(), seed);

        let min_weight = self.rules.min_total_stake.units() / Amount::ONE_KISI.units();
        let enough = next.is_valid() && next.weights().total() >= min_weight;
        let accepted = if current.is_elected() {
            enough && self.can_leave(current)?
        } else {
            enough && next.keys().len() >= usize::from(self.rules.min_validators)
        };
        Ok(accepted.then_some(next))
    }

    /// Whether almost everybody has either checked in or wants to leave. Otherwise,
    /// somebody who keeps check-ins out of the blocks could get rid of the others.
    fn can_leave(&mut self, current: &ValidatorSet) -> Result<bool> {
        let mut agreed = Vec::new();
        for (number, (address, weight)) in (0..).zip(current.members()) {
            let validator = self.validator(address)?.context(CORRUPT)?;
            let stake = self.total_stake(address, &validator)?;
            let mut leaves = validator.banned || stake < self.rules.min_stake;
            if self.is_revised {
                // Else it could take back almost everything and keep its votes by staying
                // absent. The limit is not higher, because anybody can delegate to somebody
                // else and take that back to make them fall below it
                let weight = u128::from(weight) * Amount::ONE_KISI.units();
                leaves |= stake.units() < weight.div_ceil(LEAVING_PART.into());
                leaves |= !self.overview.candidates.contains(&address);
            }
            if leaves || self.is_present(&validator) {
                agreed.push(number);
            }
        }
        Ok(current.weights().majority(agreed.into_iter()).is_some())
    }

    fn is_present(&self, validator: &Validator) -> bool {
        !validator.banned && validator.checked_in == self.overview.period
    }

    /// Does what the sender asks for. The caller moves the money: it takes
    /// [`StakeAction::value`] from the sender, and hands out the result. This book is
    /// useless after an error.
    pub fn apply(&mut self, request: &Request, action: &StakeAction) -> Result<Payout, ApplyError> {
        let sender = request.sender;
        let mut payout = Payout::default();
        match action {
            StakeAction::Register { commission, amount } => {
                self.register(request, *commission, *amount)?;
                payout.community = REGISTRATION_FEE;
            }
            StakeAction::Delegate { targets } => {
                let sorted = targets.windows(2).all(|two| two[0].0 < two[1].0);
                if targets.is_empty() || targets.len() > MAX_ENTRIES || !sorted {
                    return Err(StakeError::TooManyEntries.into());
                }
                for (validator, amount) in targets {
                    self.delegate(sender, *validator, *amount)?;
                }
            }
            StakeAction::Undelegate { validator, amount } => {
                payout.told = Some(self.undelegate(sender, *validator, *amount)?);
            }
            StakeAction::Withdraw => {
                let money = self.withdraw(sender)?;
                payout.told = Some(money);
                payout.accounts.push((sender, money));
            }
            StakeAction::CheckIn | StakeAction::CheckInWithLink { .. } => self.check_in(request)?,
            StakeAction::Report(proof) => {
                let penalty = self.punish(request, proof)?;
                let reward = percent_of(REPORTER_PERCENT, penalty);
                payout.community = penalty.checked_sub(reward).context(CORRUPT)?;
                payout.told = Some(reward);
                payout.accounts.push((sender, reward));
            }
        }
        Ok(payout)
    }

    fn register(
        &mut self,
        request: &Request,
        commission: u8,
        amount: Amount,
    ) -> Result<(), ApplyError> {
        let sender = request.sender;
        if commission > MAX_COMMISSION {
            return Err(StakeError::CommissionTooHigh.into());
        }
        if self.overview.candidates.contains(&sender) {
            return Err(StakeError::AlreadyValidator.into());
        }
        // The address names a validator in every block, so it has to match the key
        let key = request
            .key
            .filter(|key| Address::from_first_key(key) == sender);
        let key = key.ok_or(StakeError::KeyReplaced)?;
        let validator = match self.validator(sender)? {
            // Lost its place in the list to somebody with more stake
            Some(known) => {
                let rises = commission > known.commission;
                if self.is_revised && rises && self.has_others(sender, &known)? {
                    return Err(StakeError::CommissionRaised.into());
                }
                Validator {
                    commission,
                    ..known
                }
            }
            None => new_validator(key, commission),
        };
        if validator.banned {
            return Err(StakeError::Banned.into());
        }
        if self.overview.candidates.len() >= MAX_CANDIDATES {
            let stake = self.total_stake(sender, &validator)?.checked_add(amount);
            self.make_room(stake.context(CORRUPT)?)?;
        }
        self.validators.insert(sender, validator);
        self.overview.candidates.push(sender);
        self.overview.candidates.sort();
        self.delegate(sender, sender, amount)
    }

    /// Whether anybody else has stake at this validator.
    fn has_others(&mut self, address: Address, validator: &Validator) -> Result<bool> {
        let (staker, newcomers) = self.staker(address)?;
        let own = staker.delegations.iter().find(|(v, _)| *v == address);
        let own_new = newcomers.iter().find(|new| new.validator == address);
        Ok(
            validator.stake.shares > own.map_or(0, |(_, shares)| *shares)
                || self.waiting(address)?.pot.shares > own_new.map_or(0, |new| new.shares),
        )
    }

    fn make_room(&mut self, stake: Amount) -> Result<(), ApplyError> {
        let mut least: Option<(Amount, usize)> = None;
        for (position, address) in self.overview.candidates.clone().into_iter().enumerate() {
            let validator = self.validator(address)?.context(CORRUPT)?;
            let money = self.total_stake(address, &validator)?;
            least = Some(least.map_or((money, position), |least| least.min((money, position))));
        }
        match least {
            Some((money, position)) if money < stake => {
                self.overview.candidates.remove(position);
                Ok(())
            }
            _ => Err(StakeError::ListFull.into()),
        }
    }

    fn delegate(
        &mut self,
        owner: Address,
        address: Address,
        amount: Amount,
    ) -> Result<(), ApplyError> {
        if amount < MIN_DELEGATION {
            return Err(StakeError::AmountTooSmall.into());
        }
        let mut validator = self
            .validator(address)?
            .ok_or(StakeError::UnknownValidator)?;
        if validator.banned {
            return Err(StakeError::Banned.into());
        }
        if !self.overview.candidates.contains(&address) {
            return Err(StakeError::UnknownValidator.into());
        }
        if self.is_revised {
            return self.delegate_newly(owner, address, amount);
        }
        let shares = validator.stake.add(amount).context(CORRUPT)?;
        if shares == 0 {
            return Err(StakeError::AmountTooSmall.into());
        }
        let (mut staker, _) = self.staker(owner)?;
        let delegations = &mut staker.delegations;
        match delegations.iter().position(|(other, _)| *other == address) {
            Some(position) => {
                let owned = &mut delegations[position].1;
                *owned = owned.checked_add(shares).context(CORRUPT)?;
            }
            None if delegations.len() >= MAX_ENTRIES => {
                return Err(StakeError::TooManyEntries.into());
            }
            None => delegations.push((address, shares)),
        }
        self.validators.insert(address, validator);
        self.stakers.insert(owner, staker);
        Ok(())
    }

    /// The stake waits for the next election, and earns nothing until then.
    fn delegate_newly(
        &mut self,
        owner: Address,
        address: Address,
        amount: Amount,
    ) -> Result<(), ApplyError> {
        let (staker, mut newcomers) = self.staker(owner)?;
        let mut places: BTreeSet<_> = staker.delegations.iter().map(|(v, _)| *v).collect();
        places.extend(newcomers.iter().map(|new| new.validator));
        if !places.contains(&address) && places.len() >= MAX_ENTRIES {
            return Err(StakeError::TooManyEntries.into());
        }
        let mut waiting = self.waiting(address)?;
        let shares = waiting.pot.add(amount).context(CORRUPT)?;
        match newcomers.iter_mut().find(|new| new.validator == address) {
            Some(new) => new.shares = new.shares.checked_add(shares).context(CORRUPT)?,
            None => newcomers.push(Newcomer {
                validator: address,
                period: self.overview.period,
                shares,
            }),
        }
        self.waiting.insert(address, waiting);
        self.newcomers.insert(owner, newcomers);
        Ok(())
    }

    /// Takes back what waits for the next election first, since it earns nothing yet.
    /// Returns what has to come from the rest, or `None` for all of it.
    fn undelegate_newly(
        &mut self,
        owner: Address,
        address: Address,
        amount: Option<Amount>,
    ) -> Result<(Amount, Option<Amount>), ApplyError> {
        let (staker, mut newcomers) = self.staker(owner)?;
        let position = newcomers.iter().position(|new| new.validator == address);
        let Some(position) = position else {
            return Ok((Amount::ZERO, amount));
        };
        let validator = self.validator(address)?.context(CORRUPT)?;
        let old = staker.delegations.iter().find(|(v, _)| *v == address);
        let old = old.map_or(Amount::ZERO, |(_, shares)| {
            validator.stake.value_of(*shares)
        });
        let mut waiting = self.waiting(address)?;
        let owned = newcomers[position].shares;
        let new = waiting.pot.value_of(owned);
        let all = old.checked_add(new).context(CORRUPT)?;
        let rest = match amount {
            None => None,
            Some(amount) if amount < MIN_DELEGATION => {
                return Err(StakeError::AmountTooSmall.into());
            }
            Some(amount) => {
                let left = all.checked_sub(amount).ok_or(StakeError::NotDelegated)?;
                (left >= MIN_DELEGATION).then_some(amount)
            }
        };
        let shares = match rest {
            Some(amount) if amount < new => waiting.pot.shares_for(amount),
            _ => owned,
        };
        let money = waiting.pot.remove(shares).context(CORRUPT)?;
        if shares == owned {
            newcomers.remove(position);
        } else {
            newcomers[position].shares = owned - shares;
        }
        self.waiting.insert(address, waiting);
        self.newcomers.insert(owner, newcomers);
        // What rounding gave too much is not asked for twice
        let rest = rest.map(|amount| amount.checked_sub(money).unwrap_or_default());
        Ok((money, rest))
    }

    fn undelegate(
        &mut self,
        owner: Address,
        address: Address,
        amount: Option<Amount>,
    ) -> Result<Amount, ApplyError> {
        let (new, amount) = self.undelegate_newly(owner, address, amount)?;
        let is_mixed = new > Amount::ZERO;
        let (mut staker, _) = self.staker(owner)?;
        let position = staker.delegations.iter().position(|(v, _)| *v == address);
        let mut money = new;
        match position {
            // The new part was enough
            _ if is_mixed && amount == Some(Amount::ZERO) => {}
            None if is_mixed => {}
            None => return Err(StakeError::NotDelegated.into()),
            Some(position) => {
                let mut validator = self.validator(address)?.context(CORRUPT)?;
                let stake = &mut validator.stake;
                let owned = staker.delegations[position].1;
                let shares = match amount {
                    None => owned,
                    // Together with the new part, it was checked before
                    Some(amount) if is_mixed => stake.shares_for(amount).min(owned),
                    Some(amount) if amount < MIN_DELEGATION => {
                        return Err(StakeError::AmountTooSmall.into());
                    }
                    Some(amount) => {
                        let left = owned
                            .checked_sub(stake.shares_for(amount))
                            .ok_or(StakeError::NotDelegated)?;
                        if stake.value_of(left) < MIN_DELEGATION {
                            owned
                        } else {
                            owned - left
                        }
                    }
                };
                let old = stake.remove(shares).context(CORRUPT)?;
                money = money.checked_add(old).context(CORRUPT)?;
                if shares == owned {
                    staker.delegations.remove(position);
                } else {
                    staker.delegations[position].1 = owned - shares;
                }
                self.validators.insert(address, validator);
            }
        }

        let period = self.overview.period;
        let mut pot = self.unbonding(address, period)?;
        let shares = pot.add(money).context(CORRUPT)?;
        let entries = &mut staker.unbonding;
        let same = |entry: &Unbonding| (entry.validator, entry.period) == (address, period);
        match entries.iter().position(same) {
            Some(position) => {
                let owned = &mut entries[position].shares;
                *owned = owned.checked_add(shares).context(CORRUPT)?;
            }
            None if entries.len() >= MAX_ENTRIES => {
                return Err(StakeError::TooManyEntries.into());
            }
            None => entries.push(Unbonding {
                validator: address,
                period,
                shares,
            }),
        }
        self.stakers.insert(owner, staker);
        self.unbonding.insert((address, period), pot);
        Ok(money)
    }

    fn withdraw(&mut self, owner: Address) -> Result<Amount, ApplyError> {
        let (mut staker, _) = self.staker(owner)?;
        let waited = |entry: &Unbonding| {
            entry.period.saturating_add(self.rules.unbonding_periods) <= self.overview.period
        };
        let (ready, waiting) = staker.unbonding.into_iter().partition::<Vec<_>, _>(waited);
        if ready.is_empty() {
            return Err(StakeError::NothingToWithdraw.into());
        }
        staker.unbonding = waiting;
        let mut sum = Amount::ZERO;
        for entry in ready {
            let mut pot = self.unbonding(entry.validator, entry.period)?;
            let money = pot.remove(entry.shares).context(CORRUPT)?;
            sum = sum.checked_add(money).context(CORRUPT)?;
            self.unbonding.insert((entry.validator, entry.period), pot);
        }
        self.stakers.insert(owner, staker);
        Ok(sum)
    }

    fn check_in(&mut self, request: &Request) -> Result<(), ApplyError> {
        let sender = request.sender;
        let mut validator = self
            .validator(sender)?
            .filter(|_| self.overview.candidates.contains(&sender))
            .ok_or(StakeError::UnknownValidator)?;
        if self.is_revised && request.key != Some(&validator.key) {
            return Err(StakeError::KeyReplaced.into());
        }
        if self.total_stake(sender, &validator)? < self.rules.min_stake {
            return Err(StakeError::StakeTooLow.into());
        }
        if validator.checked_in == self.overview.period {
            return Err(StakeError::AlreadyCheckedIn.into());
        }
        validator.checked_in = self.overview.period;
        self.validators.insert(sender, validator);
        Ok(())
    }

    /// Returns what was taken away.
    fn punish(&mut self, request: &Request, proof: &DoubleVote) -> Result<Amount, ApplyError> {
        let address = proof.validator;
        let mut validator = self
            .validator(address)?
            .ok_or(StakeError::UnknownValidator)?;
        if validator.banned {
            return Err(StakeError::Banned.into());
        }
        // Whoever had a stake back then may have it back by now
        let periods = self.rules.unbonding_periods;
        let window = periods.saturating_mul(self.rules.period_slots);
        if proof.slot < request.stakes_since || proof.slot.saturating_add(window) < request.slot {
            return Err(StakeError::TooOld.into());
        }
        if !proof.is_proven(&request.network, &validator.key) {
            return Err(StakeError::InvalidProof.into());
        }
        validator.banned = true;
        let mut sum = penalize(&mut validator.stake).context(CORRUPT)?;
        self.validators.insert(address, validator);
        self.overview.candidates.retain(|other| *other != address);
        let mut waiting = self.waiting(address)?;
        if waiting.pot.shares > 0 {
            let penalty = penalize(&mut waiting.pot).context(CORRUPT)?;
            sum = sum.checked_add(penalty).context(CORRUPT)?;
            self.waiting.insert(address, waiting);
        }
        let newest = self.overview.period;
        for period in newest.saturating_sub(periods)..=newest {
            let mut pot = self.unbonding(address, period)?;
            if pot.shares > 0 {
                let penalty = penalize(&mut pot).context(CORRUPT)?;
                sum = sum.checked_add(penalty).context(CORRUPT)?;
                self.unbonding.insert((address, period), pot);
            }
        }
        Ok(sum)
    }

    /// With all stake that does not wait anymore.
    fn validator(&mut self, address: Address) -> Result<Option<Validator>> {
        let known = match self.validators.get(&address) {
            Some(validator) => Some(validator.clone()),
            None => self.state.validator(address)?,
        };
        let Some(mut validator) = known else {
            return Ok(None);
        };
        if self.is_revised {
            let waiting = self.stored_waiting(address)?;
            if waiting.pot.shares > 0 && waiting.period < self.overview.period {
                let note = join(&mut validator, waiting.pot).context(CORRUPT)?;
                self.joined.insert((address, waiting.period), note);
                self.waiting.insert(address, Waiting::default());
                self.validators.insert(address, validator.clone());
            }
        }
        Ok(Some(validator))
    }

    fn stored_waiting(&self, address: Address) -> Result<Waiting> {
        match self.waiting.get(&address) {
            Some(waiting) => Ok(*waiting),
            None => Ok(self.state.waiting(address)?.unwrap_or_default()),
        }
    }

    /// Stake that waits for the next election.
    fn waiting(&mut self, address: Address) -> Result<Waiting> {
        // What is older belongs to the validator by now
        self.validator(address)?;
        let waiting = self.stored_waiting(address)?;
        Ok(Waiting {
            period: self.overview.period,
            pot: waiting.pot,
        })
    }

    /// Everything that can be lost, and that counts in the next election.
    fn total_stake(&mut self, address: Address, validator: &Validator) -> Result<Amount> {
        if !self.is_revised {
            return Ok(validator.stake.money);
        }
        let waiting = self.waiting(address)?.pot.money;
        validator.stake.money.checked_add(waiting).context(CORRUPT)
    }

    /// Everything that somebody has staked, and what of it waits for the next election.
    fn staker(&mut self, address: Address) -> Result<(Staker, Vec<Newcomer>)> {
        let mut staker = match self.stakers.get(&address) {
            Some(staker) => staker.clone(),
            None => self.state.staker(address)?,
        };
        if !self.is_revised {
            return Ok((staker, Vec::new()));
        }
        let newcomers = match self.newcomers.get(&address) {
            Some(newcomers) => newcomers.clone(),
            None => self.state.newcomers(address)?,
        };
        let now = self.overview.period;
        let (ready, waiting): (Vec<_>, Vec<_>) =
            newcomers.into_iter().partition(|new| new.period < now);
        if ready.is_empty() {
            return Ok((staker, waiting));
        }
        for new in ready {
            // Leaves the note, if nobody did before
            self.validator(new.validator)?;
            let place = (new.validator, new.period);
            let mut note = match self.joined.get(&place) {
                Some(note) => *note,
                None => self.state.joined(new.validator, new.period)?,
            };
            let shares = note.remove(new.shares).context(CORRUPT)?;
            self.joined.insert(place, note);
            give(&mut staker, new.validator, shares.units()).context(CORRUPT)?;
        }
        self.stakers.insert(address, staker.clone());
        self.newcomers.insert(address, waiting.clone());
        Ok((staker, waiting))
    }

    fn unbonding(&self, validator: Address, period: u64) -> Result<Pot> {
        match self.unbonding.get(&(validator, period)) {
            Some(pot) => Ok(*pot),
            None => self.state.unbonding(validator, period),
        }
    }

    /// Everything that has to be stored, and the validators who decide from the next
    /// block on, if there are new ones.
    pub fn close(self) -> (Changes, Option<ValidatorSet>) {
        let mut changes = Vec::new();
        if self.stored.as_ref() != Some(&self.overview) {
            changes.push((StateKey::Overview, Some(encode(&self.overview))));
        }
        for (address, validator) in &self.validators {
            changes.push((StateKey::Validator(*address), Some(encode(validator))));
        }
        for (address, staker) in &self.stakers {
            let kept = *staker != Staker::default();
            let value = kept.then(|| encode(staker));
            changes.push((StateKey::Staker(*address), value));
        }
        for ((validator, period), pot) in &self.unbonding {
            let value = (pot.shares > 0).then(|| encode(pot));
            changes.push((StateKey::Unbonding(*validator, *period), value));
        }
        for (address, waiting) in &self.waiting {
            let value = (waiting.pot.shares > 0).then(|| encode(waiting));
            changes.push((StateKey::Waiting(*address), value));
        }
        for ((validator, period), note) in &self.joined {
            let value = (note.shares > 0).then(|| encode(note));
            changes.push((StateKey::Joined(*validator, *period), value));
        }
        for (address, newcomers) in &self.newcomers {
            let value = (!newcomers.is_empty()).then(|| encode(newcomers));
            changes.push((StateKey::Newcomers(*address), value));
        }
        if let Some(elected) = &self.elected {
            changes.push((StateKey::Validators, elected.encode_elected()));
        }
        (changes, self.elected)
    }
}

impl From<StakeError> for ApplyError {
    fn from(error: StakeError) -> Self {
        Self::Invalid(InvalidTransaction::Stake(error))
    }
}

fn new_validator(key: &PublicKey, commission: u8) -> Validator {
    Validator {
        key: key.clone(),
        commission,
        banned: false,
        checked_in: 0,
        stake: Pot::default(),
    }
}

/// Takes the penalty out of the pot. All of its owners lose the same part.
fn penalize(pot: &mut Pot) -> Option<Amount> {
    let penalty = percent_of(PENALTY_PERCENT, pot.money);
    pot.money = pot.money.checked_sub(penalty)?;
    Some(penalty)
}

fn encode<T: borsh::BorshSerialize>(value: &T) -> Vec<u8> {
    borsh::to_vec(value).expect("writing to a Vec cannot fail")
}
