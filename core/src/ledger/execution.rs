use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use super::{
    BlockError, BlockResult, NO_RESULTS, encode_account, fees::STEP_GAS, next_base_fee, overflow,
    required_gas, split_fees,
};
mod automatic;

pub use automatic::{Automatic, AutomaticCall, SYSTEM_SENDER, automatic_id, is_due};

use crate::{
    Action, Address, Amount, ChainSpec, Extended, Rules, Step, Transaction, TransactionError,
    ValidatorSet,
    block::{Header, block_overhead, results_root, transactions_root, witness_root},
    crypto::{Hash, PublicKey, Signature, tagged_hash},
    evm::{
        self, Call, CallError, Changes, Code, Environment, MAX_CALL_GAS, MAX_INIT_CODE_LEN,
        MAX_KEPT_OUTPUT, NEW_ACCOUNT_GAS, Outcome, Ran, Receipt, Tracer, World,
    },
    randomness::{Commitment, Commitments, Random},
    session::{SessionError, Sessions},
    staking::{
        Book, Newcomer, Overview, Payout, Pot, Request, Settled, StakeAction, StakeError, Staker,
        StakingRules, Unbonding, Validator,
    },
    state::{Account, State, StateKey, StateStore},
    system,
};

/// Why a transaction can never be part of the block at hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidTransaction {
    #[error(transparent)]
    Malformed(#[from] TransactionError),
    #[error("the nonce was already used, the next one is {expected}")]
    NonceTooLow { expected: u64 },
    #[error("an earlier transaction is missing, the next nonce is {expected}")]
    NonceTooHigh { expected: u64 },
    #[error("the balance does not cover the amount and the highest possible fee")]
    InsufficientBalance,
    #[error("the gas limit is too low, at least {required} is needed")]
    GasLimitTooLow { required: u64 },
    #[error("the fee is below the current base fee")]
    FeeTooLow,
    #[error("contracts are not supported yet")]
    ContractsNotSupported,
    #[error("a contract call can use at most {} gas", MAX_CALL_GAS)]
    GasLimitTooHigh,
    #[error("the code of the contract is longer than {} bytes", MAX_INIT_CODE_LEN)]
    CodeTooLarge,
    #[error("the EVM rejects the transaction")]
    Rejected,
    #[error(transparent)]
    Stake(StakeError),
    #[error(transparent)]
    Session(#[from] SessionError),
    #[error("the sponsor cannot pay the highest possible fee")]
    SponsorCannotPay,
}

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error(transparent)]
    Invalid(#[from] InvalidTransaction),
    /// Valid, but there is no room left. May go into a later block.
    #[error("the block is full")]
    BlockFull,
    #[error(transparent)]
    Storage(#[from] anyhow::Error),
}

/// Read access to the balances after one block.
pub struct Ledger<'a, S>(State<'a, S>);

impl<'a, S: StateStore> Ledger<'a, S> {
    pub fn at(header: &Header, store: &'a S) -> Self {
        Self(State::new(store, header.height))
    }

    pub fn account(&self, address: Address) -> anyhow::Result<Account> {
        self.0.account(address)
    }

    /// Root of the stored state. Differs from the header if the storage lost data.
    pub fn state_root(&self) -> anyhow::Result<Hash> {
        self.0.root()
    }

    /// Code of a contract, or `None` for any other address.
    pub fn code(&self, address: Address) -> anyhow::Result<Option<Vec<u8>>> {
        Ok(self.0.code(address)?.map(|code| code.bytes.clone()))
    }

    /// Whether this action runs a contract, if it takes effect once there are any.
    /// Such a transaction does not know in advance how much gas it needs.
    pub fn runs_code(&self, action: &Action) -> anyhow::Result<bool> {
        runs_code(action, true, true, |address| {
            Ok(self.0.code(address)?.is_some())
        })
    }

    /// Gas for an account that this action would create, on top of
    /// [`super::required_gas`]. Only has to be paid from the upgrade with sessions on,
    /// and not for the steps of a batch, which pay while they run.
    pub fn new_account_gas(&self, sender: Address, action: &Action) -> anyhow::Result<u64> {
        let is_new = |address| {
            let is_empty = self.0.account(address)? == Account::default();
            Ok(is_empty && self.0.code(address)?.is_none())
        };
        new_account_gas(sender, action, is_new)
    }

    /// Sessions of an account, some of which may have ended by now.
    pub fn sessions(&self, address: Address) -> anyhow::Result<Sessions> {
        self.0.sessions(address)
    }

    /// The links that this validator has to show in the block after this one, if it
    /// builds that.
    pub fn links(&self, validator: Address) -> anyhow::Result<Option<Commitment>> {
        let period = self.0.overview()?.map_or(0, |overview| overview.period);
        Ok(self.0.commitments(validator)?.active(period))
    }

    /// `None` before the first block with stakes.
    pub fn staking(&self) -> anyhow::Result<Option<Overview>> {
        self.0.overview()
    }

    /// Without the stake that waits for the next election, see [`Self::newcomers`].
    pub fn validator(&self, address: Address) -> anyhow::Result<Option<Validator>> {
        Ok(self.settled()?.validator(address)?.map(|(known, _)| known))
    }

    /// Stake of this validator that earns nothing until the next election.
    pub fn newcomers(&self, validator: Address) -> anyhow::Result<Pot> {
        let known = self.settled()?.validator(validator)?;
        Ok(known.map_or_else(Pot::default, |(_, waiting)| waiting))
    }

    /// All stake of this validator, which counts in the next election.
    pub fn stake_of(&self, validator: Address) -> anyhow::Result<Amount> {
        let Some((known, waiting)) = self.settled()?.validator(validator)? else {
            return Ok(Amount::ZERO);
        };
        let all = known.stake.money.checked_add(waiting.money);
        all.ok_or_else(overflow)
    }

    /// Without what waits for the next election, see [`Self::new_stakes`].
    pub fn staker(&self, address: Address) -> anyhow::Result<Staker> {
        Ok(self.settled()?.staker(address)?.0)
    }

    /// What an account has delegated since the last election.
    pub fn new_stakes(&self, address: Address) -> anyhow::Result<Vec<Newcomer>> {
        Ok(self.settled()?.staker(address)?.1)
    }

    fn settled(&self) -> anyhow::Result<Settled<'a, S>> {
        let period = self.0.overview()?.map_or(0, |overview| overview.period);
        Ok(Settled::new(self.0, period))
    }

    /// What a stake on its way back is worth now.
    pub fn unbonding(&self, entry: &Unbonding) -> anyhow::Result<Amount> {
        let pot = self.0.unbonding(entry.validator, entry.period)?;
        Ok(pot.value_of(entry.shares))
    }

    /// Content of one slot of a contract. Zero if it is empty.
    pub fn storage(&self, address: Address, slot: Hash) -> anyhow::Result<Hash> {
        self.0.storage(address, slot)
    }

    /// Current key of an account, or `None` if it never sent a transaction.
    pub fn public_key(&self, address: Address) -> anyhow::Result<Option<PublicKey>> {
        self.0.public_key(address)
    }
}

/// What the builder of a block shows of its secrets.
pub(super) enum Reveal {
    /// Zero if there is nothing to show.
    Link(Hash),
    /// The block will never exist.
    Unknown,
}

/// Runs the transactions of one block on top of its parent.
pub(super) struct Execution<'a, S> {
    spec: &'a ChainSpec,
    rules: &'a Rules,
    parent: &'a Header,
    state: State<'a, S>,
    slot: u64,
    validators: ValidatorSet,
    proposer: Address,
    base_fee: Amount,
    /// Everything touched so far, which hides what is in `state`.
    accounts: BTreeMap<Address, Account>,
    keys: BTreeMap<Address, PublicKey>,
    codes: BTreeMap<Address, Arc<Code>>,
    storage: BTreeMap<(Address, Hash), Hash>,
    /// Ids of old blocks that were read already. `BLOCKHASH` costs far less than a slot,
    /// so a block can ask for the same few ones more than a million times.
    old_ids: RefCell<BTreeMap<Hash, Hash>>,
    /// `None` as long as there are no stakes.
    stakes: Option<Book<'a, S>>,
    /// `None` before the upgrade with batches, sessions and random numbers.
    random: Option<Random>,
    sessions: BTreeMap<Address, Sessions>,
    commitments: BTreeMap<Address, Commitments>,
    outcomes: Vec<Outcome>,
    /// What the block has done by itself, if anything.
    automatic: Option<Automatic>,
    /// Only for looking at a block that is final already.
    pub(super) tracer: Option<Tracer>,
    len: usize,
    gas_used: u64,
    fees: Amount,
}

impl<'a, S: StateStore> Execution<'a, S> {
    pub fn new(
        spec: &'a ChainSpec,
        parent: &'a Header,
        store: &'a S,
        slot: u64,
        validators: ValidatorSet,
        reveal: Reveal,
    ) -> Result<Self, BlockError> {
        if slot <= parent.slot {
            return Err(BlockError::WrongSlot);
        }
        let mut execution = Self {
            spec,
            rules: spec.rules_at(slot),
            parent,
            state: State::new(store, parent.height),
            slot,
            proposer: validators.proposer_address(slot),
            validators,
            base_fee: next_base_fee(spec, parent, slot),
            accounts: BTreeMap::new(),
            keys: BTreeMap::new(),
            codes: BTreeMap::new(),
            storage: BTreeMap::new(),
            old_ids: RefCell::default(),
            stakes: None,
            random: None,
            sessions: BTreeMap::new(),
            commitments: BTreeMap::new(),
            outcomes: Vec::new(),
            automatic: None,
            tracer: None,
            len: block_overhead(spec.version_at(slot)),
            gas_used: 0,
            fees: Amount::ZERO,
        };
        // Whether the builder has shown a link. `None` for a block that will never exist
        let shown = match reveal {
            Reveal::Link(link) => Some(link != Hash::default()),
            Reveal::Unknown => None,
        };
        if spec.extended_at(slot) {
            execution.start_extended(reveal)?;
        }
        if spec.services_at(slot) && !spec.services_at(parent.slot) {
            execution.install_services()?;
        }
        if spec.revised_at(slot) && !spec.revised_at(parent.slot) {
            // Their storage and their KISI stay as they are
            for (address, code) in system::revised() {
                execution.codes.insert(address, code);
            }
        }
        execution.open_stakes()?;
        if spec.services_at(slot)
            && let Some(shown) = shown
        {
            execution.call_automatically(shown)?;
        }
        Ok(execution)
    }

    /// Finds the random number, and writes down what contracts can ask for.
    fn start_extended(&mut self, reveal: Reveal) -> Result<(), BlockError> {
        let (parent, parent_id) = (self.parent, self.parent.id());
        let is_revised = self.spec.revised_at(self.slot);
        let height = parent.height + 1;
        let random = match reveal {
            Reveal::Unknown => Random::guess(&parent.random, &parent_id),
            Reveal::Link(link) => {
                // Those of the period in which the builder was elected, even if this
                // block starts the next one
                let period = self.state.overview()?.map_or(0, |o| o.period);
                let mut commitments = self.state.commitments(self.proposer)?;
                if !commitments.show(period, link) {
                    return Err(BlockError::WrongLink);
                }
                if link != Hash::default() {
                    self.commitments.insert(self.proposer, commitments);
                }
                let parent_id = (!is_revised).then_some(&parent_id);
                Random::next(&parent.random, parent_id, height, link)
            }
        };
        self.random = Some(random);
        if !self.spec.extended_at(parent.slot) {
            for (address, code) in system::contracts() {
                let mut account = World::account(self, address)?;
                account.nonce = account.nonce.max(1);
                self.accounts.insert(address, account);
                self.codes.insert(address, code);
            }
        }
        let history = (system::HISTORY, system::history_slot(parent.height));
        self.storage.insert(history, parent_id);
        let numbers = (system::KISI_RANDOM, system::random_slot(height));
        self.storage.insert(numbers, random.mix);
        if is_revised {
            self.note_link(height, &random)?;
        }
        Ok(())
    }

    /// Writes down which numbers are new, because their builder has shown a link.
    fn note_link(&mut self, height: u64, random: &Random) -> anyhow::Result<()> {
        let linked = if random.reveal == Hash::default() {
            let before = system::linked_slot(self.parent.height);
            self.state.storage(system::KISI_RANDOM, before)?
        } else {
            let newest = (system::KISI_RANDOM, system::newest_link_slot());
            self.storage.insert(newest, random.mix);
            system::word(height)
        };
        let place = (system::KISI_RANDOM, system::linked_slot(height));
        self.storage.insert(place, linked);
        Ok(())
    }

    /// What the order of the next validators depends on. Nobody knows it before the last
    /// block of the old period is final.
    fn election_seed(&self) -> anyhow::Result<Hash> {
        let parent = self.parent;
        let mut known = if parent.has_random() {
            parent.random.mix
        } else {
            parent.id()
        };
        if self.spec.revised_at(self.slot) {
            // Blocks without a link would only add more attempts for whoever makes them
            let linked = system::linked_slot(parent.height);
            if self.state.storage(system::KISI_RANDOM, linked)? != Hash::default() {
                let newest = system::newest_link_slot();
                known = self.state.storage(system::KISI_RANDOM, newest)?;
            }
        }
        Ok(tagged_hash("KISI-v1/election", &[&known]))
    }

    /// Before the first transaction, so that all of them belong to the new period.
    fn open_stakes(&mut self) -> anyhow::Result<()> {
        let Some(rules) = self.spec.staking_at(self.slot) else {
            return Ok(());
        };
        let mut book = Book::open(
            self.state,
            rules,
            &self.validators,
            self.slot,
            self.spec.revised_at(self.slot),
        )?;
        if book.is_period_over(self.slot) {
            let start = book.rewards_from().unwrap_or(self.slot);
            let emitted = self.spec.emitted_at(self.slot, start);
            let seed = self.election_seed()?;
            let payout = book.start_period(&self.validators, self.slot, emitted, seed)?;
            self.pay_out(payout)?;
            self.fill_faucet(rules)?;
        }
        self.stakes = Some(book);
        Ok(())
    }

    fn fill_faucet(&mut self, rules: &StakingRules) -> anyhow::Result<()> {
        let Some((faucet, limit)) = rules.faucet else {
            return Ok(());
        };
        let community = self.spec.genesis().community_pool;
        let mut pool = World::account(self, community)?;
        let missing = limit.checked_sub(World::account(self, faucet)?.balance);
        let gift = missing.unwrap_or_default().min(pool.balance);
        pool.balance = pool.balance.checked_sub(gift).ok_or_else(overflow)?;
        self.accounts.insert(community, pool);
        self.credit(faucet, gift)
    }

    fn pay_out(&mut self, payout: Payout) -> anyhow::Result<()> {
        self.credit(self.spec.genesis().community_pool, payout.community)?;
        for (address, amount) in payout.accounts {
            self.credit(address, amount)?;
        }
        Ok(())
    }

    /// What this would do to the stakes. Nothing has changed yet.
    pub fn try_stake(
        &self,
        sender: Address,
        key: Option<&PublicKey>,
        action: &StakeAction,
    ) -> Result<(Book<'a, S>, Payout), ApplyError> {
        let book = self.stakes.as_ref().ok_or(StakeError::NotSupported)?;
        let request = Request {
            sender,
            key,
            slot: self.slot,
            stakes_since: self.spec.staking_from().unwrap_or(u64::MAX),
            network: self.spec.hash(),
        };
        let mut book = book.clone();
        let payout = book.apply(&request, action)?;
        Ok((book, payout))
    }

    /// Whether the transaction needs the EVM. A plain transfer does not, and the
    /// result would be the same.
    fn runs_code(&self, action: &Action) -> anyhow::Result<bool> {
        if !self.spec.contracts_at(self.slot) {
            return Ok(false);
        }
        let is_extended = self.random.is_some();
        let is_revised = self.spec.revised_at(self.slot);
        runs_code(action, is_extended, is_revised, |address| {
            Ok(self.code(address)?.is_some())
        })
    }

    /// Whether nothing is known about this address.
    fn is_new(&self, address: Address) -> anyhow::Result<bool> {
        let is_empty = World::account(self, address)? == Account::default();
        Ok(is_empty && self.code(address)?.is_none())
    }

    fn sessions_of(&self, address: Address) -> anyhow::Result<Sessions> {
        match self.sessions.get(&address) {
            Some(sessions) => Ok(sessions.clone()),
            None => self.state.sessions(address),
        }
    }

    pub(super) fn environment(&self) -> Environment {
        let genesis = self.spec.genesis();
        Environment {
            chain_id: genesis.chain_id,
            height: self.parent.height + 1,
            time: genesis.slot_time(self.slot),
            proposer: self.proposer,
            gas_limit: self.rules.gas_limit,
            base_fee: self.base_fee,
            parent: self.parent.id(),
            random: self.random.map(|random| random.mix),
            is_revised: self.spec.revised_at(self.slot),
        }
    }

    /// Runs one transaction. On error, nothing has changed.
    pub fn apply(&mut self, tx: &Transaction) -> Result<(), ApplyError> {
        let body = &tx.body;
        let action = &body.action;

        let is_extended = self.random.is_some();
        let is_new = action.is_extended() || !matches!(tx.signature, Signature::MlDsa44(_));
        if is_new && !is_extended {
            return Err(InvalidTransaction::from(TransactionError::NotSupported).into());
        }
        let tx_len = tx.encode().len();
        let mut gas = required_gas(self.rules, action, tx_len);
        let runs_code = self.runs_code(action)?;
        // Later, everything above that is only for new data
        if runs_code && body.gas_limit > MAX_CALL_GAS && !is_extended {
            return Err(InvalidTransaction::GasLimitTooHigh.into());
        }
        let mut new_account = 0;
        if is_extended {
            new_account = new_account_gas(body.sender, action, |address| self.is_new(address))?;
            gas = gas.saturating_add(new_account);
        }
        let len = self.len + tx_len;
        // Nobody knows how much gas a contract uses before it has run
        let reserved = if runs_code {
            body.gas_limit.max(gas)
        } else {
            gas
        };
        let gas_after = self.gas_used.saturating_add(reserved);
        if len > self.rules.max_block_len as usize || gas_after > self.rules.gas_limit {
            return Err(ApplyError::BlockFull);
        }

        let sender = World::account(self, body.sender)?;
        let expected = sender.nonce;
        if body.nonce < expected {
            return Err(InvalidTransaction::NonceTooLow { expected }.into());
        }
        if body.nonce > expected {
            return Err(InvalidTransaction::NonceTooHigh { expected }.into());
        }
        if body.gas_limit < gas {
            return Err(InvalidTransaction::GasLimitTooLow { required: gas }.into());
        }
        if body.max_fee_per_gas < self.base_fee && !action.is_free() {
            return Err(InvalidTransaction::FeeTooLow.into());
        }
        let max_cost = body
            .max_cost()
            .ok_or(TransactionError::CostOverflow)
            .map_err(InvalidTransaction::from)?;
        if sender.balance < max_cost {
            return Err(InvalidTransaction::InsufficientBalance.into());
        }
        let sponsor_key = match action.sponsor() {
            Some(sponsor) => {
                let balance = World::account(self, sponsor)?.balance;
                if body.max_fee().is_none_or(|fee| balance < fee) {
                    return Err(InvalidTransaction::SponsorCannotPay.into());
                }
                World::key(self, sponsor)?
            }
            None => None,
        };
        if action.needs_contracts() && !self.spec.contracts_at(self.slot) {
            return Err(InvalidTransaction::ContractsNotSupported.into());
        }
        if matches!(action, Action::Create { init_code, .. } if init_code.len() > MAX_INIT_CODE_LEN)
        {
            return Err(InvalidTransaction::CodeTooLarge.into());
        }

        // The signature comes last, because it is by far the slowest check
        let stored_key = World::key(self, body.sender)?;
        let time = self.spec.genesis().slot_time(self.slot);
        let uses_sessions =
            tx.signature.in_session().is_some() || matches!(action, Action::Session(_));
        let mut sessions = match uses_sessions {
            true => self.sessions_of(body.sender)?,
            false => Sessions::default(),
        };
        let mut after = sessions.clone();
        let signed_in = after.charge(tx, time).map_err(InvalidTransaction::from)?;
        if let Action::Session(action) = action {
            let result = sessions.apply(body.nonce, time, action);
            result.map_err(InvalidTransaction::from)?;
        }
        let staked = match action {
            Action::Stake(action) => {
                let key = tx.public_key.as_ref().or(stored_key.as_ref());
                Some(self.try_stake(body.sender, key, action)?)
            }
            _ => None,
        };
        let extended = is_extended.then_some(Extended {
            session: signed_in.as_ref(),
            sponsor_key: sponsor_key.as_ref(),
        });
        tx.verify_with(self.spec.genesis().chain_id, stored_key.as_ref(), extended)
            .map_err(InvalidTransaction::from)?;

        let price = if action.is_free() {
            Amount::ZERO
        } else {
            let above_base = body.max_fee_per_gas.checked_sub(self.base_fee);
            let tip = body.max_tip_per_gas.min(above_base.ok_or_else(overflow)?);
            self.base_fee.checked_add(tip).ok_or_else(overflow)?
        };
        let mut outcome = if let Some(steps) = action.steps() {
            self.run_steps(tx, steps, price)?
        } else if runs_code {
            self.run_code(tx, price, gas - new_account, new_account)?
        } else {
            self.transfer(tx, sender, price, gas)?
        };
        if let Some((book, payout)) = staked {
            if let Some(amount) = payout.told {
                outcome.output = amount.units().to_be_bytes().to_vec();
            }
            self.stakes = Some(book);
            self.pay_out(payout)?;
        }

        // From here on nothing can fail, except if the state is corrupt
        let fee = price
            .checked_mul(outcome.receipt.gas_used)
            .ok_or_else(overflow)?;
        self.fees = self.fees.checked_add(fee).ok_or_else(overflow)?;
        self.gas_used += outcome.receipt.gas_used;
        self.len = len;
        if let Some(session) = signed_in {
            let steps = action.to_steps().filter(|_| outcome.receipt.success);
            let own_fee = if sponsor_key.is_some() {
                Amount::ZERO
            } else {
                fee
            };
            let value = match steps {
                Some(_) => action.value(),
                None => Amount::ZERO,
            };
            let cost = own_fee.checked_add(value).ok_or_else(overflow)?;
            let spent = sessions.spend(session.number, cost, &steps.unwrap_or_default());
            spent.map_err(|_| overflow())?;
            self.sessions.insert(body.sender, sessions);
        } else if matches!(action, Action::Session(_)) {
            self.sessions.insert(body.sender, sessions);
        }
        if let Some(key) = &tx.public_key {
            self.keys.insert(body.sender, key.clone());
        }
        if let Action::RotateKey { new_key } = action {
            self.keys.insert(body.sender, new_key.clone());
            // Whoever changes the key may fear that somebody else has it
            if is_extended && !self.sessions_of(body.sender)?.is_empty() {
                self.sessions.insert(body.sender, Sessions::default());
            }
        }
        let now = self.stakes.as_ref().map(Book::period);
        if let Action::Stake(StakeAction::CheckInWithLink { period, link }) = action
            && now == Some(*period)
        {
            let mut commitments = match self.commitments.get(&body.sender) {
                Some(commitments) => *commitments,
                None => self.state.commitments(body.sender)?,
            };
            commitments.commit(*period, *link);
            self.commitments.insert(body.sender, commitments);
        }
        self.outcomes.push(outcome);
        Ok(())
    }

    fn run_code(
        &mut self,
        tx: &Transaction,
        price: Amount,
        gas: u64,
        state_gas: u64,
    ) -> Result<Outcome, ApplyError> {
        let body = &tx.body;
        let (to, input) = match &body.action {
            Action::Call { to, input, .. } => (Some(*to), input),
            Action::Create { init_code, .. } => (None, init_code),
            _ => return Err(overflow().into()),
        };
        let call = Call {
            sender: body.sender,
            nonce: body.nonce,
            to,
            value: body.action.value(),
            input,
            gas_limit: body.gas_limit,
            gas_price: price,
            intrinsic_gas: gas,
            intrinsic_state_gas: state_gas,
            work_limit: MAX_CALL_GAS,
            unpaid: false,
        };
        let mut tracer = self.tracer.take();
        let ran = evm::run(self, &self.environment(), &call, tracer.as_mut());
        self.tracer = tracer;
        let ran = ran.map_err(|error| match error {
            CallError::Rejected(_) => ApplyError::Invalid(InvalidTransaction::Rejected),
            CallError::Storage(error) => ApplyError::Storage(error),
        })?;
        let mut outcome = ran.outcome;
        outcome.output.truncate(MAX_KEPT_OUTPUT);
        self.keep(ran.changes);
        Ok(outcome)
    }

    fn keep(&mut self, changes: Changes) {
        self.accounts.extend(changes.accounts);
        self.codes.extend(changes.codes);
        self.storage.extend(changes.storage);
    }

    /// Runs all steps of a batch, and pays for them. If one fails, the others have no
    /// effect either.
    fn run_steps(
        &mut self,
        tx: &Transaction,
        steps: &[Step],
        price: Amount,
    ) -> Result<Outcome, ApplyError> {
        let body = &tx.body;
        let base = required_gas(self.rules, &body.action, tx.encode().len());
        let limit = body.gas_limit;
        let batch = Steps {
            sender: body.sender,
            steps,
            limit,
            base,
            price,
            unpaid: false,
        };
        let mut tracer = self.tracer.take();
        let ran = run_steps(self, &self.environment(), &batch, tracer.as_mut());
        self.tracer = tracer;
        let (mut outcome, changes) = ran.map_err(|error| match error {
            CallError::Rejected(_) => ApplyError::Invalid(InvalidTransaction::Rejected),
            CallError::Storage(error) => ApplyError::Storage(error),
        })?;
        outcome.output.truncate(MAX_KEPT_OUTPUT);
        self.keep(changes);

        let payer = body.action.sponsor().unwrap_or(body.sender);
        let fee = price.checked_mul(outcome.receipt.gas_used);
        let mut account = World::account(self, payer)?;
        let balance = fee.and_then(|fee| account.balance.checked_sub(fee));
        account.balance = balance.ok_or_else(overflow)?;
        self.accounts.insert(payer, account);
        let mut sender = World::account(self, body.sender)?;
        sender.nonce = body.nonce + 1;
        self.accounts.insert(body.sender, sender);
        Ok(outcome)
    }

    fn transfer(
        &mut self,
        tx: &Transaction,
        mut sender: Account,
        price: Amount,
        gas: u64,
    ) -> anyhow::Result<Outcome> {
        let body = &tx.body;
        let value = body.action.value();
        sender.nonce += 1;
        sender.balance = price
            .checked_mul(gas)
            .and_then(|fee| fee.checked_add(value))
            .and_then(|cost| sender.balance.checked_sub(cost))
            .ok_or_else(overflow)?;
        let recipient = match body.action {
            Action::Call { to, .. } => {
                // The recipient may be the sender, whose account just changed
                let mut account = if to == body.sender {
                    sender
                } else {
                    World::account(self, to)?
                };
                account.balance = account.balance.checked_add(value).ok_or_else(overflow)?;
                Some((to, account))
            }
            _ => None,
        };
        self.accounts.insert(body.sender, sender);
        self.accounts.extend(recipient);
        Ok(Outcome::plain(gas))
    }

    /// Pays out the fees and computes the header. `transactions` are the ones
    /// that were applied.
    pub fn finish(
        mut self,
        transactions: &[Transaction],
    ) -> Result<(Header, BlockResult), BlockError> {
        let (community, proposer_share) = split_fees(self.rules, self.fees).ok_or_else(overflow)?;
        // One after the other, in case both are the same account
        self.credit(self.spec.genesis().community_pool, community)?;
        self.credit(self.proposer, proposer_share)?;

        let mut changes = BTreeMap::new();
        for (address, account) in &self.accounts {
            changes.insert(StateKey::Account(*address).hash(), encode_account(account));
        }
        for (address, key) in &self.keys {
            let encoded = borsh::to_vec(key).expect("writing to a Vec cannot fail");
            changes.insert(StateKey::PublicKey(*address).hash(), Some(encoded));
        }
        for (address, code) in &self.codes {
            let encoded = borsh::to_vec(&**code).expect("writing to a Vec cannot fail");
            changes.insert(StateKey::Code(*address).hash(), Some(encoded));
        }
        for ((address, slot), value) in &self.storage {
            // An empty slot is absent instead of stored as zero
            let value = (*value != [0; 32]).then(|| value.to_vec());
            changes.insert(StateKey::Storage(*address, *slot).hash(), value);
        }
        for (address, sessions) in &self.sessions {
            let encoded = borsh::to_vec(sessions).expect("writing to a Vec cannot fail");
            let value = (!sessions.is_empty()).then_some(encoded);
            changes.insert(StateKey::Sessions(*address).hash(), value);
        }
        for (address, commitments) in &self.commitments {
            let encoded = borsh::to_vec(commitments).expect("writing to a Vec cannot fail");
            changes.insert(StateKey::Commitments(*address).hash(), Some(encoded));
        }
        let (stakes, elected) = self.stakes.take().map(Book::close).unwrap_or_default();
        changes.extend(stakes.into_iter().map(|(key, value)| (key.hash(), value)));
        let update = self.state.commit(changes)?;
        let results_root = if self.spec.contracts_at(self.slot) {
            let automatic = self.automatic.iter().map(|automatic| &automatic.receipt);
            let receipts = self.outcomes.iter().map(|outcome| &outcome.receipt);
            results_root(receipts.chain(automatic))
        } else {
            NO_RESULTS
        };
        let header = Header {
            version: self.spec.version_at(self.slot),
            height: self.parent.height + 1,
            slot: self.slot,
            parent: self.parent.id(),
            state_root: update.root,
            transactions_root: transactions_root(transactions),
            witness_root: witness_root(transactions),
            results_root,
            validators_root: self.validators.root(),
            proposer: self.proposer,
            gas_used: self.gas_used,
            base_fee: self.base_fee,
            random: self.random.unwrap_or_default(),
        };
        let outcomes = self.outcomes;
        let result = BlockResult {
            update,
            outcomes,
            automatic: self.automatic,
            elected,
            accounts: self.accounts.into_iter().collect(),
        };
        Ok((header, result))
    }

    fn credit(&mut self, address: Address, amount: Amount) -> anyhow::Result<()> {
        if amount > Amount::ZERO {
            let mut account = World::account(self, address)?;
            account.balance = account.balance.checked_add(amount).ok_or_else(overflow)?;
            self.accounts.insert(address, account);
        }
        Ok(())
    }
}

fn runs_code(
    action: &Action,
    is_extended: bool,
    is_revised: bool,
    has_code: impl FnOnce(Address) -> anyhow::Result<bool>,
) -> anyhow::Result<bool> {
    Ok(match action {
        Action::Call { to, input, .. } => {
            !input.is_empty() || evm::is_built_in(*to, is_extended, is_revised) || has_code(*to)?
        }
        Action::Create { .. } | Action::Batch { .. } | Action::Sponsored { .. } => true,
        Action::RotateKey { .. } | Action::Stake(_) | Action::Session(_) => false,
    })
}

/// See [`Ledger::new_account_gas`].
fn new_account_gas(
    sender: Address,
    action: &Action,
    is_new: impl FnOnce(Address) -> anyhow::Result<bool>,
) -> anyhow::Result<u64> {
    let creates = match action {
        Action::Call { to, value, .. } => *value > Amount::ZERO && *to != sender && is_new(*to)?,
        Action::Create { .. } => true,
        _ => false,
    };
    Ok(if creates { NEW_ACCOUNT_GAS } else { 0 })
}

/// The same for a call that is only tried out. `None` creates a contract.
pub(super) fn new_account_gas_of(
    world: &impl World,
    sender: Address,
    to: Option<Address>,
    value: Amount,
) -> anyhow::Result<u64> {
    let creates = match to {
        Some(to) => {
            value > Amount::ZERO
                && to != sender
                && world.account(to)? == Account::default()
                && world.code(to)?.is_none()
        }
        None => true,
    };
    Ok(if creates { NEW_ACCOUNT_GAS } else { 0 })
}

/// The steps of a batch, and what may be used for them.
pub(super) struct Steps<'a> {
    pub sender: Address,
    pub steps: &'a [Step],
    pub limit: u64,
    /// Gas that it uses before the first step, as [`required_gas`] tells.
    pub base: u64,
    pub price: Amount,
    /// See [`Call::unpaid`].
    pub unpaid: bool,
}

/// Runs the steps of a batch one after the other. Leaves out the fee and the nonce.
pub(super) fn run_steps(
    world: &impl World,
    environment: &Environment,
    batch: &Steps<'_>,
    mut tracer: Option<&mut Tracer>,
) -> Result<(Outcome, Changes), CallError> {
    let Steps {
        sender,
        steps,
        limit,
        base,
        price,
        unpaid,
    } = *batch;
    let storage = |error: anyhow::Error| CallError::Storage(error);
    let steps_gas = STEP_GAS * steps.len() as u64;
    // Each step pays its own share when it starts
    let mut used = base.saturating_sub(steps_gas);
    let mut work = used;
    let mut overlay = Overlay {
        world,
        changes: Changes::default(),
        emptied: BTreeSet::new(),
    };
    let nonce = world.account(sender).map_err(storage)?.nonce;
    let mut outcome = Outcome::plain(0);
    for step in steps {
        let left = limit.saturating_sub(used);
        let is_new = step.value > Amount::ZERO
            && step.to != sender
            && overlay.account(step.to).map_err(storage)? == Account::default()
            && overlay.code(step.to).map_err(storage)?.is_none();
        let state_gas = if is_new { NEW_ACCOUNT_GAS } else { 0 };
        let work_left = MAX_CALL_GAS.saturating_sub(work);
        if left < STEP_GAS + state_gas || work_left < STEP_GAS {
            return Ok((evm::failure(limit, Vec::new()), Changes::default()));
        }
        // The EVM takes the highest fee from the sender before it starts, and gives
        // back the rest afterwards. Whoever really pays does so at the end, so the
        // sender gets this money only for a moment
        let mut account = overlay.account(sender).map_err(storage)?;
        account.nonce = nonce;
        let lent = price.checked_mul(left).ok_or_else(overflow);
        let lent = lent.map_err(storage)?;
        let balance = account.balance.checked_add(lent).ok_or_else(overflow);
        account.balance = balance.map_err(storage)?;
        overlay.changes.accounts.insert(sender, account);
        let call = Call {
            sender,
            nonce,
            to: Some(step.to),
            value: step.value,
            input: &step.input,
            gas_limit: left,
            gas_price: price,
            intrinsic_gas: STEP_GAS,
            intrinsic_state_gas: state_gas,
            work_limit: work_left,
            unpaid,
        };
        let Ran {
            outcome: ran,
            changes,
            work: worked,
        } = evm::run(&overlay, environment, &call, tracer.as_deref_mut())?;
        overlay.changes.accounts.extend(changes.accounts);
        overlay.changes.codes.extend(changes.codes);
        overlay.changes.storage.extend(changes.storage);

        used += ran.receipt.gas_used;
        work += worked;
        let rest = price.checked_mul(left - ran.receipt.gas_used);
        let mut account = overlay.account(sender).map_err(storage)?;
        let balance = rest.and_then(|rest| account.balance.checked_sub(rest));
        account.balance = balance.ok_or_else(overflow).map_err(storage)?;
        overlay.changes.accounts.insert(sender, account);
        if !ran.receipt.success {
            return Ok((evm::failure(used, ran.output), Changes::default()));
        }
        outcome.receipt.logs.extend(ran.receipt.logs);
        outcome.output = ran.output;
    }
    outcome.receipt = Receipt {
        gas_used: used,
        ..outcome.receipt
    };
    Ok((outcome, overlay.changes))
}

/// The ledger as the next step of a batch sees it.
pub(super) struct Overlay<'a, W> {
    pub world: &'a W,
    pub changes: Changes,
    /// Accounts whose slots in `world` do not count.
    pub emptied: BTreeSet<Address>,
}

impl<W: World> World for Overlay<'_, W> {
    fn account(&self, address: Address) -> anyhow::Result<Account> {
        match self.changes.accounts.get(&address) {
            Some(account) => Ok(*account),
            None => self.world.account(address),
        }
    }

    fn code(&self, address: Address) -> anyhow::Result<Option<Arc<Code>>> {
        match self.changes.codes.get(&address) {
            Some(code) => Ok(Some(code.clone())),
            None => self.world.code(address),
        }
    }

    fn storage(&self, address: Address, slot: Hash) -> anyhow::Result<Hash> {
        match self.changes.storage.get(&(address, slot)) {
            Some(value) => Ok(*value),
            None if self.emptied.contains(&address) => Ok([0; 32]),
            None => self.world.storage(address, slot),
        }
    }

    fn key(&self, address: Address) -> anyhow::Result<Option<PublicKey>> {
        self.world.key(address)
    }
}

/// What the transactions of this block see: the state before it, and everything
/// that the earlier ones have changed.
impl<S: StateStore> World for Execution<'_, S> {
    fn account(&self, address: Address) -> anyhow::Result<Account> {
        match self.accounts.get(&address) {
            Some(account) => Ok(*account),
            None => self.state.account(address),
        }
    }

    fn code(&self, address: Address) -> anyhow::Result<Option<Arc<Code>>> {
        match self.codes.get(&address) {
            Some(code) => Ok(Some(code.clone())),
            None => self.state.code(address),
        }
    }

    fn storage(&self, address: Address, slot: Hash) -> anyhow::Result<Hash> {
        if let Some(value) = self.storage.get(&(address, slot)) {
            return Ok(*value);
        }
        if address != system::HISTORY {
            return self.state.storage(address, slot);
        }
        // Nothing but the start of a block writes to this contract
        if let Some(id) = self.old_ids.borrow().get(&slot) {
            return Ok(*id);
        }
        let id = self.state.storage(address, slot)?;
        self.old_ids.borrow_mut().insert(slot, id);
        Ok(id)
    }

    fn key(&self, address: Address) -> anyhow::Result<Option<PublicKey>> {
        match self.keys.get(&address) {
            Some(key) => Ok(Some(key.clone())),
            None => self.state.public_key(address),
        }
    }
}
