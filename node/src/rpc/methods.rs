use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
};

use anyhow::Context;
use kisi_chain::{
    Checkpoint, Fee, MAX_PRIVATE_SECONDS, Pending, Storage, SubmitError, explorer::signers,
    revert_reason, suggested_fee, transaction_len,
};
use kisi_core::{
    Address, Amount, Genesis, Transaction,
    block::{Block, Header},
    crypto::Hash,
    evm::{CallError, Log, MAX_CALL_GAS, Outcome, keccak},
    ledger::{InvalidTransaction, Ledger, Override, Sandbox, Simulation, automatic_id, most_gas},
    state::Account,
};
use serde_json::{Value, json};

use super::{
    INTERNAL_ERROR, INVALID_PARAMS, LIMIT_EXCEEDED, REVERTED, RpcError, SERVER_ERROR,
    UNKNOWN_METHOD,
    debug::{trace_call, trace_transaction, trace_whole_block},
    filters::OwnFilters,
    params::{
        Params, find_block, parse_address, parse_bytes, parse_hash, parse_quantity, parse_word,
    },
    simulate::simulate,
    views::{self, bytes, quantity},
};
use crate::{Node, SharedNode, Store, unix_time};

/// Blocks that one request for logs can cover.
const MAX_LOG_RANGE: u64 = 10_000;
/// Transactions with logs that match by address and first topic.
const MAX_LOG_TRANSACTIONS: usize = 1_000;
/// About the length of the text of an answer with logs.
const MAX_LOG_BYTES: usize = 10_000_000;
/// The same for a log without topics and data, which has many other fields.
const EMPTY_LOG_LEN: usize = 450;
/// Addresses or alternatives for a topic in one filter.
const MAX_ALTERNATIVES: usize = 100;
const MAX_FEE_HISTORY: u64 = 100;

pub type Reply = Result<Value, RpcError>;

pub fn call(shared: &SharedNode, filters: &OwnFilters<'_>, method: &str, params: &Value) -> Reply {
    let params = Params(params);
    // Those that need no lock come first
    match method {
        "net_listening" => return Ok(true.into()),
        "net_peerCount" => return Ok(quantity(shared.peers() as u64)),
        "web3_clientVersion" => {
            return Ok(concat!("kisinode/", env!("CARGO_PKG_VERSION")).into());
        }
        "web3_sha3" => {
            let text = parse_bytes(&params.0[0]).ok_or_else(|| params.wrong(0, "bytes"))?;
            return Ok(bytes(&keccak(&text)));
        }
        "eth_subscribe" | "eth_unsubscribe" => {
            let message = "subscriptions need a WebSocket. Use eth_newFilter with HTTP";
            return Err(RpcError::new(SERVER_ERROR, message));
        }
        "eth_getProof" => {
            let message = "the state of Kisinode is in another kind of tree than on Ethereum, \
                           so its proofs would not fit";
            return Err(RpcError::new(SERVER_ERROR, message));
        }
        "eth_accounts" => return Ok(json!([])),
        "eth_sendRawTransaction" => return Err(refuse_ethereum()),
        "eth_sendTransaction" | "eth_sign" | "eth_signTransaction" | "personal_sign" => {
            return Err(RpcError::new(
                SERVER_ERROR,
                "this node holds no keys. Sign the transaction yourself, and send it with kisi_sendTransaction",
            ));
        }
        _ => {}
    }
    let syncing = shared.is_syncing();
    if takes_long(method) {
        return apart(shared, method, &params);
    }
    if method == "eth_getFilterLogs" {
        let request = json!([filters.logs(&params)?]);
        return apart(shared, "eth_getLogs", &Params(&request));
    }
    let mut node = shared.lock();
    if method == "kisi_sendTransaction" {
        let sent = send(shared, &mut node, syncing, &params);
        shared.announce(&node);
        return sent;
    }
    guarded(|| {
        let filtered = filters.call(&node, method, &params);
        filtered.unwrap_or_else(|| read(&node, syncing, method, &params))
    })
}

/// Reading cannot leave the chain half updated. So a mistake here must not stop the
/// node, as a panic with the lock would.
fn guarded<T>(read: impl FnOnce() -> Result<T, RpcError>) -> Result<T, RpcError> {
    catch_unwind(AssertUnwindSafe(read))
        .unwrap_or_else(|_| Err(RpcError::new(INTERNAL_ERROR, "internal error")))
}

/// The methods that can take long, and need nothing of the node but its chain.
fn takes_long(method: &str) -> bool {
    matches!(
        method,
        "eth_call"
            | "eth_estimateGas"
            | "eth_createAccessList"
            | "eth_simulateV1"
            | "debug_traceCall"
            | "debug_traceTransaction"
            | "debug_traceBlockByNumber"
            | "debug_traceBlockByHash"
            // These run none, but read many blocks
            | "eth_getLogs"
            | "eth_feeHistory"
            | "kisi_prepareTransaction"
    )
}

/// Answers without keeping the node from storing blocks and voting: the lock is only
/// taken to open a view of the chain.
fn apart(shared: &SharedNode, method: &str, params: &Params<'_>) -> Reply {
    let _turn = shared.one_at_a_time();
    let node = shared.lock();
    // The number of the next transaction and which signature the estimate counts depend on
    // the waiting transactions, which a view does not have
    let pending = match method {
        "eth_estimateGas" | "kisi_prepareTransaction" => {
            guarded(|| Ok(Some(node.public_pending(params.action(0)?.0)?)))?
        }
        _ => None,
    };
    let reader = match node.store().reader()? {
        Some(store) => node.reader(store)?,
        // A node in memory, as in tests, has to answer with the lock
        None => return guarded(|| run(&node, pending.as_ref(), method, params)),
    };
    drop(node);
    guarded(|| run(&reader, pending.as_ref(), method, params))
}

/// The methods of [`takes_long`]. `pending` is about the sender, for those that need it.
fn run(node: &Node, pending: Option<&Pending>, method: &str, params: &Params<'_>) -> Reply {
    let sender = || pending.context("the sender is missing");
    match method {
        "eth_call" => eth_call(node, params),
        "eth_getLogs" => logs_of(node, &params.0[0]),
        "eth_feeHistory" => fee_history(node, params),
        "eth_estimateGas" => estimate(node, sender()?.key.is_none(), params),
        "kisi_prepareTransaction" => prepare(node, sender()?, params),
        "eth_createAccessList" => access_list(node, params),
        "eth_simulateV1" => simulate(node, params),
        "debug_traceCall" => trace_call(node, params),
        "debug_traceTransaction" => trace_transaction(node, params),
        _ => trace_whole_block(node, params),
    }
}

fn eth_call(node: &Node, params: &Params<'_>) -> Reply {
    let header = params.state(node, 1)?;
    let mut sandbox = sandbox(node, &header, &params.overrides(2)?)?;
    sandbox.change_block(&params.block_override(3)?);
    let call = params.simulation(node, 0)?;
    let outcome = sandbox.run(&call, None).map_err(call_error)?;
    if outcome.receipt.success {
        Ok(bytes(&outcome.output))
    } else {
        Err(reverted(&outcome))
    }
}

/// There is nothing to declare in advance here, and it would not save any gas.
fn access_list(node: &Node, params: &Params<'_>) -> Reply {
    let header = params.state(node, 1)?;
    let mut sandbox = sandbox(node, &header, &params.overrides(2)?)?;
    let outcome = sandbox.run(&params.simulation(node, 0)?, None);
    let outcome = outcome.map_err(call_error)?;
    let mut list = json!({
        "accessList": [],
        "gasUsed": quantity(outcome.receipt.gas_used),
    });
    if !outcome.receipt.success {
        list["error"] = reverted(&outcome).message.into();
    }
    Ok(list)
}

fn read(node: &Node, syncing: bool, method: &str, params: &Params<'_>) -> Reply {
    let chain_id = node.genesis().chain_id;
    match method {
        "eth_chainId" => Ok(quantity(chain_id)),
        "net_version" => Ok(chain_id.to_string().into()),
        "eth_syncing" => Ok(syncing.into()),
        "eth_blockNumber" => Ok(quantity(node.tip().height)),
        "eth_gasPrice" => {
            let price = node.base_fee().checked_add(fee(node)?.tip);
            Ok(quantity(price.unwrap_or(node.base_fee()).units()))
        }
        "eth_maxPriorityFeePerGas" => Ok(quantity(fee(node)?.tip.units())),

        "eth_getBalance" => {
            let (address, header) = (params.address(0)?, params.state(node, 1)?);
            let account = Ledger::at(&header, node.store()).account(address)?;
            Ok(quantity(account.balance.units()))
        }
        "eth_getTransactionCount" => {
            let address = params.address(0)?;
            if params.0[1] == "pending" {
                return Ok(quantity(node.public_pending(address)?.next_nonce));
            }
            let header = params.state(node, 1)?;
            let account = Ledger::at(&header, node.store()).account(address)?;
            Ok(quantity(account.nonce))
        }
        "eth_getCode" => {
            let (address, header) = (params.address(0)?, params.state(node, 1)?);
            let code = Ledger::at(&header, node.store()).code(address)?;
            Ok(bytes(&code.unwrap_or_default()))
        }
        "eth_getStorageAt" => {
            let (address, header) = (params.address(0)?, params.state(node, 2)?);
            let slot = parse_word(&params.0[1]).ok_or_else(|| params.wrong(1, "a slot"))?;
            Ok(bytes(
                &Ledger::at(&header, node.store()).storage(address, slot)?,
            ))
        }

        "txpool_status" => Ok(json!({
            "pending": quantity(node.waiting() as u64),
            // Nobody may skip a number, so none waits for an earlier one
            "queued": "0x0",
        })),
        // Also tells wallets that this node knows private transactions. Older ones ignore
        // the wish and show the transaction to everybody
        "kisi_getPrivateTransaction" => {
            let id = params.hash(0)?;
            let until = node.private_until(&id);
            Ok(until
                .map(|until| json!({ "hash": bytes(&id), "expires": quantity(until) }))
                .into())
        }
        "kisi_getValidators" => {
            let stakes = node.stakes()?;
            Ok(stakes.map(|stakes| views::stakes(&stakes, node)).into())
        }
        "kisi_getSessions" => {
            let (address, header) = (params.address(0)?, params.state(node, 1)?);
            let sessions = Ledger::at(&header, node.store()).sessions(address)?;
            let nonce = Ledger::at(&header, node.store()).account(address)?.nonce;
            let now = node.genesis().slot_time(node.next_slot());
            let open = sessions.iter().filter(|s| s.is_open(nonce, now));
            Ok(open.map(views::session).collect::<Vec<_>>().into())
        }
        "kisi_getRandomness" => {
            let Some(header) = params.block(node, 0)? else {
                return Ok(Value::Null);
            };
            Ok(json!({
                "height": quantity(header.height),
                "random": bytes(&views::random_of(&header)),
                // Before the upgrade, anybody could know it in advance
                "isRandom": header.has_random(),
                "reveal": header.has_random().then(|| bytes(&header.random.reveal)),
                "revealedBy": views::address(header.proposer),
            }))
        }
        "kisi_getRules" => Ok(views::rules(node)),
        "kisi_getAutomaticCalls" => {
            let Some(header) = params.block(node, 0)? else {
                return Ok(Value::Null);
            };
            let automatic = node.automatic(header.height)?;
            Ok(automatic
                .map(|automatic| views::automatic_calls(&header, &automatic))
                .into())
        }
        "kisi_getStaker" => {
            let own = node.stakes_of(params.address(0)?)?;
            Ok(views::own_stakes(&own, node.genesis()))
        }

        // A checkpoint for those who trust the owner of this node
        "kisi_getCheckpoint" => {
            let header = node.newest_snapshot()?;
            Ok(header
                .map(|header| {
                    json!({
                        "network": bytes(&node.spec().hash()),
                        "height": quantity(header.height),
                        "hash": bytes(&header.id()),
                        "time": quantity(node.genesis().slot_time(header.slot)),
                        "checkpoint": Checkpoint::from(&header).to_string(),
                    })
                })
                .into())
        }

        "kisi_getBlock" => {
            let Some(header) = params.block(node, 0)? else {
                return Ok(Value::Null);
            };
            native_block(node, &header)
        }

        "eth_getBlockByNumber" | "eth_getBlockByHash" => {
            let full = params.0[1].as_bool().unwrap_or(false);
            let Some(header) = params.block(node, 0)? else {
                return Ok(Value::Null);
            };
            block(node, &header, full)
        }
        "eth_getBlockTransactionCountByNumber" | "eth_getBlockTransactionCountByHash" => {
            let Some(header) = params.block(node, 0)? else {
                return Ok(Value::Null);
            };
            let ids = node.store().transaction_ids(header.height)?;
            Ok(quantity(ids.len() as u64))
        }
        "eth_getBlockReceipts" => {
            let Some(header) = params.block(node, 0)? else {
                return Ok(Value::Null);
            };
            Ok(receipts(node, header.height)?.into())
        }
        "eth_getTransactionByBlockNumberAndIndex" | "eth_getTransactionByBlockHashAndIndex" => {
            let index = parse_quantity(&params.0[1]).ok_or_else(|| params.wrong(1, "an index"))?;
            let header = params.block(node, 0)?;
            let Some(block) = header.and_then(|h| node.store().block(h.height).transpose()) else {
                return Ok(Value::Null);
            };
            let block = block?;
            let index = usize::try_from(index).unwrap_or(usize::MAX);
            let tx = block.transactions.get(index);
            Ok(tx
                .map(|tx| views::transaction(&tx.body, Some((&block.header, index))))
                .into())
        }
        "eth_getTransactionByHash" => {
            let id = params.hash(0)?;
            if let Some(tx) = node.waiting_transaction(&id) {
                return Ok(views::transaction(&tx.body, None));
            }
            let Some(found) = node.store().transaction(&id)? else {
                return Ok(Value::Null);
            };
            let header = node.store().header(found.height)?;
            let place = header.as_ref().map(|h| (h, found.position as usize));
            Ok(views::transaction(&found.body, place))
        }
        "eth_getTransactionBySenderAndNonce" => {
            let (sender, nonce) = (params.address(0)?, params.quantity(1)?);
            let waiting = node.waiting_ids().into_iter();
            let mut waiting = waiting.filter_map(|id| node.waiting_transaction(&id));
            if let Some(tx) = waiting.find(|tx| tx.body.sender == sender && tx.body.nonce == nonce)
            {
                return Ok(views::transaction(&tx.body, None));
            }
            let Some(found) = node.store().transaction_with_nonce(sender, nonce)? else {
                return Ok(Value::Null);
            };
            let header = node.store().header(found.height)?;
            let place = header.as_ref().map(|h| (h, found.position as usize));
            Ok(views::transaction(&found.body, place))
        }
        "eth_getTransactionReceipt" => {
            let id = params.hash(0)?;
            if let Some(found) = node.store().transaction(&id)? {
                let all = receipts(node, found.height)?;
                return Ok(all.into_iter().nth(found.position as usize).into());
            }
            let Some(height) = node.store().automatic_height(&id)? else {
                return Ok(Value::Null);
            };
            // The last one is that of the automatic calls
            Ok(receipts(node, height)?.pop().into())
        }
        "eth_getUncleCountByBlockNumber" | "eth_getUncleCountByBlockHash" => Ok("0x0".into()),
        // The words of geth, which tell ethers to try another way
        _ => Err(RpcError::new(
            UNKNOWN_METHOD,
            format!("the method {method} does not exist/is not available"),
        )),
    }
}

fn refuse_ethereum() -> RpcError {
    RpcError::new(
        SERVER_ERROR,
        "Kisinode does not accept transactions of Ethereum wallets such as MetaMask, because \
         their ECDSA signatures are not safe from quantum computers. Use a Kisinode wallet, \
         which signs with ML-DSA-44, or send a native transaction with kisi_sendTransaction",
    )
}

fn send(shared: &SharedNode, node: &mut Node, syncing: bool, params: &Params<'_>) -> Reply {
    let is_private = match &params.0[1] {
        Value::Null => false,
        // Whoever misspells this must not find out from the public
        Value::Object(wishes) if wishes.keys().all(|key| key == "private") => {
            let wish = wishes.get("private").unwrap_or(&Value::Bool(false));
            wish.as_bool()
                .ok_or_else(|| params.wrong(1, "{ private: true }"))?
        }
        _ => return Err(params.wrong(1, "{ private: true }")),
    };
    // Never sends it to everybody instead. That is for the sender to decide
    if is_private && (syncing || !node.is_validator() && shared.private_peers() == 0) {
        let message = "this node cannot reach a validator for private transactions right now. \
                       Nothing was sent";
        return Err(RpcError::new(SERVER_ERROR, message));
    }
    let encoded = parse_bytes(&params.0[0]).ok_or_else(|| params.wrong(0, "a transaction"))?;
    let tx = Transaction::decode(&encoded)
        .map_err(InvalidTransaction::from)
        .map_err(SubmitError::from);
    let sent = tx.and_then(|tx| {
        if !is_private {
            return node.submit(tx);
        }
        let until = unix_time().as_secs() + MAX_PRIVATE_SECONDS;
        node.submit_private(tx, until, true)
    });
    match sent {
        Ok(id) => Ok(bytes(&id)),
        Err(SubmitError::Storage(error)) => Err(error.into()),
        Err(error) => Err(RpcError::new(SERVER_ERROR, error.to_string())),
    }
}

/// Everything that a wallet has to know before it signs, in one request.
fn prepare(node: &Node, pending: &Pending, params: &Params<'_>) -> Reply {
    let (sender, action) = params.action(0)?;
    let first = pending.key.is_none();
    let gas = node.gas_limit_for(sender, &action, params.witness(0, first));
    let gas = gas.map_err(call_error)?;
    let gas = gas.map_err(|outcome| reverted(&outcome))?;
    let fee = fee(node)?;
    Ok(json!({
        "chainId": quantity(node.genesis().chain_id),
        "nonce": quantity(pending.next_nonce),
        "needsPublicKey": first,
        "gas": quantity(gas),
        "maxFeePerGas": quantity(fee.max.units()),
        "maxPriorityFeePerGas": quantity(fee.tip.units()),
    }))
}

fn fee(node: &Node) -> Result<Fee, RpcError> {
    suggested_fee(node.base_fee()).ok_or_else(|| RpcError::new(SERVER_ERROR, "the fee is too high"))
}

fn fee_history(node: &Node, params: &Params<'_>) -> Reply {
    let count = parse_quantity(&params.0[0]).ok_or_else(|| params.wrong(0, "a number"))?;
    let newest = params.known_block(node, 1)?.height;
    let count = count.clamp(1, MAX_FEE_HISTORY).min(newest + 1);
    let percentiles = params.0[2].as_array().map_or(&[][..], Vec::as_slice);
    if percentiles.len() > MAX_ALTERNATIVES {
        return Err(params.wrong(2, "a short list"));
    }
    let oldest = newest + 1 - count;
    let (mut fees, mut ratios, mut rewards) = (Vec::new(), Vec::new(), Vec::new());
    for height in oldest..=newest {
        let header = params.at(node, height)?;
        let limit = node.spec().rules_at(header.slot).gas_limit;
        fees.push(quantity(header.base_fee.units()));
        ratios.push(header.gas_used as f64 / limit as f64);
        if !percentiles.is_empty() {
            rewards.push(rewards_of(node, &header, percentiles)?);
        }
    }
    let next = match node.store().header(newest + 1)? {
        Some(header) if newest < node.tip().height => header.base_fee,
        _ => node.base_fee(),
    };
    fees.push(quantity(next.units()));
    let mut history = json!({
        "oldestBlock": quantity(oldest),
        "baseFeePerGas": fees,
        "gasUsedRatio": ratios,
    });
    if !percentiles.is_empty() {
        history["reward"] = rewards.into();
    }
    Ok(history)
}

/// Tips such that the given percentages of the gas paid no more.
fn rewards_of(node: &Node, header: &Header, percentiles: &[Value]) -> Result<Value, RpcError> {
    let mut paid: Vec<(Amount, u64)> = Vec::new();
    if let Some(block) = node.store().block(header.height)? {
        let outcomes = node.outcomes(&block)?;
        paid.extend(
            block
                .transactions
                .iter()
                .zip(outcomes)
                .map(|(tx, outcome)| {
                    let above = tx.body.max_fee_per_gas.checked_sub(header.base_fee);
                    let tip = tx.body.max_tip_per_gas.min(above.unwrap_or_default());
                    (tip, outcome.receipt.gas_used)
                }),
        );
    }
    paid.sort();
    // Without the gas of automatic calls, which pays no tip
    let paid_gas: u64 = paid.iter().map(|(_, used)| used).sum();
    let tip_at = |percentile: &Value| {
        let wanted = paid_gas as f64 * percentile.as_f64().unwrap_or(50.0) / 100.0;
        let mut gas = 0;
        let found = paid.iter().find(|(_, used)| {
            gas += used;
            gas as f64 >= wanted
        });
        let found = found.or(paid.last());
        quantity(found.map_or(0, |(tip, _)| tip.units()))
    };
    Ok(percentiles.iter().map(tip_at).collect())
}

pub fn block(node: &Node, header: &Header, full: bool) -> Reply {
    let block = node.store().block(header.height)?;
    let outcomes = block.as_ref().map(|block| node.outcomes(block));
    let outcomes = outcomes.transpose()?.unwrap_or_default();
    let automatic = node.automatic(header.height)?;
    let gas_limit = node.spec().rules_at(header.slot).gas_limit;
    let time = |slot| node.genesis().slot_time(slot);
    Ok(views::block(
        header,
        block.as_ref(),
        &outcomes,
        automatic.as_ref(),
        time,
        gas_limit,
        full,
    ))
}

/// Everything about a block, for explorers.
pub(super) fn native_block(node: &Node, header: &Header) -> Reply {
    let block = node.store().block(header.height)?.unwrap_or_else(|| Block {
        header: header.clone(),
        transactions: Vec::new(),
    });
    let details = views::BlockDetails {
        outcomes: node.outcomes(&block)?,
        automatic: node.automatic(header.height)?,
        signers: signers(node, header)?,
        electorate: node.electorate(header)?,
        accounts: if header.height == 0 {
            first_accounts(node.genesis())
        } else {
            node.store().touched_accounts(header.height)?
        },
        block,
    };
    Ok(details.view(node))
}

/// Block 0 has no transactions that could have touched them.
fn first_accounts(genesis: &Genesis) -> Vec<(Address, Account)> {
    let mut accounts: BTreeMap<Address, Account> = BTreeMap::new();
    for (address, balance) in &genesis.balances {
        accounts.entry(*address).or_default().balance = *balance;
    }
    for (address, nonce) in &genesis.nonces {
        accounts.entry(*address).or_default().nonce = *nonce;
    }
    accounts.into_iter().collect()
}

fn receipts(node: &Node, height: u64) -> Result<Vec<Value>, RpcError> {
    let Some(block) = node.store().block(height)? else {
        return Ok(Vec::new());
    };
    let automatic = node.automatic(height)?;
    let outcomes = node.outcomes(&block)?;
    Ok(views::receipts(&block, &outcomes, automatic.as_ref()))
}

/// The block after this one, with some changes of the state.
pub fn sandbox<'a>(
    node: &'a Node,
    header: &'a Header,
    changes: &[(Address, Override)],
) -> Result<Sandbox<'a, Store>, RpcError> {
    let slot = if header.height == node.tip().height {
        node.next_slot()
    } else {
        header.slot + 1
    };
    let mut sandbox = Sandbox::new(node.spec(), header, node.store(), slot).map_err(call_error)?;
    for (address, change) in changes {
        sandbox.change(*address, change)?;
    }
    Ok(sandbox)
}

fn estimate(node: &Node, first: bool, params: &Params<'_>) -> Reply {
    let (sender, action) = params.action(0)?;
    let witness = params.witness(0, first);
    let changes = params.overrides(2)?;
    let gas = if changes.is_empty() {
        node.gas_for(sender, &action, witness)
    } else {
        let header = params.state(node, 1)?;
        let call = Simulation {
            encoded_len: transaction_len(&action, witness),
            ..params.simulation(node, 0)?
        };
        let most = most_gas(node.spec(), node.next_slot());
        sandbox(node, &header, &changes)?.estimate_gas(&call, most)
    };
    let gas = gas.map_err(call_error)?;
    gas.map(quantity).map_err(|outcome| reverted(&outcome))
}

pub fn call_error(error: CallError) -> RpcError {
    match error {
        CallError::Rejected(reason) => RpcError::new(SERVER_ERROR, reason),
        CallError::Storage(error) => error.into(),
    }
}

/// In the form of geth, from which tools read the reason.
fn reverted(outcome: &Outcome) -> RpcError {
    if outcome.output.is_empty() && outcome.receipt.gas_used >= MAX_CALL_GAS {
        return RpcError::new(SERVER_ERROR, "out of gas");
    }
    let message = match revert_reason(&outcome.output) {
        Some(reason) => format!("execution reverted: {reason}"),
        None => "execution reverted".into(),
    };
    RpcError {
        data: Some(bytes(&outcome.output)),
        ..RpcError::new(REVERTED, message)
    }
}

/// What `eth_getLogs` looks for.
struct Filter {
    addresses: Vec<Address>,
    /// For each place, the topics that fit. All do if there are none.
    topics: Vec<Vec<Hash>>,
}

impl Filter {
    fn parse(filter: &Value) -> Option<Self> {
        // One value, a list of them, or nothing
        fn list<T>(value: &Value, parse: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
            match value {
                Value::Null => Some(Vec::new()),
                Value::Array(values) if values.len() <= MAX_ALTERNATIVES => {
                    values.iter().map(parse).collect()
                }
                Value::Array(_) => None,
                value => Some(vec![parse(value)?]),
            }
        }
        let topics = match &filter["topics"] {
            Value::Null => Vec::new(),
            Value::Array(places) if places.len() <= 4 => {
                let places = places.iter().map(|place| list(place, parse_hash));
                places.collect::<Option<_>>()?
            }
            _ => return None,
        };
        Some(Self {
            addresses: list(&filter["address"], parse_address)?,
            topics,
        })
    }

    fn matches(&self, log: &Log) -> bool {
        let address = self.addresses.is_empty() || self.addresses.contains(&log.address);
        // An empty place still requires that there is a topic
        address
            && self.topics.len() <= log.topics.len()
            && (self.topics.iter().zip(&log.topics))
                .all(|(wanted, topic)| wanted.is_empty() || wanted.contains(topic))
    }
}

/// Answers `eth_getLogs`.
pub fn logs_of(node: &Node, request: &Value) -> Reply {
    let wrong = || RpcError::new(INVALID_PARAMS, "invalid argument 0: expected a filter");
    let end = |name: &str| -> Result<u64, RpcError> {
        match &request[name] {
            Value::Null => Ok(node.tip().height),
            // A range may end after the newest block
            block => match parse_quantity(block) {
                Some(height) => Ok(height),
                None => {
                    let header = find_block(node, block)?;
                    Ok(header.ok_or_else(wrong)?.height)
                }
            },
        }
    };
    let (from, to) = match &request["blockHash"] {
        Value::Null => (end("fromBlock")?, end("toBlock")?),
        hash => {
            let header = find_block(node, hash)?;
            let header = header.ok_or_else(|| RpcError::new(SERVER_ERROR, "unknown block"))?;
            (header.height, header.height)
        }
    };
    Ok(logs_between(node, request, from, to.min(node.tip().height))?.into())
}

/// Logs in these blocks that fit to the addresses and topics of a filter.
pub fn logs_between(
    node: &Node,
    request: &Value,
    from: u64,
    to: u64,
) -> Result<Vec<Value>, RpcError> {
    let wrong = || RpcError::new(INVALID_PARAMS, "invalid argument 0: expected a filter");
    let filter = Filter::parse(request).ok_or_else(wrong)?;
    if from > to {
        return Ok(Vec::new());
    }
    if to - from >= MAX_LOG_RANGE {
        let message = format!("a request for logs can cover at most {MAX_LOG_RANGE} blocks");
        return Err(RpcError::new(LIMIT_EXCEEDED, message));
    }
    let first_topics = filter.topics.first().map_or(&[][..], Vec::as_slice);
    let found = node.store().transactions_with_logs(
        from..=to,
        &filter.addresses,
        first_topics,
        MAX_LOG_TRANSACTIONS + 1,
    )?;
    let too_many = || {
        let message = "the request matches too many logs, use a smaller range of blocks";
        RpcError::new(LIMIT_EXCEEDED, message)
    };
    if found.len() > MAX_LOG_TRANSACTIONS {
        return Err(too_many());
    }
    let mut logs = Vec::new();
    let mut total = 0;
    for transactions in found.chunk_by(|a, b| a.0 == b.0) {
        let height = transactions[0].0;
        let missing = || anyhow::anyhow!("block {height} is incomplete");
        let header = node.store().header(height)?.ok_or_else(missing)?;
        let outcomes = node.store().outcomes(height)?.ok_or_else(missing)?;
        let mut ids = node.store().transaction_ids(height)?;
        let mut receipts: Vec<_> = outcomes.into_iter().map(|o| o.receipt).collect();
        // Their receipt comes after those of the transactions
        if let Some(automatic) = node.automatic(height)? {
            ids.push(automatic_id(&header));
            receipts.push(automatic.receipt);
        }
        let mut index = 0;
        for (position, receipt) in receipts.iter().enumerate() {
            for log in &receipt.logs {
                if filter.matches(log) {
                    total += EMPTY_LOG_LEN + 2 * log.data.len() + 70 * log.topics.len();
                    if total > MAX_LOG_BYTES {
                        return Err(too_many());
                    }
                    let id = ids.get(position).ok_or_else(missing)?;
                    logs.push(views::log(log, &header, id, position, index));
                }
                index += 1;
            }
        }
    }
    Ok(logs)
}

#[cfg(test)]
mod tests {
    use std::{
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    use kisi_core::{ChainSpec, Upgrade, crypto::SecretKey};

    use super::*;

    fn node(path: &std::path::Path) -> Node {
        let key = SecretKey::ml_dsa_44(&[1; 32]);
        let genesis = Genesis {
            chain_id: 7,
            start_time: 0,
            rules: Default::default(),
            community_pool: Address::from_bytes([0xcc; 20]),
            validators: vec![key.public_key()],
            balances: vec![],
            nonces: vec![],
        };
        let upgrades = vec![Upgrade {
            slot: 1,
            contracts: true,
            ..Upgrade::default()
        }];
        let spec = ChainSpec::new(genesis, upgrades).unwrap();
        Node::with_store(spec, Store::open(path).unwrap()).unwrap()
    }

    #[test]
    fn slow_requests_do_not_hold_the_node() {
        // Code that jumps back to its start until its gas is used up, many times over
        let address = format!("0x{}", "11".repeat(20));
        let call = json!({"to": address});
        let block = json!({
            "stateOverrides": {&address: {"code": "0x5b5f56"}},
            "calls": vec![call; 3],
        });
        let params = json!([{"blockStateCalls": [block]}]);
        let folder = tempfile::tempdir().unwrap();
        let shared = SharedNode::new(node(&folder.path().join("chain.sqlite")));
        let (done, answered) = mpsc::channel();
        let caller = shared.clone();
        thread::spawn(move || {
            let reply = call_of(&caller, "eth_simulateV1", &params);
            done.send(reply).unwrap();
        });
        // Until the call runs, which takes the turn first
        while shared.try_turn() {
            thread::yield_now();
        }
        thread::sleep(Duration::from_millis(5));
        let asked = Instant::now();
        drop(shared.lock());
        let waited = asked.elapsed();
        answered.recv().unwrap().unwrap();
        // Had the call kept the lock, both would take as long
        let rest = asked.elapsed();
        assert!(
            waited < rest / 2,
            "waited {waited:?} of {rest:?} for the lock"
        );
    }

    #[test]
    fn everything_that_takes_long_waits_for_its_turn_without_the_node() {
        let folder = tempfile::tempdir().unwrap();
        let shared = SharedNode::new(node(&folder.path().join("chain.sqlite")));
        let call = json!({"data": "0x00"});
        for (method, params) in [
            ("eth_call", json!([call])),
            ("eth_estimateGas", json!([call])),
            ("kisi_prepareTransaction", json!([call])),
            ("eth_getLogs", json!([{}])),
            ("eth_feeHistory", json!(["0x1", "latest"])),
        ] {
            let turn = shared.one_at_a_time();
            let (done, answered) = mpsc::channel();
            let caller = shared.clone();
            thread::spawn(move || {
                let _ = call_of(&caller, method, &params);
                done.send(()).unwrap();
            });
            let early = answered.recv_timeout(Duration::from_millis(50));
            assert!(early.is_err(), "{method} does not wait for its turn");
            drop(shared.lock());
            drop(turn);
            answered.recv().unwrap();
        }
    }

    fn call_of(shared: &SharedNode, method: &str, params: &Value) -> Reply {
        let filters = crate::rpc::filters::Filters::default();
        call(shared, &filters.of([127, 0, 0, 1].into()), method, params)
    }
}
