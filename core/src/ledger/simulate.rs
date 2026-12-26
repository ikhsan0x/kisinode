use super::{
    Execution, Reveal,
    execution::{new_account_gas_of, run_steps},
    fees::STEP_GAS,
    required_gas_for, validators_after,
};
use crate::{
    Address, Amount, ChainSpec, Step,
    block::Header,
    evm::{self, Call, CallError, MAX_CALL_GAS, Outcome, World},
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

impl Simulation {
    /// Runs in a block after `parent` in `slot`. Nothing is written.
    pub fn run<S: StateStore>(
        &self,
        spec: &ChainSpec,
        parent: &Header,
        store: &S,
        slot: u64,
    ) -> Result<Outcome, CallError> {
        let validators = validators_after(spec, parent, store).map_err(CallError::Storage)?;
        let execution = Execution::new(spec, parent, store, slot, validators, Reveal::Unknown)
            .map_err(|error| CallError::Storage(error.into()))?;
        let account = World::account(&execution, self.sender).map_err(CallError::Storage)?;
        let init_code_len = self.to.is_none().then_some(self.input.len());
        let intrinsic_gas = required_gas_for(spec.rules_at(slot), init_code_len, self.encoded_len);
        if intrinsic_gas > self.gas_limit {
            return Err(CallError::Rejected("the gas limit is too low".into()));
        }
        let mut environment = execution.environment();
        environment.base_fee = Amount::ZERO;
        if !self.steps.is_empty() {
            let base = intrinsic_gas + STEP_GAS * self.steps.len() as u64;
            let ran = run_steps(
                &execution,
                &environment,
                self.sender,
                &self.steps,
                self.gas_limit,
                base,
                Amount::ZERO,
            );
            return ran.map(|(outcome, _)| outcome);
        }
        let new_account = match environment.random {
            Some(_) => new_account_gas_of(&execution, self.sender, self.to, self.value),
            None => Ok(0),
        };
        let call = Call {
            sender: self.sender,
            nonce: account.nonce,
            to: self.to,
            value: self.value,
            input: &self.input,
            gas_limit: self.gas_limit,
            gas_price: Amount::ZERO,
            intrinsic_gas,
            intrinsic_state_gas: new_account.map_err(CallError::Storage)?,
            work_limit: MAX_CALL_GAS,
        };
        evm::run(&execution, &environment, &call).map(|ran| ran.outcome)
    }

    /// A gas limit with which the call works, at most 1% above the lowest one. Or
    /// what happens if it always fails. Ignores the own gas limit.
    pub fn estimate_gas<S: StateStore>(
        &self,
        spec: &ChainSpec,
        parent: &Header,
        store: &S,
        slot: u64,
    ) -> Result<Result<u64, Outcome>, CallError> {
        let try_with = |gas_limit| {
            let attempt = Self {
                gas_limit,
                ..self.clone()
            };
            attempt.run(spec, parent, store, slot)
        };
        let most = most_gas(spec, slot);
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
