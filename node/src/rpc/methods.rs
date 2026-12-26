use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
};

use kisi_chain::{
    Checkpoint, Fee, Storage, SubmitError, Witness, explorer::signers, revert_reason,
    suggested_fee, unhex_vec,
};
use kisi_core::{
    Action, Address, Amount, Genesis, MAX_STEPS, Step, Transaction,
    block::{Block, Header},
    crypto::Hash,
    evm::{CallError, Log, MAX_CALL_GAS, Outcome},
    ledger::{InvalidTransaction, Ledger, Simulation, most_gas},
    state::Account,
};
use serde_json::{Value, json};

use super::{
    INTERNAL_ERROR, INVALID_PARAMS, LIMIT_EXCEEDED, REVERTED, RpcError, SERVER_ERROR,
    UNKNOWN_METHOD,
    views::{self, bytes, quantity},
};
use crate::{Node, SharedNode, Store};

/// Blocks that one request for logs can cover.
const MAX_LOG_RANGE: u64 = 10_000;
/// Transactions with logs that match by address and first topic.
const MAX_LOG_TRANSACTIONS: usize = 1_000;
/// Total length of the topics and data in an answer.
const MAX_LOG_BYTES: usize = 2_000_000;
/// Addresses or alternatives for a topic in one filter.
const MAX_ALTERNATIVES: usize = 100;
const MAX_FEE_HISTORY: u64 = 100;

type Reply = Result<Value, RpcError>;

pub fn call(shared: &SharedNode, method: &str, params: &Value) -> Reply {
    let params = Params(params);
    // Those that need no lock come first
    match method {
        "net_listening" => return Ok(true.into()),
        "net_peerCount" => return Ok(quantity(shared.peers() as u64)),
        "web3_clientVersion" => {
            return Ok(concat!("kisinode/", env!("CARGO_PKG_VERSION")).into());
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
    let mut node = shared.lock();
    if method == "kisi_sendTransaction" {
        return send(&mut node, &params);
    }
    // Reading cannot leave the chain half updated. So a mistake here must not stop
    // the node, as a panic with the lock would
    let read = AssertUnwindSafe(|| read(&node, syncing, method, &params));
    catch_unwind(read).unwrap_or_else(|_| Err(RpcError::new(INTERNAL_ERROR, "internal error")))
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
        "eth_feeHistory" => fee_history(node, params),

        "eth_getBalance" => {
            let (address, header) = (params.address(0)?, params.state(node, 1)?);
            let account = Ledger::at(&header, node.store()).account(address)?;
            Ok(quantity(account.balance.units()))
        }
        "eth_getTransactionCount" => {
            let address = params.address(0)?;
            if params.0[1] == "pending" {
                return Ok(quantity(node.pending(address)?.next_nonce));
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

        "eth_call" => {
            let header = params.state(node, 1)?;
            params.no_overrides(2)?;
            let call = params.simulation(node, 0)?;
            let outcome = simulate(node, &header, &call)?;
            if outcome.receipt.success {
                Ok(bytes(&outcome.output))
            } else {
                Err(reverted(&outcome))
            }
        }
        "eth_estimateGas" => {
            params.no_overrides(2)?;
            let (sender, action) = params.action(0)?;
            let witness = params.witness(0, node.pending(sender)?.key.is_none());
            let gas = node.gas_for(sender, &action, witness);
            let gas = gas.map_err(call_error)?;
            gas.map(quantity).map_err(|outcome| reverted(&outcome))
        }
        "kisi_prepareTransaction" => prepare(node, params),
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
        "eth_getTransactionReceipt" => {
            let Some(found) = node.store().transaction(&params.hash(0)?)? else {
                return Ok(Value::Null);
            };
            let all = receipts(node, found.height)?;
            Ok(all.into_iter().nth(found.position as usize).into())
        }
        "eth_getLogs" => logs(node, params),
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

fn send(node: &mut Node, params: &Params<'_>) -> Reply {
    let encoded = parse_bytes(&params.0[0]).ok_or_else(|| params.wrong(0, "a transaction"))?;
    let tx = Transaction::decode(&encoded)
        .map_err(InvalidTransaction::from)
        .map_err(SubmitError::from);
    match tx.and_then(|tx| node.submit(tx)) {
        Ok(id) => Ok(bytes(&id)),
        Err(SubmitError::Storage(error)) => Err(error.into()),
        Err(error) => Err(RpcError::new(SERVER_ERROR, error.to_string())),
    }
}

/// Everything that a wallet has to know before it signs, in one request.
fn prepare(node: &Node, params: &Params<'_>) -> Reply {
    let (sender, action) = params.action(0)?;
    let pending = node.pending(sender)?;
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
    let tip_at = |percentile: &Value| {
        let wanted = header.gas_used as f64 * percentile.as_f64().unwrap_or(50.0) / 100.0;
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

fn block(node: &Node, header: &Header, full: bool) -> Reply {
    let block = node.store().block(header.height)?;
    let outcomes = block.as_ref().map(|block| node.outcomes(block));
    let outcomes = outcomes.transpose()?.unwrap_or_default();
    let gas_limit = node.spec().rules_at(header.slot).gas_limit;
    let time = |slot| node.genesis().slot_time(slot);
    Ok(views::block(
        header,
        block.as_ref(),
        &outcomes,
        time,
        gas_limit,
        full,
    ))
}

/// Everything about a block, for explorers.
fn native_block(node: &Node, header: &Header) -> Reply {
    let block = node.store().block(header.height)?.unwrap_or_else(|| Block {
        header: header.clone(),
        transactions: Vec::new(),
    });
    let details = views::BlockDetails {
        outcomes: node.outcomes(&block)?,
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
    Ok(views::receipts(&block, &node.outcomes(&block)?))
}

fn simulate(node: &Node, header: &Header, call: &Simulation) -> Result<Outcome, RpcError> {
    let result = if header.height == node.tip().height {
        node.simulate(call)
    } else {
        call.run(node.spec(), header, node.store(), header.slot + 1)
    };
    result.map_err(call_error)
}

fn call_error(error: CallError) -> RpcError {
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

fn logs(node: &Node, params: &Params<'_>) -> Reply {
    let request = &params.0[0];
    let filter = Filter::parse(request).ok_or_else(|| params.wrong(0, "a filter"))?;
    let end = |name: &str| -> Result<u64, RpcError> {
        match &request[name] {
            Value::Null => Ok(node.tip().height),
            // A range may end after the newest block
            block => match parse_quantity(block) {
                Some(height) => Ok(height),
                None => {
                    let header = find_block(node, block)?;
                    Ok(header.ok_or_else(|| params.wrong(0, "a filter"))?.height)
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
    let to = to.min(node.tip().height);
    if from > to {
        return Ok(json!([]));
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
        let ids = node.store().transaction_ids(height)?;
        let mut index = 0;
        for (position, outcome) in outcomes.iter().enumerate() {
            for log in &outcome.receipt.logs {
                if filter.matches(log) {
                    total += log.data.len() + 32 * log.topics.len();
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
    Ok(logs.into())
}

/// The parameters of a request, as a list.
struct Params<'a>(&'a Value);

impl Params<'_> {
    fn wrong(&self, index: usize, expected: &str) -> RpcError {
        let message = format!("invalid argument {index}: expected {expected}");
        RpcError::new(INVALID_PARAMS, message)
    }

    fn address(&self, index: usize) -> Result<Address, RpcError> {
        parse_address(&self.0[index]).ok_or_else(|| self.wrong(index, "an address"))
    }

    fn hash(&self, index: usize) -> Result<Hash, RpcError> {
        parse_hash(&self.0[index]).ok_or_else(|| self.wrong(index, "a hash"))
    }

    /// `None` if there is no such block.
    fn block(&self, node: &Node, index: usize) -> Result<Option<Header>, RpcError> {
        find_block(node, &self.0[index])
    }

    fn known_block(&self, node: &Node, index: usize) -> Result<Header, RpcError> {
        let header = self.block(node, index)?;
        header.ok_or_else(|| RpcError::new(SERVER_ERROR, "unknown block"))
    }

    fn at(&self, node: &Node, height: u64) -> Result<Header, RpcError> {
        let header = node.store().header(height)?;
        header.ok_or_else(|| RpcError::new(SERVER_ERROR, "unknown block"))
    }

    /// A block whose state is still there.
    fn state(&self, node: &Node, index: usize) -> Result<Header, RpcError> {
        let header = self.known_block(node, index)?;
        if node.tip().height - header.height > Store::KEPT_STATES {
            let message = format!(
                "the state is only available for the newest {} blocks",
                Store::KEPT_STATES
            );
            return Err(RpcError::new(SERVER_ERROR, message));
        }
        Ok(header)
    }

    /// Refuses what would silently change the result if it was ignored.
    fn no_overrides(&self, index: usize) -> Result<(), RpcError> {
        match &self.0[index] {
            Value::Null => Ok(()),
            Value::Object(overrides) if overrides.is_empty() => Ok(()),
            _ => Err(RpcError::new(
                INVALID_PARAMS,
                "state overrides are not supported",
            )),
        }
    }

    /// Sender and action of a call that looks like a transaction.
    fn action(&self, index: usize) -> Result<(Address, Action), RpcError> {
        let request = &self.0[index];
        let optional = |name: &str| Some(&request[name]).filter(|value| !value.is_null());
        let sponsor = optional("sponsor");
        let from = match optional("from") {
            Some(from) => parse_address(from).ok_or_else(|| self.wrong(index, "a sender"))?,
            None => Address::from_bytes([0; Address::LEN]),
        };
        // Ethereum has no words for stakes, so they come in the encoding of this
        // network
        if let Some(action) = optional("action") {
            let action = parse_bytes(action).and_then(|bytes| borsh::from_slice(&bytes).ok());
            return Ok((from, action.ok_or_else(|| self.wrong(index, "an action"))?));
        }
        if let Some(calls) = optional("calls") {
            let calls = calls.as_array().filter(|calls| calls.len() <= MAX_STEPS);
            let steps = calls.and_then(|calls| calls.iter().map(parse_step).collect());
            let steps = steps.ok_or_else(|| self.wrong(index, "1 to 16 calls"))?;
            let action = match sponsor {
                Some(sponsor) => Action::Sponsored {
                    sponsor: parse_address(sponsor)
                        .ok_or_else(|| self.wrong(index, "a sponsor"))?,
                    steps,
                },
                None => Action::Batch { steps },
            };
            return Ok((from, action));
        }
        let value = match optional("value") {
            Some(value) => parse_amount(value).ok_or_else(|| self.wrong(index, "a value"))?,
            None => Amount::ZERO,
        };
        let input = match optional("input").or(optional("data")) {
            Some(input) => parse_bytes(input).ok_or_else(|| self.wrong(index, "an input"))?,
            None => Vec::new(),
        };
        let action = match optional("to") {
            Some(to) => {
                let to = parse_address(to).ok_or_else(|| self.wrong(index, "a recipient"))?;
                Action::Call { to, value, input }
            }
            None => Action::Create {
                value,
                init_code: input,
            },
        };
        Ok((from, action))
    }

    /// How the sender would sign. `session: true` in the request means with a key of a
    /// session.
    fn witness(&self, index: usize, first: bool) -> Witness {
        match self.0[index]["session"].as_bool() {
            Some(true) => Witness::Session,
            _ => Witness::of_account(first),
        }
    }

    fn simulation(&self, node: &Node, index: usize) -> Result<Simulation, RpcError> {
        let (sender, action) = self.action(index)?;
        let gas = parse_quantity(&self.0[index]["gas"]);
        let mut steps = Vec::new();
        let (to, value, input) = match action {
            Action::Create { value, init_code } => (None, value, init_code),
            Action::Call { to, value, input } => (Some(to), value, input),
            Action::Batch { steps: all } | Action::Sponsored { steps: all, .. } => {
                steps = all;
                (Some(sender), Amount::ZERO, Vec::new())
            }
            Action::RotateKey { .. } | Action::Stake(_) | Action::Session(_) => {
                return Err(self.wrong(index, "a call"));
            }
        };
        let limit = most_gas(node.spec(), node.next_slot());
        Ok(Simulation {
            sender,
            to,
            value,
            input,
            steps,
            gas_limit: gas.unwrap_or(limit).min(limit),
            encoded_len: 0,
        })
    }
}

/// One of several calls, with the names that wallets use for them (EIP-5792).
fn parse_step(call: &Value) -> Option<Step> {
    let optional = |name: &str| Some(&call[name]).filter(|value| !value.is_null());
    Some(Step {
        to: parse_address(optional("to")?)?,
        value: optional("value").map_or(Some(Amount::ZERO), parse_amount)?,
        input: optional("data")
            .or(optional("input"))
            .map_or(Some(Vec::new()), parse_bytes)?,
    })
}

/// A number, a name like `latest`, a hash, or an object with a number or a hash.
fn find_block(node: &Node, block: &Value) -> Result<Option<Header>, RpcError> {
    let block = match block {
        Value::Object(fields) => (fields.get("blockHash"))
            .or(fields.get("blockNumber"))
            .unwrap_or(&Value::Null),
        block => block,
    };
    let height = match block.as_str() {
        // Every block is final at once, so all of these are the same
        None if block.is_null() => return Ok(Some(node.tip().clone())),
        Some("latest" | "pending" | "safe" | "finalized") => return Ok(Some(node.tip().clone())),
        Some("earliest") => Some(0),
        _ => match parse_hash(block) {
            Some(hash) => node.store().height_of(&hash)?,
            None => {
                let wrong = || RpcError::new(INVALID_PARAMS, "expected the number of a block");
                Some(parse_quantity(block).ok_or_else(wrong)?)
            }
        },
    };
    // Of the block with which a snapshot starts, there is only the header
    let first = node.store().first_block()?;
    let known = |height: &u64| *height == 0 || (first..=node.tip().height).contains(height);
    match height.filter(known) {
        Some(height) => Ok(node.store().header(height)?),
        None => Ok(None),
    }
}

/// Hexadecimal text without unnecessary zeros, although nobody minds them. Also
/// takes plain numbers, which some people type by hand.
fn parse_number(value: &Value) -> Option<u128> {
    match value {
        Value::Number(number) => number.as_u64().map(u128::from),
        Value::String(text) => {
            let digits = text.strip_prefix("0x")?;
            // The parser of the standard library would accept a sign
            let valid = digits.bytes().all(|byte| byte.is_ascii_hexdigit());
            valid.then(|| u128::from_str_radix(digits, 16).ok())?
        }
        _ => None,
    }
}

fn parse_quantity(value: &Value) -> Option<u64> {
    parse_number(value)?.try_into().ok()
}

fn parse_amount(value: &Value) -> Option<Amount> {
    parse_number(value).map(Amount::from_units)
}

fn parse_bytes(value: &Value) -> Option<Vec<u8>> {
    unhex_vec(value.as_str()?.strip_prefix("0x")?)
}

fn parse_hash(value: &Value) -> Option<Hash> {
    parse_bytes(value)?.try_into().ok()
}

/// A slot, which some tools shorten like a number.
fn parse_word(value: &Value) -> Option<Hash> {
    let digits = value.as_str()?.strip_prefix("0x")?;
    unhex_vec(&format!("{digits:0>64}"))?.try_into().ok()
}

/// Takes both ways to write an address.
fn parse_address(value: &Value) -> Option<Address> {
    let text = value.as_str()?;
    kisi_chain::parse_address(text).ok()
}
