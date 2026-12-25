use std::{collections::BTreeMap, sync::Arc};

use super::{
    BlockError, BlockResult, NO_RESULTS, encode_account, next_base_fee, overflow, required_gas,
    split_fees,
};
use crate::{
    Action, Address, Amount, ChainSpec, Rules, Transaction, TransactionError, ValidatorSet,
    block::{BLOCK_OVERHEAD, Header, results_root, transactions_root, witness_root},
    crypto::{Hash, PublicKey, tagged_hash},
    evm::{
        self, Call, CallError, Code, Environment, MAX_CALL_GAS, MAX_INIT_CODE_LEN, MAX_KEPT_OUTPUT,
        Outcome, World,
    },
    staking::{
        Book, Overview, Payout, Request, StakeAction, StakeError, Staker, StakingRules, Unbonding,
        Validator,
    },
    state::{Account, State, StateKey, StateStore},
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
        runs_code(action, |address| Ok(self.0.code(address)?.is_some()))
    }

    /// `None` before the first block with stakes.
    pub fn staking(&self) -> anyhow::Result<Option<Overview>> {
        self.0.overview()
    }

    pub fn validator(&self, address: Address) -> anyhow::Result<Option<Validator>> {
        self.0.validator(address)
    }

    pub fn staker(&self, address: Address) -> anyhow::Result<Staker> {
        self.0.staker(address)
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
    /// `None` as long as there are no stakes.
    stakes: Option<Book<'a, S>>,
    outcomes: Vec<Outcome>,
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
            stakes: None,
            outcomes: Vec::new(),
            len: BLOCK_OVERHEAD,
            gas_used: 0,
            fees: Amount::ZERO,
        };
        execution.open_stakes()?;
        Ok(execution)
    }

    /// Before the first transaction, so that all of them belong to the new period.
    fn open_stakes(&mut self) -> anyhow::Result<()> {
        let Some(rules) = self.spec.staking_at(self.slot) else {
            return Ok(());
        };
        let mut book = Book::open(self.state, rules, &self.validators, self.slot)?;
        if book.is_period_over(self.slot) {
            let start = book.rewards_from().unwrap_or(self.slot);
            let emitted = self.spec.emitted_at(self.slot, start);
            // Nobody knows it before the last block of the old period is final
            let seed = tagged_hash("KISI-v1/election", &[&self.parent.id()]);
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
        runs_code(action, |address| Ok(self.code(address)?.is_some()))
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
        }
    }

    /// Runs one transaction. On error, nothing has changed.
    pub fn apply(&mut self, tx: &Transaction) -> Result<(), ApplyError> {
        let body = &tx.body;
        let action = &body.action;

        let tx_len = tx.encode().len();
        let gas = required_gas(self.rules, action, tx_len);
        let runs_code = self.runs_code(action)?;
        if runs_code && body.gas_limit > MAX_CALL_GAS {
            return Err(InvalidTransaction::GasLimitTooHigh.into());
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
        if action.needs_contracts() && !self.spec.contracts_at(self.slot) {
            return Err(InvalidTransaction::ContractsNotSupported.into());
        }
        if matches!(action, Action::Create { init_code, .. } if init_code.len() > MAX_INIT_CODE_LEN)
        {
            return Err(InvalidTransaction::CodeTooLarge.into());
        }

        // The signature comes last, because it is by far the slowest check
        let stored_key = match self.keys.get(&body.sender) {
            Some(key) => Some(key.clone()),
            None => self.state.public_key(body.sender)?,
        };
        let staked = match action {
            Action::Stake(action) => {
                let key = tx.public_key.as_ref().or(stored_key.as_ref());
                Some(self.try_stake(body.sender, key, action)?)
            }
            _ => None,
        };
        tx.verify(self.spec.genesis().chain_id, stored_key.as_ref())
            .map_err(InvalidTransaction::from)?;

        let price = if action.is_free() {
            Amount::ZERO
        } else {
            let above_base = body.max_fee_per_gas.checked_sub(self.base_fee);
            let tip = body.max_tip_per_gas.min(above_base.ok_or_else(overflow)?);
            self.base_fee.checked_add(tip).ok_or_else(overflow)?
        };
        let mut outcome = if runs_code {
            self.run_code(tx, price, gas)?
        } else {
            self.transfer(tx, sender, price, gas)?
        };
        if let Some((book, payout)) = staked {
            // Tells explorers how much the sender got back
            if let Some((_, amount)) = payout.accounts.first() {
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
        if let Some(key) = &tx.public_key {
            self.keys.insert(body.sender, key.clone());
        }
        if let Action::RotateKey { new_key } = action {
            self.keys.insert(body.sender, new_key.clone());
        }
        self.outcomes.push(outcome);
        Ok(())
    }

    fn run_code(
        &mut self,
        tx: &Transaction,
        price: Amount,
        gas: u64,
    ) -> Result<Outcome, ApplyError> {
        let body = &tx.body;
        let (to, input) = match &body.action {
            Action::Call { to, input, .. } => (Some(*to), input),
            Action::Create { init_code, .. } => (None, init_code),
            Action::RotateKey { .. } | Action::Stake(_) => return Err(overflow().into()),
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
        };
        let (mut outcome, changes) =
            evm::run(self, &self.environment(), &call).map_err(|error| match error {
                CallError::Rejected(_) => ApplyError::Invalid(InvalidTransaction::Rejected),
                CallError::Storage(error) => ApplyError::Storage(error),
            })?;
        outcome.output.truncate(MAX_KEPT_OUTPUT);
        self.accounts.extend(changes.accounts);
        self.codes.extend(changes.codes);
        self.storage.extend(changes.storage);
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
            Action::Create { .. } | Action::RotateKey { .. } | Action::Stake(_) => None,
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
        let (stakes, elected) = self.stakes.take().map(Book::close).unwrap_or_default();
        changes.extend(stakes.into_iter().map(|(key, value)| (key.hash(), value)));
        let update = self.state.commit(changes)?;
        let results_root = if self.spec.contracts_at(self.slot) {
            results_root(self.outcomes.iter().map(|outcome| &outcome.receipt))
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
        };
        let outcomes = self.outcomes;
        let result = BlockResult {
            update,
            outcomes,
            elected,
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
    has_code: impl FnOnce(Address) -> anyhow::Result<bool>,
) -> anyhow::Result<bool> {
    Ok(match action {
        Action::Call { to, input, .. } => {
            !input.is_empty() || evm::is_built_in(*to) || has_code(*to)?
        }
        Action::Create { .. } => true,
        Action::RotateKey { .. } | Action::Stake(_) => false,
    })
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
        match self.storage.get(&(address, slot)) {
            Some(value) => Ok(*value),
            None => self.state.storage(address, slot),
        }
    }
}
