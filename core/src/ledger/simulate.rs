use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use super::{
    BlockError, Execution, Reveal,
    execution::{Overlay, Steps, new_account_gas_of, run_steps},
    fees::STEP_GAS,
    required_gas_for, validators_after,
};
use crate::{
    Address, Amount, ChainSpec, Rules, Step,
    block::{Block, Header},
    crypto::Hash,
    evm::{
        self, Call, CallError, Changes, Code, Environment, MAX_CALL_GAS, MAX_INIT_CODE_LEN,
        Outcome, Trace, Tracer, World,
    },
    state::StateStore,
};

/// Highest gas limit that a transaction with contracts can have in `slot`.
pub fn most_gas(spec: &ChainSpec, slot: u64) -> u64 {
    if spec.extended_at(slot) {
        spec.rules_at(slot).gas_limit
    } else {
        MAX_CALL_GAS
    }
}

/// A contract call that is only tried out. Nobody signs it, and it costs nothing.
#[derive(Clone, Debug)]
pub struct Simulation {
    pub sender: Address,
    /// `None` creates a contract with `input` as its code.
    pub to: Option<Address>,
    pub value: Amount,
    pub input: Vec<u8>,
    /// The steps of a batch. If there are any, the three fields above do not count.
    pub steps: Vec<Step>,
    pub gas_limit: u64,
    /// Size of the transaction that would do the same, which decides a part of the
    /// gas. Zero if nobody is going to send it.
    pub encoded_len: usize,
}

/// What should be different from the real state while something is tried out.
#[derive(Clone, Debug, Default)]
pub struct Override {
    pub balance: Option<Amount>,
    pub nonce: Option<u64>,
    pub code: Option<Vec<u8>>,
    /// Whether all slots that are not in `storage` are empty.
    pub is_empty: bool,
    pub storage: BTreeMap<Hash, Hash>,
}

/// The same for the block.
#[derive(Clone, Copy, Debug, Default)]
pub struct BlockOverride {
    pub height: Option<u64>,
    pub time: Option<u64>,
    pub proposer: Option<Address>,
    pub gas_limit: Option<u64>,
    pub base_fee: Option<Amount>,
    pub random: Option<Hash>,
}

/// A block that will never exist, in which calls are tried out. Nothing is written.
pub struct Sandbox<'a, S> {
    execution: Execution<'a, S>,
    environment: Environment,
    rules: &'a Rules,
    changes: Changes,
    /// Accounts without the slots that they really have.
    emptied: BTreeSet<Address>,
}

impl<'a, S: StateStore> Sandbox<'a, S> {
    /// In a block after `parent` in `slot`.
    pub fn new(
        spec: &'a ChainSpec,
        parent: &'a Header,
        store: &'a S,
        slot: u64,
    ) -> Result<Self, CallError> {
        let validators = validators_after(spec, parent, store).map_err(CallError::Storage)?;
        let execution = Execution::new(spec, parent, store, slot, validators, Reveal::Unknown)
            .map_err(|error| CallError::Storage(error.into()))?;
        let environment = execution.environment();
        Ok(Self {
            execution,
            environment,
            rules: spec.rules_at(slot),
            changes: Changes::default(),
            emptied: BTreeSet::new(),
        })
    }

    pub fn change(&mut self, address: Address, change: &Override) -> anyhow::Result<()> {
        let mut account = self.world().account(address)?;
        account.balance = change.balance.unwrap_or(account.balance);
        account.nonce = change.nonce.unwrap_or(account.nonce);
        self.changes.accounts.insert(address, account);
        if let Some(bytes) = &change.code {
            let hash = evm::keccak(bytes);
            let bytes = bytes.clone();
            self.changes
                .codes
                .insert(address, Arc::new(Code { hash, bytes }));
        }
        if change.is_empty {
            self.emptied.insert(address);
            self.changes
                .storage
                .retain(|(owner, _), _| *owner != address);
        }
        let slots = change.storage.iter();
        let slots = slots.map(|(slot, value)| ((address, *slot), *value));
        self.changes.storage.extend(slots);
        Ok(())
    }

    pub fn change_block(&mut self, change: &BlockOverride) {
        let block = &mut self.environment;
        block.height = change.height.unwrap_or(block.height);
        block.time = change.time.unwrap_or(block.time);
        block.proposer = change.proposer.unwrap_or(block.proposer);
        block.gas_limit = change.gas_limit.unwrap_or(block.gas_limit);
        block.base_fee = change.base_fee.unwrap_or(block.base_fee);
        if block.random.is_some() {
            block.random = change.random.or(block.random);
        }
    }

    /// Height and Unix time of the block.
    pub fn block(&self) -> (u64, u64) {
        (self.environment.height, self.environment.time)
    }

    /// What contracts see as the base fee. The calls themselves cost nothing.
    pub fn base_fee(&self) -> Amount {
        self.environment.base_fee
    }

    /// Runs a call. The next one sees what it has done.
    pub fn run(
        &mut self,
        call: &Simulation,
        tracer: Option<&mut Tracer>,
    ) -> Result<Outcome, CallError> {
        let (outcome, changes) = self.try_call(call, tracer)?;
        self.changes.accounts.extend(changes.accounts);
        self.changes.codes.extend(changes.codes);
        self.changes.storage.extend(changes.storage);
        Ok(outcome)
    }

    fn world(&self) -> Overlay<'_, Execution<'a, S>> {
        Overlay {
            world: &self.execution,
            changes: self.changes.clone(),
            emptied: self.emptied.clone(),
        }
    }

    fn try_call(
        &self,
        call: &Simulation,
        tracer: Option<&mut Tracer>,
    ) -> Result<(Outcome, Changes), CallError> {
        let init_code_len = call.to.is_none().then_some(call.input.len());
        let intrinsic_gas = required_gas_for(self.rules, init_code_len, call.encoded_len);
        if intrinsic_gas > call.gas_limit {
            return Err(CallError::Rejected("the gas limit is too low".into()));
        }
        if init_code_len.is_some_and(|len| len > MAX_INIT_CODE_LEN) {
            return Err(CallError::Rejected("the code is too long".into()));
        }
        let world = self.world();
        if !call.steps.is_empty() {
            let batch = Steps {
                sender: call.sender,
                steps: &call.steps,
                limit: call.gas_limit,
                base: intrinsic_gas + STEP_GAS * call.steps.len() as u64,
                price: Amount::ZERO,
                unpaid: true,
            };
            return run_steps(&world, &self.environment, &batch, tracer);
        }
        let new_account = match self.environment.random {
            Some(_) => new_account_gas_of(&world, call.sender, call.to, call.value),
            None => Ok(0),
        };
        let account = world.account(call.sender).map_err(CallError::Storage)?;
        let call = Call {
            sender: call.sender,
            nonce: account.nonce,
            to: call.to,
            value: call.value,
            input: &call.input,
            gas_limit: call.gas_limit,
            gas_price: Amount::ZERO,
            intrinsic_gas,
            intrinsic_state_gas: new_account.map_err(CallError::Storage)?,
            work_limit: MAX_CALL_GAS,
            unpaid: true,
        };
        let ran = evm::run(&world, &self.environment, &call, tracer)?;
        Ok((ran.outcome, ran.changes))
    }

    /// A gas limit with which the call works, at most 1% above the lowest one. Or what
    /// happens if it always fails. `most` is the highest one to try.
    pub fn estimate_gas(
        &self,
        call: &Simulation,
        most: u64,
    ) -> Result<Result<u64, Outcome>, CallError> {
        let try_with = |gas_limit| {
            let attempt = Simulation {
                gas_limit,
                ..call.clone()
            };
            self.try_call(&attempt, None).map(|(outcome, _)| outcome)
        };
        let outcome = try_with(most)?;
        if !outcome.receipt.success {
            return Ok(Err(outcome));
        }
        // A call within the contract gets at most 63/64 of the gas, and unused gas
        // is refunded at the end. So the limit is often higher than what is used
        let (mut low, mut high) = (outcome.receipt.gas_used.saturating_sub(1), most);
        while high - low > low / 100 + 1 {
            // Usually it is close to the lower end
            let middle = (low + (high - low) / 2).min(low + low / 8 + 1);
            let works = match try_with(middle) {
                Ok(outcome) => outcome.receipt.success,
                Err(CallError::Rejected(_)) => false,
                Err(error) => return Err(error),
            };
            if works {
                high = middle;
            } else {
                low = middle;
            }
        }
        Ok(Ok(high))
    }
}

impl Simulation {
    /// Runs in a block after `parent` in `slot`. Nothing is written.
    pub fn run<S: StateStore>(
        &self,
        spec: &ChainSpec,
        parent: &Header,
        store: &S,
        slot: u64,
    ) -> Result<Outcome, CallError> {
        Sandbox::new(spec, parent, store, slot)?.run(self, None)
    }

    /// See [`Sandbox::estimate_gas`]. Ignores the own gas limit.
    pub fn estimate_gas<S: StateStore>(
        &self,
        spec: &ChainSpec,
        parent: &Header,
        store: &S,
        slot: u64,
    ) -> Result<Result<u64, Outcome>, CallError> {
        Sandbox::new(spec, parent, store, slot)?.estimate_gas(self, most_gas(spec, slot))
    }
}

/// Runs a final block again, to see what its contracts have done. Gives the calls of
/// every transaction: one, or the steps of a batch, or none if it was a plain transfer.
/// `None` if there were too many. Leaves out all but the one at `only`, if it is there.
pub fn trace_block<S: StateStore>(
    spec: &ChainSpec,
    parent: &Header,
    store: &S,
    block: &Block,
    only: Option<usize>,
) -> Result<Vec<Option<Vec<Trace>>>, BlockError> {
    let header = &block.header;
    let validators = validators_after(spec, parent, store)?;
    let reveal = Reveal::Link(header.random.reveal);
    let mut execution = Execution::new(spec, parent, store, header.slot, validators, reveal)?;
    let mut traces = Vec::new();
    for (place, tx) in block.transactions.iter().enumerate() {
        let is_wanted = only.is_none_or(|only| only == place);
        execution.tracer = is_wanted.then(Tracer::default);
        execution
            .apply(tx)
            .map_err(|_| BlockError::Storage(anyhow::anyhow!("the block does not fit")))?;
        if let Some(mut tracer) = execution.tracer.take() {
            traces.push(tracer.take());
        }
        if only == Some(place) {
            break;
        }
    }
    Ok(traces)
}
