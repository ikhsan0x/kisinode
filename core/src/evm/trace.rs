//! Watches what contracts do, for people who look for mistakes. Has no influence on
//! what happens, and blocks are never checked with it.

use revm::{
    context_interface::ContextTr,
    inspector::Inspector,
    interpreter::{
        CallInputs, CallOutcome, CallScheme, CreateInputs, CreateOutcome, CreateScheme, Gas,
        InstructionResult,
    },
    primitives::{Address as EvmAddress, Log as EvmLog, U256},
};

use super::{Log, convert_log, from_evm};
use crate::{Address, Amount};

/// Calls that one trace can have. A contract can make many more within its gas.
const MAX_CALLS: usize = 20_000;
/// Bytes of all inputs, outputs and logs together.
const MAX_BYTES: usize = 8_000_000;
/// Memory that a log without any data takes.
const LOG_BYTES: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallKind {
    Call,
    CallCode,
    DelegateCall,
    StaticCall,
    Create,
    Create2,
    SelfDestruct,
}

/// One call, with everything that it has called in turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trace {
    pub kind: CallKind,
    pub from: Address,
    /// The new contract, if this created one. Missing if that failed.
    pub to: Option<Address>,
    pub value: Amount,
    pub gas: u64,
    pub gas_used: u64,
    pub input: Vec<u8>,
    pub output: Vec<u8>,
    /// In the words of geth.
    pub error: Option<&'static str>,
    /// With the number of calls that were made before each.
    pub logs: Vec<(usize, Log)>,
    pub calls: Vec<Trace>,
}

/// Collects the calls of one transaction after the other.
#[derive(Default)]
pub struct Tracer {
    /// Finished calls that no other one has made.
    done: Vec<Trace>,
    open: Vec<Trace>,
    calls: usize,
    bytes: usize,
    /// There was too much to write down.
    pub(super) is_full: bool,
}

impl Tracer {
    /// The calls of a transaction: one, or the steps of a batch. `None` if there were too
    /// many.
    pub fn take(&mut self) -> Option<Vec<Trace>> {
        let done = std::mem::take(self);
        (!done.is_full).then_some(done.done)
    }

    /// Counts a new call, and copies its input if there is room. A contract hardly pays for
    /// the length of an input, so a copy that nobody will see could take very long.
    fn copy(&mut self, input: &[u8]) -> Vec<u8> {
        self.calls += 1;
        self.bytes = self.bytes.saturating_add(input.len());
        self.is_full |= self.calls > MAX_CALLS || self.bytes > MAX_BYTES;
        if self.is_full {
            Vec::new()
        } else {
            input.to_vec()
        }
    }

    fn end(&mut self, result: InstructionResult, gas: &Gas, output: &[u8], to: Option<Address>) {
        let Some(mut trace) = self.open.pop() else {
            return;
        };
        self.bytes += output.len();
        self.is_full |= self.bytes > MAX_BYTES;
        trace.gas_used = trace.gas.saturating_sub(gas.remaining());
        trace.error = error_of(result);
        if !self.is_full {
            trace.output = output.to_vec();
        }
        if trace.to.is_none() && trace.error.is_none() {
            trace.to = to;
        }
        if trace.error.is_some() {
            // Whatever it has announced did not happen
            trace.forget_logs();
        }
        let list = match self.open.last_mut() {
            Some(caller) => &mut caller.calls,
            None => &mut self.done,
        };
        if !self.is_full {
            list.push(trace);
        }
    }
}

impl Trace {
    fn forget_logs(&mut self) {
        self.logs.clear();
        self.calls.iter_mut().for_each(Self::forget_logs);
    }
}

impl<CTX: ContextTr> Inspector<CTX> for Tracer {
    fn call(&mut self, context: &mut CTX, inputs: &mut CallInputs) -> Option<CallOutcome> {
        let kind = match inputs.scheme {
            CallScheme::Call => CallKind::Call,
            CallScheme::CallCode => CallKind::CallCode,
            CallScheme::DelegateCall => CallKind::DelegateCall,
            CallScheme::StaticCall => CallKind::StaticCall,
        };
        // A delegated call runs the code of another contract in the name of this one
        let (from, to) = match kind {
            CallKind::DelegateCall | CallKind::CallCode => {
                (inputs.target_address, inputs.bytecode_address)
            }
            _ => (inputs.caller, inputs.target_address),
        };
        let input = self.copy(&inputs.input.as_bytes(context));
        self.open.push(Trace {
            kind,
            from: from_evm(from),
            to: Some(from_evm(to)),
            value: amount(inputs.value.get()),
            gas: inputs.gas_limit,
            gas_used: 0,
            input,
            output: Vec::new(),
            error: None,
            logs: Vec::new(),
            calls: Vec::new(),
        });
        None
    }

    fn call_end(&mut self, _: &mut CTX, _: &CallInputs, outcome: &mut CallOutcome) {
        let result = &outcome.result;
        self.end(result.result, &result.gas, &result.output, None);
    }

    fn create(&mut self, _: &mut CTX, inputs: &mut CreateInputs) -> Option<CreateOutcome> {
        let input = self.copy(inputs.init_code());
        self.open.push(Trace {
            kind: match inputs.scheme() {
                CreateScheme::Create2 { .. } => CallKind::Create2,
                _ => CallKind::Create,
            },
            from: from_evm(inputs.caller()),
            to: None,
            value: amount(inputs.value()),
            gas: inputs.gas_limit(),
            gas_used: 0,
            input,
            output: Vec::new(),
            error: None,
            logs: Vec::new(),
            calls: Vec::new(),
        });
        None
    }

    fn create_end(&mut self, _: &mut CTX, _: &CreateInputs, outcome: &mut CreateOutcome) {
        let result = &outcome.result;
        let created = outcome.address.map(from_evm);
        self.end(result.result, &result.gas, &result.output, created);
    }

    fn log(&mut self, _: &mut CTX, log: EvmLog) {
        self.bytes += log.data.data.len() + LOG_BYTES;
        self.is_full |= self.bytes > MAX_BYTES;
        if !self.is_full
            && let Some(trace) = self.open.last_mut()
        {
            let place = trace.calls.len();
            trace.logs.push((place, convert_log(log)));
        }
    }

    fn selfdestruct(&mut self, contract: EvmAddress, target: EvmAddress, value: U256) {
        if let Some(caller) = self.open.last_mut() {
            caller.calls.push(Trace {
                kind: CallKind::SelfDestruct,
                from: from_evm(contract),
                to: Some(from_evm(target)),
                value: amount(value),
                gas: 0,
                gas_used: 0,
                input: Vec::new(),
                output: Vec::new(),
                error: None,
                logs: Vec::new(),
                calls: Vec::new(),
            });
        }
    }
}

/// Nobody can send more than there is. Contracts can still try to.
fn amount(value: U256) -> Amount {
    Amount::from_units(u128::try_from(value).unwrap_or(u128::MAX))
}

fn error_of(result: InstructionResult) -> Option<&'static str> {
    if result.is_ok() {
        return None;
    }
    use InstructionResult as Result;
    Some(match result {
        Result::Revert => "execution reverted",
        Result::OutOfGas
        | Result::MemoryOOG
        | Result::MemoryLimitOOG
        | Result::PrecompileOOG
        | Result::InvalidOperandOOG
        | Result::ReentrancySentryOOG => "out of gas",
        Result::OutOfFunds => "insufficient balance for transfer",
        Result::CallTooDeep => "max call depth exceeded",
        Result::OpcodeNotFound | Result::InvalidFEOpcode => "invalid opcode",
        Result::InvalidJump => "invalid jump destination",
        Result::StackUnderflow => "stack underflow",
        Result::StackOverflow => "stack limit reached 1024",
        Result::CallNotAllowedInsideStatic | Result::StateChangeDuringStaticCall => {
            "write protection"
        }
        Result::OutOfOffset => "return data out of bounds",
        Result::CreateCollision => "contract address collision",
        Result::CreateContractSizeLimit => "max code size exceeded",
        Result::CreateInitCodeSizeLimit => "max initcode size exceeded",
        _ => "execution failed",
    })
}
