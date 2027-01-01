//! `eth_simulateV1`: several calls in several blocks that will never exist.

use kisi_core::{
    Address, Amount,
    crypto::{Hash, tagged_hash},
    evm::{CallError, CallKind, Log, Outcome, Trace, Tracer},
    ledger::BlockOverride,
};
use serde_json::{Value, json};

use super::{
    INVALID_PARAMS, LIMIT_EXCEEDED, REVERTED, RpcError,
    methods::{Reply, sandbox},
    params::{Params, read_simulation},
    views::{self, address, bytes, quantity, units},
};
use crate::Node;
use kisi_chain::revert_reason;

const MAX_BLOCKS: usize = 16;
const MAX_CALLS: usize = 100;
/// Bytes that all calls together may return and log. The text is at least twice as long.
const MAX_BYTES: usize = 3_000_000;
/// Gas after which no other call starts, all blocks together. About as much as one full
/// block, which takes less than a second. Others wait for their turn meanwhile.
const MAX_GAS: u64 = 50_000_000;
/// The words of the specification for a call that the EVM did not accept or finish.
const VM_ERROR: i64 = -32_015;
/// Stands for the coin itself in the logs of its transfers (ERC-7528).
const COIN: Address = Address::from_bytes([0xee; 20]);

pub fn simulate(node: &Node, params: &Params<'_>) -> Reply {
    let request = &params.0[0];
    let header = params.state(node, 1)?;
    let wrong = |message: &str| RpcError::new(INVALID_PARAMS, message);
    let blocks = request["blockStateCalls"].as_array();
    let blocks = blocks.filter(|blocks| (1..=MAX_BLOCKS).contains(&blocks.len()));
    let blocks = blocks.ok_or_else(|| wrong("blockStateCalls must have 1 to 16 blocks"))?;
    let count = blocks.iter().filter_map(|block| block["calls"].as_array());
    if count.map(Vec::len).sum::<usize>() > MAX_CALLS {
        return Err(wrong("there can be 100 calls at most"));
    }
    let with_transfers = request["traceTransfers"].as_bool().unwrap_or(false);
    let slot_seconds = node.genesis().rules.slot_seconds;

    let mut sandbox = sandbox(node, &header, &[])?;
    let (mut height, mut time) = sandbox.block();
    let mut parent = header.id();
    let (mut answers, mut total, mut all_gas) = (Vec::new(), 0, 0);
    for (index, block) in blocks.iter().enumerate() {
        let changes = Params(block);
        for (account, change) in changes.overrides_in("stateOverrides")? {
            sandbox.change(account, &change)?;
        }
        if index > 0 {
            (height, time) = (height.saturating_add(1), time.saturating_add(slot_seconds));
        }
        let wanted = changes.block_override_in("blockOverrides")?;
        let moved = (wanted.height.unwrap_or(height), wanted.time.unwrap_or(time));
        if moved.0 < height || moved.1 < time {
            return Err(wrong("blocks must be in order"));
        }
        (height, time) = moved;
        sandbox.change_block(&BlockOverride {
            height: Some(height),
            time: Some(time),
            ..wanted
        });
        let id = tagged_hash("simulated-block", &[&parent, &height.to_be_bytes()]);

        let (mut gas_used, mut log_index) = (0, 0);
        let mut calls = Vec::new();
        let all = block["calls"].as_array().map_or(&[][..], Vec::as_slice);
        for (place, call) in all.iter().enumerate() {
            let call = read_simulation(node, call)
                .map_err(|expected| wrong(&format!("invalid call {place}: expected {expected}")))?;
            if all_gas >= MAX_GAS {
                let message = "the calls use too much gas, simulate less at once";
                return Err(RpcError::new(LIMIT_EXCEEDED, message));
            }
            let mut tracer = Tracer::default();
            let ran = sandbox.run(&call, with_transfers.then_some(&mut tracer));
            let outcome = match ran {
                Ok(outcome) => outcome,
                Err(CallError::Storage(error)) => return Err(error.into()),
                Err(CallError::Rejected(reason)) => {
                    calls.push(rejected(&reason));
                    continue;
                }
            };
            gas_used += outcome.receipt.gas_used;
            all_gas += outcome.receipt.gas_used;
            let mut logs = Vec::new();
            if with_transfers && outcome.receipt.success {
                let traces = tracer.take().unwrap_or_default();
                traces.iter().for_each(|trace| with_coins(trace, &mut logs));
            } else {
                logs.clone_from(&outcome.receipt.logs);
            }
            total += outcome.output.len();
            total += logs.iter().map(|log| log.data.len() + 100).sum::<usize>();
            if total > MAX_BYTES {
                let message = "the calls return too much, simulate less at once";
                return Err(RpcError::new(LIMIT_EXCEEDED, message));
            }
            let transaction = tagged_hash("simulated-call", &[&id, &place.to_be_bytes()]);
            let logs: Vec<Value> = (logs.iter().zip(log_index..))
                .map(|(entry, index)| {
                    json!({
                        "address": address(entry.address),
                        "topics": entry.topics.iter().map(|t| bytes(t)).collect::<Vec<_>>(),
                        "data": bytes(&entry.data),
                        "blockNumber": quantity(height),
                        "blockHash": bytes(&id),
                        "blockTimestamp": quantity(time),
                        "transactionHash": bytes(&transaction),
                        "transactionIndex": quantity(place as u64),
                        "logIndex": quantity(index as u64),
                        "removed": false,
                    })
                })
                .collect();
            log_index += logs.len();
            calls.push(view(&outcome, logs));
        }
        answers.push(json!({
            "number": quantity(height),
            "hash": bytes(&id),
            "parentHash": bytes(&parent),
            "timestamp": quantity(time),
            "gasLimit": quantity(node.spec().rules_at(node.next_slot()).gas_limit),
            "gasUsed": quantity(gas_used),
            "baseFeePerGas": units(sandbox.base_fee()),
            "miner": address(header.proposer),
            "stateRoot": bytes(&header.state_root),
            "transactionsRoot": bytes(&Hash::default()),
            "receiptsRoot": bytes(&Hash::default()),
            "mixHash": bytes(&views::random_of(&header)),
            "logsBloom": bytes(&[0; 256]),
            "difficulty": "0x0",
            "extraData": "0x",
            "nonce": "0x0000000000000000",
            "size": "0x0",
            "sha3Uncles": views::NO_UNCLES,
            "uncles": [],
            "transactions": [],
            "calls": calls,
        }));
        parent = id;
    }
    Ok(answers.into())
}

fn view(outcome: &Outcome, logs: Vec<Value>) -> Value {
    let receipt = &outcome.receipt;
    let mut view = json!({
        "status": quantity(u8::from(receipt.success)),
        "returnData": bytes(&outcome.output),
        "gasUsed": quantity(receipt.gas_used),
        "maxUsedGas": quantity(receipt.gas_used),
        "logs": logs,
    });
    if !receipt.success {
        view["error"] = if outcome.output.is_empty() {
            json!({ "code": VM_ERROR, "message": "execution failed" })
        } else {
            let message = match revert_reason(&outcome.output) {
                Some(reason) => format!("execution reverted: {reason}"),
                None => "execution reverted".into(),
            };
            json!({ "code": REVERTED, "message": message, "data": bytes(&outcome.output) })
        };
    }
    view
}

/// The EVM did not even start.
fn rejected(reason: &str) -> Value {
    json!({
        "status": "0x0",
        "returnData": "0x",
        "gasUsed": "0x0",
        "maxUsedGas": "0x0",
        "logs": [],
        "error": { "code": VM_ERROR, "message": reason },
    })
}

/// All logs in their order, and one more for each time that KISI have moved.
fn with_coins(trace: &Trace, logs: &mut Vec<Log>) {
    if trace.error.is_some() {
        return;
    }
    let moves = !matches!(
        trace.kind,
        CallKind::DelegateCall | CallKind::CallCode | CallKind::StaticCall
    );
    if let Some(to) = trace.to.filter(|_| moves && trace.value > Amount::ZERO) {
        let word = |address: Address| {
            let mut word = [0; 32];
            word[12..].copy_from_slice(address.as_bytes());
            word
        };
        let mut units = vec![0; 16];
        units.extend(trace.value.units().to_be_bytes());
        logs.push(Log {
            address: COIN,
            topics: vec![kisi_chain::TRANSFER_TOPIC, word(trace.from), word(to)],
            data: units,
        });
    }
    let mut own = trace.logs.iter().peekable();
    for (place, call) in trace.calls.iter().enumerate() {
        while let Some((_, log)) = own.next_if(|(before, _)| *before <= place) {
            logs.push(log.clone());
        }
        with_coins(call, logs);
    }
    logs.extend(own.map(|(_, log)| log.clone()));
}
