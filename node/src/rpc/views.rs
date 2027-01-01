//! Blocks, transactions and logs in the format of Ethereum.

use kisi_chain::{
    OwnStakes, Stakes,
    explorer::{BlockSummary, gas_price, kind, paid_fee, receiver},
    hex, revert_reason,
};
use kisi_core::{
    Action, Address, Amount, Genesis, Rules, Transaction, TransactionBody,
    block::{Block, Header, block_overhead},
    crypto::Hash,
    evm::{Log, Outcome, Receipt, keccak},
    ledger::{Automatic, SYSTEM_SENDER, automatic_id, required_gas},
    session::{Session, SessionAction, Target},
    staking::StakeAction,
    state::Account,
};
use serde_json::{Value, json};

use crate::Node;

/// Hash of an empty list of uncles, which some tools insist on.
pub const NO_UNCLES: &str = "0x1dcc4de8dec75d7aab85b567b6ccd41ad312451b948a7413f0a142fd40d49347";

pub fn quantity(number: impl Into<u128>) -> Value {
    format!("{:#x}", number.into()).into()
}

pub fn bytes(bytes: &[u8]) -> Value {
    format!("0x{}", hex(bytes)).into()
}

pub fn address(address: Address) -> Value {
    bytes(address.as_bytes())
}

pub fn units(amount: Amount) -> Value {
    quantity(amount.units())
}

/// The rules of the next block, and when they change.
pub fn rules(node: &Node) -> Value {
    let (spec, slot) = (node.spec(), node.next_slot());
    let view = |rules: &Rules| {
        json!({
            "slotSeconds": quantity(rules.slot_seconds),
            "maxBlockSize": quantity(rules.max_block_len),
            "gasLimit": quantity(rules.gas_limit),
            "gasTarget": quantity(rules.gas_target),
            "gasPerByte": quantity(rules.gas_per_byte),
            "minBaseFee": units(rules.min_base_fee),
            "communityPercent": rules.community_percent,
        })
    };
    let upgrades = spec.upgrades().iter().map(|upgrade| {
        json!({
            "slot": quantity(upgrade.slot),
            "time": quantity(node.genesis().slot_time(upgrade.slot)),
            "active": upgrade.slot <= slot,
            "contracts": upgrade.contracts,
            "staking": upgrade.staking.is_some(),
            "extended": upgrade.extended,
            "services": upgrade.services,
            "revised": upgrade.revised,
            "rules": upgrade.rules.as_ref().map(view),
        })
    });
    json!({
        "slot": quantity(slot),
        "version": quantity(spec.version_at(slot)),
        "rules": view(spec.rules_at(slot)),
        "contracts": spec.contracts_at(slot),
        "staking": spec.staking_at(slot).is_some(),
        "extended": spec.extended_at(slot),
        // The contracts of kips/kip-11.md to kip-14.md, and the automatic calls
        "services": spec.services_at(slot),
        "revised": spec.revised_at(slot),
        "upgrades": upgrades.collect::<Vec<_>>(),
    })
}

/// These have no equivalent on Ethereum. Times are in Unix seconds.
pub fn stakes(stakes: &Stakes, node: &Node) -> Value {
    let time = |slot| quantity(node.genesis().slot_time(slot));
    let validators = stakes.validators.iter().map(|validator| {
        json!({
            "address": address(validator.address),
            "name": validator.address.to_string(),
            "stake": units(validator.stake),
            "commissionPercent": validator.commission,
            "votesPercent": f64::from(validator.votes) / 100.0,
            "isPresent": validator.is_present,
        })
    });
    json!({
        "period": quantity(stakes.period),
        "periodSeconds": quantity(stakes.period_slots * node.genesis().rules.slot_seconds),
        "nextPeriod": time(stakes.next_period),
        "unbondingPeriods": quantity(stakes.unbonding_periods),
        "rewardsFrom": stakes.rewards_from.map(time),
        "emitted": units(stakes.emitted),
        "dailyRewards": units(stakes.daily_rewards),
        "minStake": units(stakes.min_stake),
        "minTotalStake": units(stakes.min_total_stake),
        "validators": validators.collect::<Vec<_>>(),
    })
}

pub fn own_stakes(own: &OwnStakes, genesis: &Genesis) -> Value {
    let delegations = own.delegations.iter().map(|(validator, amount)| {
        let waiting = own.waiting.iter().find(|(other, _)| other == validator);
        json!({
            "validator": address(*validator),
            "amount": units(*amount),
            // Earns nothing before the next election
            "waiting": units(waiting.map_or(Amount::ZERO, |(_, amount)| *amount)),
        })
    });
    let unbonding = own.unbonding.iter().map(|entry| {
        json!({
            "validator": address(entry.validator),
            "amount": units(entry.amount),
            "readyAt": entry.ready.map(|slot| quantity(genesis.slot_time(slot))),
        })
    });
    json!({
        "delegated": units(own.delegated()),
        "delegations": delegations.collect::<Vec<_>>(),
        "unbonding": unbonding.collect::<Vec<_>>(),
    })
}

/// What Ethereum has no words for: kinds of transactions, stakes, signers, and who paid
/// for what.
pub struct BlockDetails {
    pub block: Block,
    pub outcomes: Vec<Outcome>,
    pub automatic: Option<Automatic>,
    /// Empty if the block came without signatures.
    pub signers: Vec<Address>,
    /// Everybody who could sign, with their weights.
    pub electorate: Vec<(Address, u64)>,
    pub accounts: Vec<(Address, Account)>,
}

impl BlockDetails {
    pub fn view(&self, node: &Node) -> Value {
        let header = &self.block.header;
        let rules = node.spec().rules_at(header.slot);
        let automatic = self.automatic.as_ref();
        let summary = BlockSummary::of(&self.block, &self.outcomes, automatic, rules);
        let electorate = self.electorate.iter().map(|(validator, weight)| {
            json!({
                "address": address(*validator),
                "weight": quantity(*weight),
                "signed": self.signers.contains(validator),
            })
        });
        let accounts = self.accounts.iter().map(|(owner, account)| {
            json!({
                "address": address(*owner),
                "balance": units(account.balance),
                "nonce": quantity(account.nonce),
            })
        });
        let transactions = self.block.transactions.iter().zip(&self.outcomes);
        let transactions = transactions.map(|(tx, outcome)| native(tx, outcome, header, rules));
        json!({
            "height": quantity(header.height),
            "hash": bytes(&header.id()),
            "parent": bytes(&header.parent),
            "slot": quantity(header.slot),
            "time": quantity(node.genesis().slot_time(header.slot)),
            "version": quantity(header.version),
            "proposer": address(header.proposer),
            "stateRoot": bytes(&header.state_root),
            "transactionsRoot": bytes(&header.transactions_root),
            "witnessRoot": bytes(&header.witness_root),
            "resultsRoot": bytes(&header.results_root),
            "validatorsRoot": bytes(&header.validators_root),
            "random": header.has_random().then(|| bytes(&header.random.mix)),
            "reveal": header.has_random().then(|| bytes(&header.random.reveal)),
            "gasUsed": quantity(header.gas_used),
            "gasLimit": quantity(rules.gas_limit),
            "baseFee": units(header.base_fee),
            "size": quantity(summary.bytes as u64),
            "fees": units(summary.fees),
            "proposerFees": units(summary.earned),
            // Whether the signatures arrived with the block. If not, `signed` tells
            // nothing, and a later block proves this one
            "hasSigners": !self.signers.is_empty(),
            "electorate": electorate.collect::<Vec<_>>(),
            "transactions": transactions.collect::<Vec<_>>(),
            "automatic": automatic.map(|automatic| automatic_calls(header, automatic)),
            "accounts": accounts.collect::<Vec<_>>(),
        })
    }
}

/// The calls that a block has made by itself, with their receipt.
pub fn automatic_calls(header: &Header, automatic: &Automatic) -> Value {
    let calls = automatic.calls.iter().map(|call| {
        let received = call.received.iter();
        let received = received
            .map(|(to, amount)| json!({ "address": address(*to), "amount": units(*amount) }));
        json!({
            "to": address(call.to),
            "success": call.success,
            "gasUsed": quantity(call.gas_used),
            "paid": units(call.paid),
            "received": received.collect::<Vec<_>>(),
        })
    });
    let logs = automatic.receipt.logs.iter().map(|log| {
        json!({
            "address": address(log.address),
            "topics": log.topics.iter().map(|topic| bytes(topic)).collect::<Vec<_>>(),
            "data": bytes(&log.data),
        })
    });
    json!({
        "transactionHash": bytes(&automatic_id(header)),
        "blockHash": bytes(&header.id()),
        "blockNumber": quantity(header.height),
        "from": address(SYSTEM_SENDER),
        "success": automatic.receipt.success,
        "gasUsed": quantity(automatic.receipt.gas_used),
        "calls": calls.collect::<Vec<_>>(),
        "logs": logs.collect::<Vec<_>>(),
    })
}

fn native(tx: &Transaction, outcome: &Outcome, header: &Header, rules: &Rules) -> Value {
    let body = &tx.body;
    let len = tx.encode().len();
    let gas_size = rules.gas_per_byte * len as u64;
    let receipt = &outcome.receipt;
    let input = input_of(body);
    let mut targets: Vec<(Address, Option<Amount>)> = Vec::new();
    let mut commission = None;
    if let Action::Stake(action) = &body.action {
        match action {
            StakeAction::Register {
                commission: share,
                amount,
            } => {
                commission = Some(*share);
                targets.push((body.sender, Some(*amount)));
            }
            StakeAction::Delegate { targets: all } => {
                targets.extend(all.iter().map(|(to, amount)| (*to, Some(*amount))));
            }
            StakeAction::Undelegate { validator, amount } => targets.push((*validator, *amount)),
            StakeAction::Report(proof) => targets.push((proof.validator, None)),
            StakeAction::Withdraw | StakeAction::CheckIn | StakeAction::CheckInWithLink { .. } => {}
        }
    }
    // Stakes answer with an amount: what came back, or what the reporter got
    let returned = matches!(body.action, Action::Stake(_))
        .then(|| outcome.output.as_slice().try_into().ok())
        .flatten()
        .map(|amount| quantity(u128::from_be_bytes(amount)));
    let targets = targets.iter().map(|(validator, amount)| {
        json!({ "validator": address(*validator), "amount": amount.map(units) })
    });
    let logs = receipt.logs.iter().map(|log| {
        json!({
            "address": address(log.address),
            "topics": log.topics.iter().map(|topic| bytes(topic)).collect::<Vec<_>>(),
            "data": bytes(&log.data),
        })
    });
    json!({
        "hash": bytes(&body.id()),
        "kind": kind(body),
        "from": address(body.sender),
        "to": receiver(body).map(address),
        "created": outcome.created.map(address),
        "value": units(body.action.value()),
        "input": bytes(input),
        "steps": body.action.steps().map(|steps| {
            let steps = steps.iter().map(|step| {
                json!({
                    "to": address(step.to),
                    "value": units(step.value),
                    "input": bytes(&step.input),
                })
            });
            steps.collect::<Vec<_>>()
        }),
        // Who paid the fee, if it was not the sender
        "sponsor": body.action.sponsor().map(address),
        "session": session_of(tx),
        "targets": targets.collect::<Vec<_>>(),
        "commissionPercent": commission,
        "returned": returned,
        "nonce": quantity(body.nonce),
        "size": quantity(len as u64),
        // The first transaction of an account brings its key
        "hasPublicKey": tx.public_key.is_some(),
        "gasLimit": quantity(body.gas_limit),
        "gasUsed": quantity(receipt.gas_used),
        "gasStart": quantity(required_gas(rules, &body.action, len).saturating_sub(gas_size)),
        "gasSize": quantity(gas_size),
        "gasPrice": gas_price(body, header.base_fee).map(units),
        "maxFeePerGas": units(body.max_fee_per_gas),
        "maxPriorityFeePerGas": units(body.max_tip_per_gas),
        "fee": paid_fee(body, header.base_fee, receipt.gas_used).map(units),
        "success": receipt.success,
        "output": bytes(&outcome.output),
        "reason": (!receipt.success).then(|| revert_reason(&outcome.output)).flatten(),
        "logs": logs.collect::<Vec<_>>(),
    })
}

/// What a contract gets. The steps of a batch have their own.
fn input_of(body: &TransactionBody) -> &[u8] {
    match &body.action {
        Action::Call { input, .. } => input,
        Action::Create { init_code, .. } => init_code,
        _ => &[],
    }
}

/// What is special about a transaction that belongs to a session, or starts one.
fn session_of(tx: &Transaction) -> Value {
    if let Some(signature) = tx.signature.in_session() {
        let number = tx.body.nonce.saturating_sub(1 + u64::from(signature.index));
        return json!({ "number": quantity(number), "key": signature.index });
    }
    match &tx.body.action {
        Action::Session(SessionAction::Open {
            expires,
            limit,
            payments,
            targets,
            ..
        }) => json!({
            "number": quantity(tx.body.nonce),
            "opens": {
                "expires": quantity(*expires),
                "limit": units(*limit),
                "payments": payments,
                "targets": targets.iter().map(target).collect::<Vec<_>>(),
            },
        }),
        Action::Session(SessionAction::Close { number }) => {
            json!({ "number": quantity(*number), "closes": true })
        }
        _ => Value::Null,
    }
}

fn target(target: &Target) -> Value {
    json!({
        "contract": address(target.contract),
        "functions": target.functions.iter().map(|f| bytes(f)).collect::<Vec<_>>(),
        "tokens": target.tokens.map(|tokens| bytes(&tokens)),
    })
}

/// A session that is open.
pub fn session(session: &Session) -> Value {
    json!({
        "number": quantity(session.number),
        "root": bytes(session.root()),
        "expires": quantity(session.expires),
        "left": units(session.left),
        "payments": session.payments,
        "targets": session.targets.iter().map(target).collect::<Vec<_>>(),
    })
}

/// `block` is missing for block 0. With `full`, transactions are more than their
/// ids.
pub fn block(
    header: &Header,
    block: Option<&Block>,
    outcomes: &[Outcome],
    automatic: Option<&Automatic>,
    times: impl Fn(u64) -> u64,
    gas_limit: u64,
    full: bool,
) -> Value {
    let transactions = block.map_or(&[][..], |block| &block.transactions);
    let sizes = transactions.iter().map(|tx| tx.encode().len());
    let size = block_overhead(header.version) + sizes.sum::<usize>();
    let list = transactions.iter().enumerate().map(|(position, tx)| {
        if full {
            transaction(&tx.body, Some((header, position)))
        } else {
            bytes(&tx.body.id())
        }
    });
    let list: Vec<Value> = list.collect();
    json!({
        "number": quantity(header.height),
        "hash": bytes(&header.id()),
        "parentHash": bytes(&header.parent),
        "timestamp": quantity(times(header.slot)),
        "miner": address(header.proposer),
        "stateRoot": bytes(&header.state_root),
        "transactionsRoot": bytes(&header.transactions_root),
        "receiptsRoot": bytes(&header.results_root),
        "gasLimit": quantity(gas_limit),
        "gasUsed": quantity(header.gas_used),
        "baseFeePerGas": units(header.base_fee),
        "size": quantity(size as u64),
        "logsBloom": bloom(
            outcomes
                .iter()
                .map(|outcome| &outcome.receipt)
                .chain(automatic.map(|automatic| &automatic.receipt))
                .flat_map(|receipt| &receipt.logs),
        ),
        "transactions": list,
        // What contracts got as `block.prevrandao`
        "mixHash": bytes(&random_of(header)),
        // These mean nothing here, but tools expect them
        "difficulty": "0x0",
        "totalDifficulty": "0x0",
        "extraData": "0x",
        "nonce": "0x0000000000000000",
        "sha3Uncles": NO_UNCLES,
        "uncles": [],
    })
}

/// Without real random numbers, contracts got the id of the block before.
pub fn random_of(header: &Header) -> Hash {
    if header.has_random() {
        header.random.mix
    } else {
        header.parent
    }
}

/// `place` is missing while the transaction waits.
pub fn transaction(body: &TransactionBody, place: Option<(&Header, usize)>) -> Value {
    let input = input_of(body);
    let price = place.and_then(|(header, _)| gas_price(body, header.base_fee));
    json!({
        "hash": bytes(&body.id()),
        "blockHash": place.map(|(header, _)| bytes(&header.id())),
        "blockNumber": place.map(|(header, _)| quantity(header.height)),
        "transactionIndex": place.map(|(_, position)| quantity(position as u64)),
        "from": address(body.sender),
        "to": recipient(body),
        "value": units(paid(&body.action)),
        "input": bytes(input),
        "nonce": quantity(body.nonce),
        "chainId": quantity(body.chain_id),
        "gas": quantity(body.gas_limit),
        "gasPrice": units(price.unwrap_or(body.max_fee_per_gas)),
        "maxFeePerGas": units(body.max_fee_per_gas),
        "maxPriorityFeePerGas": units(body.max_tip_per_gas),
        // The closest kind of Ethereum. The real signature does not fit in here
        "type": "0x2",
        "accessList": [],
        "v": "0x0",
        "yParity": "0x0",
        "r": "0x0",
        "s": "0x0",
    })
}

/// What the recipient gets. Stake is locked and still belongs to the sender. Tools would
/// take it for a payment to the validator, since they know nothing about stake.
pub fn paid(action: &Action) -> Amount {
    match action {
        Action::Stake(_) => Amount::ZERO,
        _ => action.value(),
    }
}

/// Tools take a transaction without one for a new contract.
fn recipient(body: &TransactionBody) -> Option<Value> {
    match &body.action {
        Action::Call { to, .. } => Some(address(*to)),
        Action::Create { .. } => None,
        // See `paid`
        Action::Stake(_) => Some(address(body.sender)),
        // Concern the sender, or somebody Ethereum has no word for
        _ => Some(address(receiver(body).unwrap_or(body.sender))),
    }
}

/// Receipts of all transactions in a block, and then the one of its automatic calls, if
/// there is one. Some of their numbers depend on the ones before.
pub fn receipts(block: &Block, outcomes: &[Outcome], automatic: Option<&Automatic>) -> Vec<Value> {
    let header = &block.header;
    let (mut gas, mut logs_before) = (0, 0);
    let mut view = |receipt: &Receipt, id: Hash, position: usize| {
        let logs = receipt.logs.iter().zip(logs_before..);
        let logs = logs.map(|(entry, index)| log(entry, header, &id, position, index));
        let logs: Vec<Value> = logs.collect();
        logs_before += receipt.logs.len();
        gas += receipt.gas_used;
        json!({
            "transactionHash": bytes(&id),
            "transactionIndex": quantity(position as u64),
            "blockHash": bytes(&header.id()),
            "blockNumber": quantity(header.height),
            "status": quantity(u8::from(receipt.success)),
            "gasUsed": quantity(receipt.gas_used),
            "cumulativeGasUsed": quantity(gas),
            "logs": logs,
            "logsBloom": bloom(&receipt.logs),
            "type": "0x2",
        })
    };
    let all = block.transactions.iter().zip(outcomes).enumerate();
    let mut receipts: Vec<Value> = all
        .map(|(position, (tx, outcome))| {
            let mut receipt = view(&outcome.receipt, tx.body.id(), position);
            receipt["from"] = address(tx.body.sender);
            receipt["to"] = recipient(&tx.body).into();
            receipt["contractAddress"] = outcome.created.map(address).into();
            receipt["effectiveGasPrice"] = gas_price(&tx.body, header.base_fee).map(units).into();
            receipt
        })
        .collect();
    if let Some(automatic) = automatic {
        let id = automatic_id(header);
        let mut receipt = view(&automatic.receipt, id, block.transactions.len());
        receipt["from"] = address(SYSTEM_SENDER);
        receipt["to"] = Value::Null;
        receipt["contractAddress"] = Value::Null;
        receipt["effectiveGasPrice"] = "0x0".into();
        receipts.push(receipt);
    }
    receipts
}

/// `index` counts the logs of the whole block.
pub fn log(log: &Log, header: &Header, id: &Hash, position: usize, index: usize) -> Value {
    let topics: Vec<Value> = log.topics.iter().map(|topic| bytes(topic)).collect();
    json!({
        "address": address(log.address),
        "topics": topics,
        "data": bytes(&log.data),
        "blockNumber": quantity(header.height),
        "blockHash": bytes(&header.id()),
        "transactionHash": bytes(id),
        "transactionIndex": quantity(position as u64),
        "logIndex": quantity(index as u64),
        "removed": false,
    })
}

/// Lets tools skip blocks and receipts that cannot have a certain log. Every value
/// sets three of 2,048 bits.
fn bloom<'a>(logs: impl IntoIterator<Item = &'a Log>) -> Value {
    let mut bits = [0u8; 256];
    let mut add = |value: &[u8]| {
        let hash = keccak(value);
        for pair in hash[..6].chunks(2) {
            let bit = usize::from(u16::from_be_bytes([pair[0], pair[1]]) % 2_048);
            bits[255 - bit / 8] |= 1 << (bit % 8);
        }
    };
    for log in logs {
        add(log.address.as_bytes());
        log.topics.iter().for_each(|topic| add(topic));
    }
    bytes(&bits)
}
