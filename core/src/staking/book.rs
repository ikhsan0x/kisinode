use std::{cmp::Reverse, collections::BTreeMap};

use anyhow::{Context, Result};

use super::{
    COMMUNITY_PERCENT, DoubleVote, MAX_CANDIDATES, MAX_COMMISSION, MAX_ENTRIES, MIN_DELEGATION,
    Overview, PENALTY_PERCENT, Pot, REGISTRATION_FEE, REPORTER_PERCENT, StakeAction, StakeError,
    Staker, StakingRules, Unbonding, Validator, mul_div, percent_of,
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
    /// As it is in the state. `None` before the first block with stakes.
    stored: Option<Overview>,
    overview: Overview,
    validators: BTreeMap<Address, Validator>,
    stakers: BTreeMap<Address, Staker>,
    /// Stake that is on its way back, by validator and period.
    unbonding: BTreeMap<(Address, u64), Pot>,
    elected: Option<ValidatorSet>,
}

// Deriving this would demand a storage that can be cloned
impl<S> Clone for Book<'_, S> {
    fn clone(&self) -> Self {
        Self {
            state: self.state,
            rules: self.rules,
            stored: self.stored.clone(),
            overview: self.overview.clone(),
            validators: self.validators.clone(),
            stakers: self.stakers.clone(),
            unbonding: self.unbonding.clone(),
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
    ) -> Result<Self> {
        let stored = state.overview()?;
        let mut book = Self {
            state,
            rules,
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
            let earned = Amount::from_units(mul_div(shared.units(), weight.into(), total));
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

    /// `None` if the current validators should remain.
    fn elect(&self, current: &ValidatorSet, seed: Hash) -> Result<Option<ValidatorSet>> {
        let mut candidates = Vec::new();
        for address in &self.overview.candidates {
            let validator = self.validator(*address)?.context(CORRUPT)?;
            let stake = validator.stake.money;
            if self.is_present(&validator) && stake >= self.rules.min_stake {
                candidates.push((Reverse(stake), *address, validator.key));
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
    fn can_leave(&self, current: &ValidatorSet) -> Result<bool> {
        let mut agreed = Vec::new();
        for (number, address) in (0..).zip(current.addresses()) {
            let validator = self.validator(address)?.context(CORRUPT)?;
            let leaves = validator.banned || validator.stake.money < self.rules.min_stake;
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
            StakeAction::CheckIn | StakeAction::CheckInWithLink { .. } => self.check_in(sender)?,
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
            Some(known) => Validator {
                commission,
                ..known
            },
            None => new_validator(key, commission),
        };
        if validator.banned {
            return Err(StakeError::Banned.into());
        }
        if self.overview.candidates.len() >= MAX_CANDIDATES {
            let stake = validator.stake.money.checked_add(amount);
            self.make_room(stake.context(CORRUPT)?)?;
        }
        self.validators.insert(sender, validator);
        self.overview.candidates.push(sender);
        self.overview.candidates.sort();
        self.delegate(sender, sender, amount)
    }

    fn make_room(&mut self, stake: Amount) -> Result<(), ApplyError> {
        let mut least: Option<(Amount, usize)> = None;
        for (position, address) in self.overview.candidates.iter().enumerate() {
            let money = self.validator(*address)?.context(CORRUPT)?.stake.money;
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
        let shares = validator.stake.add(amount).context(CORRUPT)?;
        if shares == 0 {
            return Err(StakeError::AmountTooSmall.into());
        }
        let mut staker = self.staker(owner)?;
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

    fn undelegate(
        &mut self,
        owner: Address,
        address: Address,
        amount: Option<Amount>,
    ) -> Result<Amount, ApplyError> {
        let mut staker = self.staker(owner)?;
        let position = staker.delegations.iter().position(|(v, _)| *v == address);
        let position = position.ok_or(StakeError::NotDelegated)?;
        let mut validator = self.validator(address)?.context(CORRUPT)?;
        let stake = &mut validator.stake;
        let owned = staker.delegations[position].1;
        let shares = match amount {
            None => owned,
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
        let money = stake.remove(shares).context(CORRUPT)?;
        if shares == owned {
            staker.delegations.remove(position);
        } else {
            staker.delegations[position].1 = owned - shares;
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
        self.validators.insert(address, validator);
        self.stakers.insert(owner, staker);
        self.unbonding.insert((address, period), pot);
        Ok(money)
    }

    fn withdraw(&mut self, owner: Address) -> Result<Amount, ApplyError> {
        let mut staker = self.staker(owner)?;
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

    fn check_in(&mut self, sender: Address) -> Result<(), ApplyError> {
        let mut validator = self
            .validator(sender)?
            .filter(|_| self.overview.candidates.contains(&sender))
            .ok_or(StakeError::UnknownValidator)?;
        if validator.stake.money < self.rules.min_stake {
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

    fn validator(&self, address: Address) -> Result<Option<Validator>> {
        match self.validators.get(&address) {
            Some(validator) => Ok(Some(validator.clone())),
            None => self.state.validator(address),
        }
    }

    fn staker(&self, address: Address) -> Result<Staker> {
        match self.stakers.get(&address) {
            Some(staker) => Ok(staker.clone()),
            None => self.state.staker(address),
        }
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
