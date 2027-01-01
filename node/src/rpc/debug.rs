//! What contracts did inside of a transaction, in the format of `callTracer` of geth.
//! Explorers and Foundry read it.

use anyhow::Context;
use kisi_chain::{Storage, revert_reason};
use kisi_core::{
    Action, Address, Transaction,
    block::Block,
    evm::{CallKind, Outcome, Trace, Tracer},
    ledger::trace_block,
};
use serde_json::{Value, json};

use super::{
    INVALID_PARAMS, LIMIT_EXCEEDED, RpcError, SERVER_ERROR,
    methods::{Reply, call_error, sandbox},
    params::Params,
    views::{address, bytes, paid, quantity},
};
use crate::{Node, Store};

/// What the client wants to see.
#[derive(Clone, Copy)]
struct Options {
    only_top: bool,
    with_logs: bool,
}

impl Options {
    fn read(value: &Value) -> Result<Self, RpcError> {
        // Without a name, geth lists every single instruction, which would be megabytes
        if value["tracer"] != "callTracer" {
            let message = "only the tracer callTracer is supported";
            return Err(RpcError::new(INVALID_PARAMS, message));
        }
        let config = &value["tracerConfig"];
        Ok(Self {
            only_top: config["onlyTopCall"].as_bool().unwrap_or(false),
            with_logs: config["withLog"].as_bool().unwrap_or(false),
        })
    }
}

pub fn trace_transaction(node: &Node, params: &Params<'_>) -> Reply {
    let id = params.hash(0)?;
    let options = Options::read(&params.0[1])?;
    let Some(found) = node.store().transaction(&id)? else {
        return Err(RpcError::new(SERVER_ERROR, "transaction not found"));
    };
    let place = found.position as usize;
    let mut frames = trace(node, found.height, Some(place), options)?;
    Ok(frames.pop().unwrap_or(Value::Null))
}

pub fn trace_whole_block(node: &Node, params: &Params<'_>) -> Reply {
    let header = params.known_block(node, 0)?;
    let options = Options::read(&params.0[1])?;
    let ids = node.store().transaction_ids(header.height)?;
    let frames = trace(node, header.height, None, options)?;
    let frames = ids.iter().zip(frames);
    let frames = frames.map(|(id, frame)| json!({ "txHash": bytes(id), "result": frame }));
    Ok(frames.collect::<Vec<_>>().into())
}

pub fn trace_call(node: &Node, params: &Params<'_>) -> Reply {
    let header = params.state(node, 1)?;
    let config = &params.0[2];
    let options = Options::read(config)?;
    let call = params.simulation(node, 0)?;
    let changes = Params(config);
    let mut sandbox = sandbox(node, &header, &changes.overrides_in("stateOverrides")?)?;
    sandbox.change_block(&changes.block_override_in("blockOverrides")?);
    let mut tracer = Tracer::default();
    let outcome = sandbox.run(&call, Some(&mut tracer)).map_err(call_error)?;
    let calls = tracer.take().ok_or_else(too_many)?;
    let action = match call.to {
        _ if !call.steps.is_empty() => Action::Batch { steps: call.steps },
        Some(to) => Action::Call {
            to,
            value: call.value,
            input: call.input,
        },
        None => Action::Create {
            value: call.value,
            init_code: call.input,
        },
    };
    let root = Root {
        sender: call.sender,
        action: &action,
        gas_limit: call.gas_limit,
        outcome: &outcome,
    };
    Ok(root.view(&calls, options))
}

/// Runs a block again. Gives all of its transactions, or only one of them.
fn trace(
    node: &Node,
    height: u64,
    only: Option<usize>,
    options: Options,
) -> Result<Vec<Value>, RpcError> {
    let store = node.store();
    if height == 0 {
        return Ok(Vec::new());
    }
    // It has to start from the state before
    if node.tip().height - (height - 1) > Store::KEPT_STATES {
        let kept = Store::KEPT_STATES - 1;
        let message = format!("traces are only available for the newest {kept} blocks");
        return Err(RpcError::new(SERVER_ERROR, message));
    }
    let block = store.block(height)?;
    let block = block.ok_or_else(|| RpcError::new(SERVER_ERROR, "unknown block"))?;
    let parent = store.header(height - 1)?;
    let parent = parent.context("the block has no parent")?;
    let traces = trace_block(node.spec(), &parent, store, &block, only);
    let traces = traces.map_err(|error| anyhow::anyhow!("cannot run block {height}: {error}"))?;
    let outcomes = node.outcomes(&block)?;
    let all = transactions(&block, only)
        .zip(traces)
        .map(|((place, tx), calls)| {
            let root = Root {
                sender: tx.body.sender,
                action: &tx.body.action,
                gas_limit: tx.body.gas_limit,
                outcome: &outcomes[place],
            };
            Ok(root.view(&calls.ok_or_else(too_many)?, options))
        });
    all.collect()
}

fn transactions(block: &Block, only: Option<usize>) -> impl Iterator<Item = (usize, &Transaction)> {
    let all = block.transactions.iter().enumerate();
    all.filter(move |(place, _)| only.is_none_or(|only| only == *place))
}

fn too_many() -> RpcError {
    RpcError::new(LIMIT_EXCEEDED, "the transaction has made too many calls")
}

/// The transaction itself, which the others are inside of.
struct Root<'a> {
    sender: Address,
    action: &'a Action,
    gas_limit: u64,
    outcome: &'a Outcome,
}

impl Root<'_> {
    fn view(&self, calls: &[Trace], options: Options) -> Value {
        let Outcome {
            receipt,
            output,
            created,
        } = self.outcome;
        let mut view = match (self.action, calls) {
            (Action::Call { .. } | Action::Create { .. }, [call]) => frame(call, options),
            // Its steps are the calls. No tool knows a word for that
            _ => {
                let to = match self.action {
                    Action::Call { to, .. } => Some(*to),
                    Action::Create { .. } => *created,
                    _ => Some(self.sender),
                };
                let mut view = json!({
                    "type": "CALL",
                    "from": address(self.sender),
                    "to": to.map(address),
                    "value": quantity(paid(self.action).units()),
                    "input": "0x",
                    "output": bytes(output),
                });
                if !options.only_top && !calls.is_empty() {
                    view["calls"] = calls.iter().map(|call| frame(call, options)).collect();
                }
                view
            }
        };
        // What the transaction pays for, with everything around the call
        view["gas"] = quantity(self.gas_limit);
        view["gasUsed"] = quantity(receipt.gas_used);
        if !receipt.success && view["error"].is_null() {
            view["error"] = "execution reverted".into();
        }
        view
    }
}

fn frame(trace: &Trace, options: Options) -> Value {
    let kind = match trace.kind {
        CallKind::Call => "CALL",
        CallKind::CallCode => "CALLCODE",
        CallKind::DelegateCall => "DELEGATECALL",
        CallKind::StaticCall => "STATICCALL",
        CallKind::Create => "CREATE",
        CallKind::Create2 => "CREATE2",
        CallKind::SelfDestruct => "SELFDESTRUCT",
    };
    let mut view = json!({
        "type": kind,
        "from": address(trace.from),
        "gas": quantity(trace.gas),
        "gasUsed": quantity(trace.gas_used),
        "input": bytes(&trace.input),
    });
    if let Some(to) = trace.to {
        view["to"] = address(to);
    }
    if !matches!(trace.kind, CallKind::StaticCall | CallKind::DelegateCall) {
        view["value"] = quantity(trace.value.units());
    }
    if !trace.output.is_empty() {
        view["output"] = bytes(&trace.output);
    }
    if let Some(error) = trace.error {
        view["error"] = error.into();
        if let Some(reason) = revert_reason(&trace.output) {
            view["revertReason"] = reason.into();
        }
    }
    if options.with_logs && !trace.logs.is_empty() {
        let logs = trace.logs.iter().map(|(position, log)| {
            let topics = log.topics.iter().map(|topic| bytes(topic));
            json!({
                "address": address(log.address),
                "topics": topics.collect::<Vec<_>>(),
                "data": bytes(&log.data),
                "position": quantity(*position as u64),
            })
        });
        view["logs"] = logs.collect();
    }
    if !options.only_top && !trace.calls.is_empty() {
        view["calls"] = trace
            .calls
            .iter()
            .map(|call| frame(call, options))
            .collect();
    }
    view
}
