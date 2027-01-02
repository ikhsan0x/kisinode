//! What RPC tells about the calls that blocks make by themselves, see kips/kip-10.md.

use kisi_chain::{Storage, TOKEN_GAS};
use kisi_core::{
    Action, Address, Amount, ChainSpec, Genesis, KISI_SCHEDULER, Rules, Step, Transaction,
    TransactionBody, Upgrade,
    crypto::{OneTimeKeys, SecretKey},
    evm::keccak,
    ledger::{SYSTEM_SENDER, automatic_id},
    session::{SessionAction, Target},
    staking::{StakeAction, StakingRules},
    wallet::{Account, SeedPhrase},
};
use serde_json::{Value, json};

use super::{
    LOCAL,
    filters::{Filters, Topic, Watch},
    methods,
    views::{self, address, bytes},
};
use crate::{Node, SharedNode, Store};

const RAN: &str = "Ran(uint256,bool,uint256)";

fn account() -> Account {
    Account::new(&SeedPhrase::from_entropy(&[0; 32]), 0, 0)
}

/// A validator that decides alone, with the services from the first block on.
fn node() -> Node {
    let validator = SecretKey::ml_dsa_44(&[0xaa; 32]);
    let genesis = Genesis {
        chain_id: 5_494,
        start_time: 1_800_000_000,
        rules: Rules::default(),
        community_pool: Address::from_bytes([0xcc; 20]),
        validators: vec![validator.public_key()],
        balances: vec![(account().address(), "1000".parse().unwrap())],
        nonces: vec![],
    };
    let upgrade = Upgrade {
        slot: 1,
        contracts: true,
        extended: true,
        services: true,
        staking: Some(StakingRules {
            period_slots: 600,
            max_validators: 4,
            min_stake: Amount::ONE_KISI,
            unbonding_periods: 2,
            min_total_stake: "1000000".parse().unwrap(),
            min_validators: 4,
            faucet: None,
        }),
        ..Upgrade::default()
    };
    let spec = ChainSpec::new(genesis, vec![upgrade]).unwrap();
    let mut node = Node::with_store(spec, Store::in_memory().unwrap()).unwrap();
    node.vote_with(validator, [0; 32]).unwrap();
    node
}

fn send(node: &mut Node, to: Address, value: &str, input: Vec<u8>) -> [u8; 32] {
    let account = account();
    let nonce = node.pending(account.address()).unwrap().next_nonce;
    let body = TransactionBody {
        chain_id: 5_494,
        nonce,
        sender: account.address(),
        gas_limit: 8_000_000,
        max_fee_per_gas: Amount::from_units(100_000_000_000),
        max_tip_per_gas: Amount::ZERO,
        action: Action::Call {
            to,
            value: value.parse().unwrap(),
            input,
        },
    };
    let tx: Transaction = account.sign(body, nonce == 0, &[0; 32]);
    node.submit(tx).unwrap()
}

fn word(number: u64) -> [u8; 32] {
    let mut word = [0; 32];
    word[24..].copy_from_slice(&number.to_be_bytes());
    word
}

/// Schedules one call at the time of `slot`.
fn schedule(node: &mut Node, slot: u64) -> [u8; 32] {
    let mut input =
        keccak(b"schedule(address,bytes,uint96,uint32,uint64,uint32,uint32)")[..4].to_vec();
    for part in [
        word(0x77),
        word(7 * 32),
        word(0),
        word(100_000),
        word(node.genesis().slot_time(slot)),
        word(0),
        word(0),
        word(0),
    ] {
        input.extend(part);
    }
    send(node, KISI_SCHEDULER, "1", input)
}

#[test]
fn tools_see_the_calls_that_blocks_make() {
    let mut node = node();
    // Block 1 installs the contracts and takes two jobs, block 3 runs the first one
    // without transactions, block 4 runs the second one together with a payment
    schedule(&mut node, 3);
    schedule(&mut node, 4);
    node.tick(1, true).unwrap();
    node.tick(2, true).unwrap();
    assert_eq!(node.tip().height, 1, "nothing was due");
    let filters = Filters::default();
    let filters = filters.of(LOCAL);
    let shared = SharedNode::new(node);
    let ask = |method: &str, params: Value| -> Value {
        methods::call(&shared, &filters, method, &params)
            .unwrap_or_else(|error| panic!("{method}: {}", error.message))
    };
    let topic = bytes(&keccak(RAN.as_bytes()));
    let filter = ask("eth_newFilter", json!([{ "topics": [topic] }]));
    shared.lock().tick(3, true).unwrap();
    let payment = send(
        &mut shared.lock(),
        Address::from_bytes([5; 20]),
        "1",
        vec![],
    );
    shared.lock().tick(4, true).unwrap();
    assert_eq!(shared.lock().tip().height, 3);

    let header = shared.lock().store().header(2).unwrap().unwrap();
    let id = bytes(&automatic_id(&header));
    let receipts = ask("eth_getBlockReceipts", json!(["0x2"]));
    let receipt = &receipts[0];
    assert_eq!(receipts.as_array().unwrap().len(), 1);
    assert_eq!(receipt["transactionHash"], id);
    assert_eq!(receipt["transactionIndex"], "0x0");
    assert_eq!(receipt["from"], address(SYSTEM_SENDER));
    assert_eq!(receipt["to"], Value::Null);
    assert_eq!(receipt["status"], "0x1");
    assert_eq!(receipt["effectiveGasPrice"], "0x0");
    assert_eq!(receipt["gasUsed"], format!("{:#x}", header.gas_used));
    assert_eq!(ask("eth_getTransactionReceipt", json!([id])), *receipt);
    assert_eq!(ask("eth_getTransactionByHash", json!([id])), Value::Null);

    // With a transaction, it comes after that one
    let both = ask("eth_getBlockReceipts", json!(["0x3"]));
    assert_eq!(both.as_array().unwrap().len(), 2);
    assert_eq!(both[0]["transactionHash"], bytes(&payment));
    assert_eq!(both[1]["transactionIndex"], "0x1");
    let used = |place: usize| {
        u64::from_str_radix(&both[place]["gasUsed"].as_str().unwrap()[2..], 16).unwrap()
    };
    assert_eq!(
        both[1]["cumulativeGasUsed"],
        format!("{:#x}", used(0) + used(1))
    );

    let logs = ask(
        "eth_getLogs",
        json!([{ "fromBlock": "0x2", "toBlock": "0x3", "topics": [topic] }]),
    );
    let logs = logs.as_array().unwrap();
    assert_eq!(logs.len(), 2);
    assert_eq!(logs[0]["transactionHash"], id);
    assert_eq!(logs[0]["transactionIndex"], "0x0");
    assert_eq!(logs[1]["transactionIndex"], "0x1");
    // A job that is over says so before it says that it ran
    assert_eq!(logs[1]["logIndex"], both[1]["logs"][1]["logIndex"]);
    // Subscriptions and filters take the same way
    let news = ask("eth_getFilterChanges", json!([filter]));
    assert_eq!(news.as_array().unwrap(), logs);
    let by_address = ask(
        "eth_getLogs",
        json!([{ "fromBlock": "0x2", "address": address(KISI_SCHEDULER) }]),
    );
    assert_eq!(by_address.as_array().unwrap().len(), 4);

    let block = ask("eth_getBlockByNumber", json!(["0x2", false]));
    assert_eq!(block["transactions"], json!([]));
    assert_ne!(block["logsBloom"], bytes(&[0; 256]));
    let calls = ask("kisi_getAutomaticCalls", json!(["0x2"]));
    assert_eq!(calls["transactionHash"], id);
    assert_eq!(calls["calls"][0]["to"], address(KISI_SCHEDULER));
    assert_eq!(calls["calls"][0]["success"], true);
    assert_ne!(calls["calls"][0]["paid"], "0x0");
    assert_eq!(ask("kisi_getAutomaticCalls", json!(["0x1"])), Value::Null);
    let native = ask("kisi_getBlock", json!(["0x2"]));
    assert_eq!(native["automatic"], calls);
    // What the calls have paid is a part of the fees
    assert_eq!(native["fees"], calls["calls"][0]["paid"]);
    assert_eq!(ask("kisi_getRules", json!([]))["services"], true);
    let traces = ask(
        "debug_traceBlockByNumber",
        json!(["0x3", { "tracer": "callTracer" }]),
    );
    assert_eq!(traces.as_array().unwrap().len(), 1);
    let history = ask("eth_feeHistory", json!(["0x2", "latest", [50]]));
    assert_eq!(history["reward"].as_array().unwrap().len(), 2);
}

/// Returns 2.5 MB of zeros, for the price of one call.
const TALKATIVE: &str = "0x622625a05ff3";

fn asked(body: &Value) -> Value {
    let server = super::Server {
        node: SharedNode::new(node()),
        guard: None,
        filters: std::sync::Arc::default(),
    };
    super::answer(
        &server,
        LOCAL,
        &serde_json::to_vec(body).unwrap(),
        || Ok(()),
    )
}

/// A server for visitors, and what limits them.
pub fn public() -> (super::Server, std::sync::Arc<super::Guard>) {
    let guard = std::sync::Arc::new(super::Guard::new(None));
    let server = super::Server {
        node: SharedNode::new(node()),
        guard: Some(guard.clone()),
        filters: std::sync::Arc::default(),
    };
    (server, guard)
}

#[test]
fn answers_have_a_longest_length() {
    let to = address(Address::from_bytes([0x11; 20]));
    let changes = json!({ to.as_str().unwrap(): { "code": TALKATIVE } });
    let call = json!({ "to": to });
    let one = json!({
        "id": 1, "method": "eth_call", "params": [call, "latest", changes],
    });
    let batch = asked(&vec![one; 20].into());
    assert_eq!(batch.as_array().unwrap().len(), 20);
    assert_eq!(batch[0]["result"].as_str().unwrap().len(), 5_000_002);
    assert_eq!(batch[19]["error"]["code"], super::LIMIT_EXCEEDED);
    let len = batch.to_string().len();
    assert!(len < 20_000_000, "the answer has {len} bytes");

    let block = json!({ "stateOverrides": changes, "calls": vec![call; 20] });
    let many = json!({
        "id": 1, "method": "eth_simulateV1", "params": [{ "blockStateCalls": [block] }],
    });
    let len = asked(&many).to_string().len();
    assert!(len < 20_000_000, "the answer has {len} bytes");
}

/// The budget is only looked at between two requests, so one must not take too long.
#[test]
fn one_request_cannot_simulate_for_long() {
    let (server, _) = public();
    let to = format!("0x{}", "11".repeat(20));
    let simulate = |code: &str, blocks: usize, calls: usize| {
        let block = json!({
            "stateOverrides": { &to: { "code": code } },
            "calls": vec![json!({ "to": to }); calls],
        });
        let params = json!([{ "blockStateCalls": vec![block; blocks] }, "latest"]);
        methods::call(
            &server.node,
            &server.filters.of(LOCAL),
            "eth_simulateV1",
            &params,
        )
    };
    // Code that jumps back to its start until its gas is used up
    for (blocks, calls) in [(1, 100), (16, 1)] {
        let error = simulate("0x5b5f56", blocks, calls).unwrap_err();
        assert_eq!(error.code, super::LIMIT_EXCEEDED);
    }
    assert!(simulate("0x5b5f56", 1, 2).is_ok());
    assert!(simulate("0x00", 2, 50).is_ok());
}

/// Answers wait in the memory of the node until visitors have taken them.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_leaves_answers_unread_gets_no_more() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
    };
    let (server, guard) = public();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(super::serve(server, listener));
    let to = address(Address::from_bytes([0x11; 20]));
    let changes = json!({ to.as_str().unwrap(): { "code": TALKATIVE } });
    let call =
        json!({ "id": 1, "method": "eth_call", "params": [{ "to": to }, "latest", changes] });
    let call = call.to_string();
    let request = format!(
        "POST / HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n\
         content-length: {}\r\n\r\n{call}",
        call.len()
    );
    let ask = async || {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        stream
    };
    let read = async |mut stream: TcpStream| {
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        answer
    };
    let answer = read(ask().await).await;
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(head.contains(&format!("content-length: {}", body.len())));
    assert!(!head.contains("transfer-encoding"), "{head}");
    assert!(body.len() > 5_000_000);

    // All of it counted until it was sent, and not any longer
    let visitor = [127, 0, 0, 1].into();
    let others = guard.unsent.take_many(visitor, super::MAX_UNSENT_EACH);
    assert!(others.is_some());
    let refused = read(ask().await).await;
    assert!(refused.starts_with("HTTP/1.1 429"), "{refused}");
    assert!(refused.contains("read the other answers first"));
    drop(others);
    let unread = ask().await;
    tokio::time::timeout(std::time::Duration::from_secs(20), async {
        while guard
            .unsent
            .take_many(visitor, super::MAX_UNSENT_EACH)
            .is_some()
        {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("an answer that nobody reads does not count");
    drop(unread);
}

#[test]
fn a_trace_that_is_too_long_costs_no_more_than_the_call() {
    let (server, _) = public();
    let to = format!("0x{}", "11".repeat(20));
    let trace = |code: &str| {
        let changes = json!({ &to: { "code": code } });
        let options = json!({ "tracer": "callTracer", "stateOverrides": changes });
        let params = json!([{ "to": to }, "latest", options]);
        let started = std::time::Instant::now();
        let reply = methods::call(
            &server.node,
            &server.filters.of(LOCAL),
            "debug_traceCall",
            &params,
        );
        assert_eq!(reply.unwrap_err().code, super::LIMIT_EXCEEDED, "{code}");
        started.elapsed()
    };
    // Calls an empty address with 1.5 MB of input, again and again
    let took = trace("0x5b5f5f6216e3605f60995afa505f56");
    assert!(took.as_secs() < 3, "{took:?}");
    // Logs without topics and data
    trace("0x5b5f5fa05f5fa05f5fa05f5fa05f56");
}

/// Otherwise one visitor could use up the budget of everybody else.
#[test]
fn nobody_pays_for_the_slow_requests_of_others() {
    let (server, guard) = public();
    let visitor = [10, 0, 0, 1].into();
    let (slow, other) = (server.node.clone(), server.node.clone());
    let (started, ready) = std::sync::mpsc::channel();
    let busy = std::thread::spawn(move || {
        let _turn = slow.one_at_a_time();
        let _node = slow.lock();
        started.send(()).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(4));
    });
    ready.recv().unwrap();
    let mut pay = super::Guard::payer(Some(&guard), visitor);
    pay().unwrap();
    drop(other.one_at_a_time());
    drop(other.lock());
    pay().unwrap();
    busy.join().unwrap();
}

#[test]
fn filters_keep_only_what_they_need() {
    let node = node();
    let filters = Filters::default();
    let filters = filters.of(LOCAL);
    let ask = |method: &str, params: Value| {
        let params = super::params::Params(&params);
        match method {
            "eth_getFilterLogs" => filters.logs(&params),
            _ => filters.call(&node, method, &params).unwrap(),
        }
        .unwrap_or_else(|error| panic!("{method}: {}", error.message))
    };
    let long = "0".repeat(100_000);
    let filter = json!({
        "fromBlock": "0x1",
        "toBlock": long,
        "address": address(KISI_SCHEDULER),
        "topics": [null],
        "note": long,
    });
    let id = ask("eth_newFilter", json!([filter]));
    let kept = ask("eth_getFilterLogs", json!([id]));
    let expected = json!({
        "fromBlock": "0x1", "address": address(KISI_SCHEDULER), "topics": [null],
    });
    assert_eq!(kept, expected);
}

#[test]
fn nobody_can_take_all_filters() {
    let node = node();
    let filters = Filters::default();
    let add = |visitor: [u8; 4]| {
        let filters = filters.of(visitor.into());
        filters.call(
            &node,
            "eth_newBlockFilter",
            &super::params::Params(&json!([])),
        )
    };
    for _ in 0..50 {
        assert!(add([10, 0, 0, 1]).unwrap().is_ok());
    }
    assert!(add([10, 0, 0, 1]).unwrap().is_err());
    assert!(add([10, 0, 0, 2]).unwrap().is_ok());
}

/// While a client was away, there can be many new blocks. Nothing else can happen while the
/// node looks through them.
#[test]
fn many_new_blocks_are_told_in_parts() {
    let mut node = node();
    let mut watch = Watch::new(&node, Topic::Blocks).unwrap();
    for slot in 1..=250 {
        send(&mut node, Address::from_bytes([5; 20]), "0.001", vec![]);
        node.tick(slot, true).unwrap();
    }
    assert_eq!(node.tip().height, 250);
    let mut counts = Vec::new();
    while watch.is_behind(&node) {
        counts.push(watch.news(&node, true).unwrap().len());
    }
    assert_eq!(counts, [100, 100, 50]);
}

/// A page cannot read the answer, but it could use up the time of the node.
#[tokio::test(flavor = "multi_thread")]
async fn websites_cannot_ask_the_node_on_the_same_machine() {
    let server = super::Server {
        node: SharedNode::new(node()),
        guard: None,
        filters: std::sync::Arc::default(),
    };
    let status = async |origin: Option<&str>| {
        let mut headers = axum::http::HeaderMap::new();
        if let Some(origin) = origin {
            headers.insert("origin", origin.parse().unwrap());
        }
        let body = json!({ "id": 1, "method": "eth_chainId" }).to_string();
        let state = axum::extract::State(server.clone());
        super::answer_local(state, headers, body.into())
            .await
            .status()
    };
    assert_eq!(status(None).await, 200);
    assert_eq!(status(Some("chrome-extension://abc")).await, 200);
    for website in ["https://example.com", "http://localhost:5173", "null"] {
        assert_eq!(status(Some(website)).await, 403, "{website}");
    }
}

/// Repeatable numbers below a limit.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> usize {
        self.0 += 1;
        let hash = keccak(&self.0.to_le_bytes());
        (u64::from_le_bytes(*hash.first_chunk().unwrap()) % sides) as usize
    }

    /// Puts something strange into one place of a request.
    fn spoil(&mut self, value: &mut Value) {
        let inside = match value {
            Value::Array(list) => list.len(),
            Value::Object(parts) => parts.len(),
            _ => 0,
        };
        if inside > 0 && self.roll(4) > 0 {
            let place = self.roll(inside as u64);
            let part = match value {
                Value::Array(list) => list.get_mut(place),
                Value::Object(parts) => parts.values_mut().nth(place),
                _ => None,
            };
            return self.spoil(part.unwrap());
        }
        let strange = [
            json!(null),
            json!(true),
            json!(-1),
            json!(1.5),
            json!(u64::MAX),
            json!(""),
            json!("0x"),
            json!("0x0"),
            json!("0x1"),
            json!("0xf"),
            json!("0xffffffffffffffff"),
            json!("0x8000000000000000"),
            json!(format!("0x{}", "f".repeat(32))),
            json!(format!("0x{}", "f".repeat(40))),
            json!(format!("0x{}", "f".repeat(64))),
            json!(format!("0x1{}", "0".repeat(64))),
            json!("0xé"),
            json!("latest"),
            json!("earliest"),
            json!("pending"),
            json!([]),
            json!({}),
            json!([[], [null]]),
            json!([{}, {}]),
            json!({ "blockHash": format!("0x{}", "1".repeat(64)) }),
            json!(address(KISI_SCHEDULER)),
        ];
        *value = strange[self.roll(strange.len() as u64)].clone();
    }
}

/// Requests that work, for every method that reads something.
fn examples(hash: &[u8; 32], block: &[u8; 32], known: &Value) -> Vec<(&'static str, Value)> {
    let (hash, block) = (bytes(hash), bytes(block));
    let me = address(account().address());
    let call = json!({
        "from": me, "to": address(KISI_SCHEDULER), "value": "0x1", "gas": "0x186a0",
        "data": "0x01020304", "gasPrice": "0x174876e800",
    });
    let batch = json!({ "from": me, "calls": [
        { "to": me, "value": "0x1", "data": "0x" },
        { "to": address(KISI_SCHEDULER), "data": "0x01" },
    ]});
    let accounts = json!({ me.as_str().unwrap(): {
        "balance": "0xffffffffffffffffff", "nonce": "0x5", "code": "0x5ff3",
        "stateDiff": { bytes(&word(1)).as_str().unwrap(): bytes(&word(2)) },
    }});
    let changed = json!({ "number": "0x64", "time": "0xffffffff", "baseFeePerGas": "0x1" });
    let filter = json!({
        "fromBlock": "0x0", "toBlock": "latest", "address": [address(KISI_SCHEDULER)],
        "topics": [null, [bytes(&keccak(RAN.as_bytes()))]],
    });
    let tracer = json!({ "tracer": "callTracer", "tracerConfig": { "withLog": true } });
    let simulated = json!({
        "blockStateCalls": [
            { "blockOverrides": changed, "stateOverrides": accounts, "calls": [call, call] },
            { "calls": [batch] },
        ],
        "traceTransfers": true,
    });
    vec![
        ("web3_sha3", json!(["0x01"])),
        ("eth_call", json!([call, "latest", accounts, changed])),
        ("eth_call", json!([batch, { "blockHash": block }])),
        ("eth_estimateGas", json!([call])),
        ("eth_createAccessList", json!([call, "latest"])),
        ("eth_simulateV1", json!([simulated, "latest"])),
        ("eth_getLogs", json!([filter])),
        ("eth_getLogs", json!([{ "blockHash": block }])),
        ("eth_newFilter", json!([filter])),
        ("eth_getFilterLogs", json!([known])),
        ("eth_getFilterChanges", json!([known])),
        ("eth_uninstallFilter", json!([known])),
        ("eth_feeHistory", json!(["0x5", "latest", [10, 50, 90]])),
        ("eth_syncing", json!([])),
        ("eth_gasPrice", json!([])),
        ("eth_maxPriorityFeePerGas", json!([])),
        ("eth_getBalance", json!([me, "latest"])),
        ("eth_getTransactionCount", json!([me, "pending"])),
        ("eth_getCode", json!([address(KISI_SCHEDULER), "latest"])),
        (
            "eth_getStorageAt",
            json!([address(KISI_SCHEDULER), "0x0", "latest"]),
        ),
        ("txpool_status", json!([])),
        ("kisi_prepareTransaction", json!([batch])),
        ("kisi_getValidators", json!([])),
        ("kisi_getSessions", json!([me])),
        ("kisi_getRandomness", json!(["latest"])),
        ("kisi_getAutomaticCalls", json!(["0x2"])),
        ("kisi_getStaker", json!([me])),
        ("kisi_getCheckpoint", json!([])),
        ("kisi_getBlock", json!(["0x1"])),
        ("eth_getBlockByNumber", json!(["latest", true])),
        ("eth_getBlockByHash", json!([block, false])),
        ("eth_getBlockTransactionCountByNumber", json!(["0x1"])),
        ("eth_getBlockReceipts", json!(["0x1"])),
        (
            "eth_getTransactionByBlockNumberAndIndex",
            json!(["0x1", "0x0"]),
        ),
        (
            "eth_getTransactionByBlockHashAndIndex",
            json!([block, "0x0"]),
        ),
        ("eth_getTransactionByHash", json!([hash])),
        ("eth_getTransactionBySenderAndNonce", json!([me, "0x0"])),
        ("eth_getTransactionReceipt", json!([hash])),
        ("debug_traceCall", json!([call, "latest", tracer])),
        ("debug_traceTransaction", json!([hash, tracer])),
        ("debug_traceBlockByNumber", json!(["0x1", tracer])),
        ("debug_traceBlockByHash", json!([block, tracer])),
        ("kisi_sendTransaction", json!(["0x01020304"])),
    ]
}

/// Whatever strangers send, they get an answer or are told what is wrong with it. An
/// internal error would be a panic or a mistake of ours.
#[test]
fn nonsense_never_reaches_further_than_its_answer() {
    const ROUNDS: u64 = 150;
    let mut node = node();
    let hash = schedule(&mut node, 3);
    node.tick(1, true).unwrap();
    node.tick(3, true).unwrap();
    let block = node.store().header(1).unwrap().unwrap().id();
    let filters = Filters::default();
    let filters = filters.of(LOCAL);
    let shared = SharedNode::new(node);
    let known = methods::call(&shared, &filters, "eth_newFilter", &json!([{}])).unwrap();
    let mut dice = Dice(0);
    let (mut answered, mut refused) = (0, 0);
    for (method, example) in examples(&hash, &block, &known) {
        let fine = methods::call(&shared, &filters, method, &example);
        if let Err(error) = fine {
            let expected = ["kisi_sendTransaction", "eth_call", "eth_estimateGas"];
            let is_expected = expected.contains(&method) || error.code == super::REVERTED;
            assert!(is_expected, "{method}: {} {}", error.code, error.message);
        }
        for _ in 0..ROUNDS {
            let mut params = example.clone();
            for _ in 0..1 + dice.roll(3) {
                dice.spoil(&mut params);
            }
            match methods::call(&shared, &filters, method, &params) {
                Ok(_) => answered += 1,
                Err(error) => {
                    let code = error.code;
                    assert_ne!(code, super::INTERNAL_ERROR, "{method} {params}");
                    refused += 1;
                }
            }
        }
    }
    // Or the examples would be too far away from what works
    assert!(answered > 1_000 && refused > 1_000, "{answered}, {refused}");
}

/// A transaction that somebody has damaged is refused, and changes nothing.
#[test]
fn damaged_transactions_are_refused() {
    let mut node = node();
    let to = Address::from_bytes([5; 20]);
    let id = send(&mut node, to, "1", vec![]);
    let whole = borsh::to_vec(&node.waiting_transaction(&id).unwrap()).unwrap();
    let shared = SharedNode::new(self::node());
    let filters = Filters::default();
    let filters = filters.of(LOCAL);
    let ask = |raw: &[u8]| {
        methods::call(
            &shared,
            &filters,
            "kisi_sendTransaction",
            &json!([bytes(raw)]),
        )
    };
    let mut dice = Dice(1);
    for _ in 0..400 {
        let mut raw = whole.clone();
        match dice.roll(3) {
            0 => raw.truncate(dice.roll(whole.len() as u64)),
            1 => raw.push(0),
            _ => raw[dice.roll(whole.len() as u64)] ^= 1 << dice.roll(8),
        }
        let error = ask(&raw).unwrap_err();
        assert_ne!(error.code, super::INTERNAL_ERROR);
    }
    assert_eq!(ask(&whole).unwrap(), bytes(&id));
}

/// Puts code at a new address.
fn deploy(node: &mut Node, slot: u64, code: &[u8]) -> Address {
    let account = account();
    let nonce = node.pending(account.address()).unwrap().next_nonce;
    let body = TransactionBody {
        chain_id: 5_494,
        nonce,
        sender: account.address(),
        gas_limit: 8_000_000,
        max_fee_per_gas: Amount::from_units(100_000_000_000),
        max_tip_per_gas: Amount::ZERO,
        action: Action::Create {
            value: Amount::ZERO,
            init_code: says(code),
        },
    };
    let id = node
        .submit(account.sign(body, nonce == 0, &[0; 32]))
        .unwrap();
    node.tick(slot, true).unwrap();
    let block = node.store().block(node.tip().height).unwrap().unwrap();
    assert_eq!(block.transactions.last().unwrap().body.id(), id);
    let outcome = node.outcomes(&block).unwrap().pop().unwrap();
    outcome.created.unwrap()
}

/// Returns `answer` whenever it is called.
fn says(answer: &[u8]) -> Vec<u8> {
    let len = (answer.len() as u16).to_be_bytes();
    let mut code = vec![0x61, len[0], len[1], 0x80, 0x60, 10, 0x5f, 0x39, 0x5f, 0xf3];
    code.extend(answer);
    code
}

/// Wallets show the names of tokens, and anybody can choose those.
#[test]
fn hostile_tokens_stay_short_and_harmless() {
    let mut node = node();
    let text = |offset: u64, len: u64, text: &[u8]| {
        let mut answer = word(offset).to_vec();
        answer.resize(offset as usize, 0);
        answer.extend(word(len));
        answer.extend(text);
        answer
    };
    let mut slot = 0;
    let mut read = |code: &[u8]| {
        slot += 1;
        let token = deploy(&mut node, slot, code);
        (node.token(token).unwrap().0, token, node.tip().height)
    };
    // The first word of the same answer also counts as the decimals
    let (token, ..) = read(&says(&text(32, 4, b"KOPI")));
    let token = token.unwrap();
    assert_eq!((token.symbol.as_str(), token.decimals), ("KOPI", 32));

    let long = [b"\x1b[2J\n".as_slice(), &[b'x'; 200]].concat();
    for claimed in [long.len() as u64, u64::MAX, u64::from(u32::MAX)] {
        let token = read(&says(&text(32, claimed, &long))).0.unwrap();
        assert_eq!(token.symbol, "[2Jxxxxxxxxx");
        assert_eq!(token.name.len(), 40);
        assert!(!token.name.contains(char::is_control));
    }
    // Turns the direction around, and takes no room
    let hidden = "K\u{200b}IS\u{202e}I\u{2066}".as_bytes();
    let token = read(&says(&text(32, hidden.len() as u64, hidden)));
    assert_eq!(token.0.unwrap().symbol, "KISI");
    let nothing = [
        says(&[]),
        says(&text(32, 0, b"")),
        says(&text(32, 3, b"\n\n\n")),
        // More than 255 decimals
        says(&text(320, 4, b"KOPI")),
        // The text starts outside of the answer
        says(&word(1 << 40)),
        says(&[0xff; 64]),
        // An endless loop, and a refusal
        vec![0x5b, 0x5f, 0x56],
        vec![0x5f, 0x5f, 0xfd],
    ];
    for code in nothing {
        assert_eq!(read(&code).0, None, "{code:02x?}");
    }
    assert_eq!(node.token(Address::from_bytes([9; 20])).unwrap().0, None);
    // Whoever reads many of them learns what it has cost
    let endless = deploy(&mut node, 99, &[0x5b, 0x5f, 0x56]);
    let (_, gas) = node.token(endless).unwrap();
    assert!((400_000..=TOKEN_GAS).contains(&gas), "{gas}");
}

/// What `debug_traceCall` shows of a contract that creates another one and destroys itself.
#[test]
fn traces_show_new_and_destroyed_contracts() {
    let mut node = node();
    // CREATE with 1 unit and no code, then SELFDESTRUCT to address 9
    let code = [0x5f, 0x5f, 0x60, 1, 0xf0, 0x50, 0x60, 9, 0xff];
    let contract = deploy(&mut node, 1, &code);
    let shared = SharedNode::new(node);
    let ask = |config: Value| {
        let call = json!({
            "from": address(account().address()), "to": address(contract), "value": "0x3",
        });
        let config = json!({ "tracer": "callTracer", "tracerConfig": config });
        let params = json!([call, "latest", config]);
        methods::call(
            &shared,
            &Filters::default().of(LOCAL),
            "debug_traceCall",
            &params,
        )
        .unwrap()
    };
    let trace = ask(json!({}));
    assert_eq!(trace["type"], "CALL");
    let [created, destroyed] = trace["calls"].as_array().unwrap().as_slice() else {
        panic!("{trace}");
    };
    assert_eq!(created["type"], "CREATE");
    assert_eq!(created["from"], address(contract));
    assert_eq!(created["value"], "0x1");
    assert_ne!(created["to"], Value::Null);
    assert_eq!(destroyed["type"], "SELFDESTRUCT");
    assert_eq!(
        destroyed["to"],
        address(Address::from_bytes(word(9)[12..].try_into().unwrap()))
    );
    assert_eq!(destroyed["value"], "0x2");
    assert_eq!(ask(json!({ "onlyTopCall": true }))["calls"], Value::Null);
}

/// Sends an action of somebody, and puts it into the next block.
fn act(node: &mut Node, sender: &Account, action: Action) -> Value {
    let pending = node.pending(sender.address()).unwrap();
    let price = u128::from(!action.is_free()) * 100_000_000_000;
    let body = TransactionBody {
        chain_id: 5_494,
        nonce: pending.next_nonce,
        sender: sender.address(),
        gas_limit: 3_000_000,
        max_fee_per_gas: Amount::from_units(price),
        max_tip_per_gas: Amount::ZERO,
        action,
    };
    let mut tx = sender.sign(body, pending.key.is_none(), &[0; 32]);
    if tx.body.action.sponsor().is_some() {
        tx = tx.sign_as_sponsor(&account().into_key(), &[0; 32]).unwrap();
    }
    let id = node.submit(tx).unwrap();
    let slot = node.tip().slot + 1;
    node.tick(slot, true).unwrap();
    let header = node.tip().clone();
    let block = methods::native_block(node, &header).unwrap();
    let shown = block["transactions"].as_array().unwrap().last().unwrap();
    assert_eq!(shown["hash"], bytes(&id));
    assert_eq!(shown["from"], address(sender.address()));
    shown.clone()
}

/// Explorers and wallets only know what `kisi_getBlock` says.
#[test]
fn every_kind_of_transaction_is_described() {
    let other = Account::new(&SeedPhrase::from_entropy(&[0; 32]), 1, 0);
    let (me, friend) = (account().address(), other.address());
    let kisi = |text: &str| text.parse::<Amount>().unwrap();
    let units = |text: &str| json!(format!("{:#x}", kisi(text).units()));
    let mut node = node();
    let mut add = |sender: &Account, action| act(&mut node, sender, action);

    let (to, value, input) = (friend, kisi("50"), vec![]);
    let paid = add(&account(), Action::Call { to, value, input });
    assert_eq!(
        (&paid["kind"], &paid["to"]),
        (&json!("transfer"), &address(friend))
    );
    assert_eq!(
        (&paid["value"], &paid["hasPublicKey"]),
        (&units("50"), &json!(true))
    );

    let amount = kisi("20");
    let register = StakeAction::Register {
        commission: 7,
        amount,
    };
    let shown = add(&account(), Action::Stake(register));
    assert_eq!(shown["kind"], "register");
    assert_eq!(shown["commissionPercent"], 7);
    assert_eq!(
        shown["targets"],
        json!([{ "validator": address(me), "amount": units("20") }])
    );

    let targets = vec![(me, kisi("5"))];
    let delegate = Action::Stake(StakeAction::Delegate { targets });
    let shown = add(&other, delegate.clone());
    assert_eq!(
        (&shown["kind"], &shown["to"]),
        (&json!("delegate"), &address(me))
    );
    assert_eq!(
        shown["targets"],
        json!([{ "validator": address(me), "amount": units("5") }])
    );

    let (validator, amount) = (me, Some(kisi("2")));
    let back = StakeAction::Undelegate { validator, amount };
    let shown = add(&other, Action::Stake(back));
    assert_eq!(
        (&shown["kind"], &shown["returned"]),
        (&json!("undelegate"), &units("2"))
    );

    let step = |to, value| Step {
        to,
        value: kisi(value),
        input: vec![],
    };
    let steps = vec![step(friend, "1"), step(friend, "2")];
    let shown = add(&account(), Action::Batch { steps });
    assert_eq!(
        (&shown["kind"], &shown["value"]),
        (&json!("batch"), &units("3"))
    );
    assert_eq!(shown["to"], address(friend));
    assert_eq!(shown["steps"][1]["value"], units("2"));

    let (sponsor, steps) = (me, vec![step(me, "1")]);
    let shown = add(&other, Action::Sponsored { sponsor, steps });
    assert_eq!(
        (&shown["kind"], &shown["sponsor"]),
        (&json!("sponsored"), &address(me))
    );

    // Tools of Ethereum would count this as a payment to the validator
    let body = TransactionBody {
        chain_id: 5_494,
        nonce: 0,
        sender: friend,
        gas_limit: 21_000,
        max_fee_per_gas: Amount::ZERO,
        max_tip_per_gas: Amount::ZERO,
        action: delegate,
    };
    let seen = views::transaction(&body, None);
    assert_eq!(
        (&seen["to"], &seen["value"]),
        (&address(friend), &json!("0x0"))
    );

    let keys = OneTimeKeys::new([1; 32], friend.as_bytes(), 0);
    let targets = vec![Target {
        contract: KISI_SCHEDULER,
        functions: vec![[1, 2, 3, 4]],
        tokens: None,
    }];
    let open = SessionAction::Open {
        root: keys.root(),
        expires: 1_800_003_600,
        limit: kisi("1"),
        payments: true,
        targets,
    };
    let shown = add(&other, Action::Session(open));
    let opened = &shown["session"]["opens"];
    assert_eq!(shown["kind"], "open_session");
    assert_eq!(opened["limit"], units("1"), "{shown}");
    assert_eq!(opened["targets"][0]["contract"], address(KISI_SCHEDULER));
}

/// Tools give both sides as much money as Ethereum could write down, and then pay.
#[test]
fn imagined_riches_still_fit_together() {
    let shared = SharedNode::new(node());
    shared.lock().tick(1, true).unwrap();
    let riches = json!({ "balance": format!("0x{}", "f".repeat(64)) });
    let (me, other) = (
        address(account().address()),
        address(Address::from_bytes([5; 20])),
    );
    let accounts = json!({ me.as_str().unwrap(): riches, other.as_str().unwrap(): riches });
    let call = json!({ "from": me, "to": other, "value": "0xde0b6b3a7640000" });
    let params = json!([call, "latest", accounts]);
    let answer = methods::call(&shared, &Filters::default().of(LOCAL), "eth_call", &params);
    let message = answer.as_ref().err().map(|error| error.message.clone());
    assert_eq!(message, None);
}

/// A program that makes 10,000 logs without topics and data.
const CHATTY: &[u8] = &[
    0x61, 0x27, 0x10, // 10,000
    0x5b, 0x5f, 0x5f, 0xa0, // LOG0 of nothing
    0x60, 0x01, 0x90, 0x03, // One less
    0x80, 0x60, 0x03, 0x57, // Again, unless none is left
    0x00,
];

/// Puts a program with up to 255 bytes on the chain, and calls it once per block.
fn call_in_blocks(node: &mut Node, code: &[u8], blocks: u64) -> Address {
    let len = code.len() as u8;
    let mut init_code = vec![
        0x60, len, 0x60, 0x0b, 0x5f, 0x39, 0x60, len, 0x5f, 0xf3, 0x00,
    ];
    init_code.extend(code);
    let account = account();
    let action = Action::Create {
        value: Amount::ZERO,
        init_code,
    };
    let body = TransactionBody {
        chain_id: 5_494,
        nonce: 0,
        sender: account.address(),
        gas_limit: 8_000_000,
        max_fee_per_gas: Amount::from_units(100_000_000_000),
        max_tip_per_gas: Amount::ZERO,
        action,
    };
    node.submit(account.sign(body, true, &[0; 32])).unwrap();
    node.tick(1, true).unwrap();
    let outcomes = node.store().outcomes(1).unwrap().unwrap();
    let to = outcomes[0].created.expect("it was created");
    for slot in 2..2 + blocks {
        send(node, to, "0", vec![]);
        node.tick(slot, true).unwrap();
    }
    to
}

#[test]
fn logs_without_content_count_too() {
    let mut node = node();
    let to = call_in_blocks(&mut node, CHATTY, 3);
    let shared = SharedNode::new(node);
    let ask = |last: &str| {
        let filter = json!([{ "fromBlock": "0x2", "toBlock": last, "address": address(to) }]);
        methods::call(
            &shared,
            &Filters::default().of(LOCAL),
            "eth_getLogs",
            &filter,
        )
    };
    let two = ask("0x3").unwrap();
    assert_eq!(two.as_array().unwrap().len(), 20_000);
    let len = two.to_string().len();
    assert!(len < 11_000_000, "the answer has {len} bytes");
    assert_eq!(ask("0x4").unwrap_err().code, super::LIMIT_EXCEEDED);
}

/// What a wallet signs for these tests, as it is sent.
fn signed(nonce: u64, fee: u64) -> (Transaction, Value) {
    let account = account();
    let body = TransactionBody {
        chain_id: 5_494,
        nonce,
        sender: account.address(),
        gas_limit: 8_000_000,
        max_fee_per_gas: Amount::from_units(fee.into()),
        max_tip_per_gas: Amount::ZERO,
        action: Action::Call {
            to: Address::from_bytes([5; 20]),
            value: Amount::ONE_KISI,
            input: Vec::new(),
        },
    };
    let tx = account.sign(body, nonce == 0, &[0; 32]);
    let encoded = json!(bytes(&tx.encode()));
    (tx, encoded)
}

/// Everything that anybody can ask says the same with and without it.
#[test]
fn nobody_hears_of_a_private_transaction() {
    let shared = SharedNode::new(node());
    let filters = Filters::default();
    let filters = filters.of(LOCAL);
    let ask = |method: &str, params: Value| methods::call(&shared, &filters, method, &params);
    let filter = ask("eth_newPendingTransactionFilter", json!([])).unwrap();
    let sender = json!(address(account().address()));
    let (tx, encoded) = signed(0, 100_000_000_000);
    let id = json!(bytes(&tx.body.id()));
    let call = json!({ "from": sender, "to": sender });
    let questions = [
        ("txpool_status", json!([])),
        ("eth_getTransactionByHash", json!([id])),
        ("eth_getTransactionReceipt", json!([id])),
        ("eth_getTransactionBySenderAndNonce", json!([sender, "0x0"])),
        ("eth_getTransactionCount", json!([sender, "pending"])),
        ("kisi_prepareTransaction", json!([call])),
        ("eth_estimateGas", json!([call])),
        ("eth_getFilterChanges", json!([filter])),
    ];
    let answers = || {
        let all = questions.iter().map(|(method, params)| {
            let answer = ask(method, params.clone());
            answer.unwrap_or_else(|error| panic!("{method}: {}", error.message))
        });
        all.collect::<Vec<_>>()
    };
    let before = answers();
    let changes = *shared.changes().borrow();
    let wish = json!([encoded, { "private": true }]);
    assert_eq!(ask("kisi_sendTransaction", wish.clone()).unwrap(), id);
    assert_eq!(answers(), before);
    assert_eq!(*shared.changes().borrow(), changes);
    // Only whoever knows its hash can ask how long it waits
    let waiting = ask("kisi_getPrivateTransaction", json!([id])).unwrap();
    assert_eq!(waiting["hash"], id);
    let other = json!([bytes(&[7; 32])]);
    let unknown = ask("kisi_getPrivateTransaction", other).unwrap();
    assert_eq!(unknown, Value::Null);

    // The block shows it to everybody
    shared.lock().tick(1, true).unwrap();
    let found = ask("eth_getTransactionByHash", json!([id])).unwrap();
    assert_eq!(found["blockNumber"], "0x1");
    let waiting = ask("kisi_getPrivateTransaction", json!([id])).unwrap();
    assert_eq!(waiting, Value::Null);
}

/// The only thing worse than an error would be to send it to everybody.
#[test]
fn a_private_transaction_that_cannot_be_private_is_not_sent_at_all() {
    let filters = Filters::default();
    let filters = filters.of(LOCAL);
    let (_, encoded) = signed(0, 100_000_000_000);
    let refused = |shared: &SharedNode, params: Value| {
        let answer = methods::call(shared, &filters, "kisi_sendTransaction", &params);
        let error = answer.expect_err("must be refused");
        assert!(shared.lock().waiting_ids().is_empty());
        assert_eq!(shared.lock().waiting(), 0);
        error.message
    };
    // A misspelled wish, or one of a later version
    let shared = SharedNode::new(node());
    for wish in [
        json!({ "Private": true }),
        json!({ "private": "true" }),
        json!({ "private": true, "blocks": 3 }),
        json!(true),
    ] {
        let message = refused(&shared, json!([encoded, wish]));
        assert!(message.contains("argument 1"), "{message}");
    }
    let (_, cheap) = signed(0, 1);
    refused(&shared, json!([cheap, { "private": true }]));
    shared.set_network(5, 5, true);
    let message = refused(&shared, json!([encoded, { "private": true }]));
    assert!(message.contains("Nothing was sent"), "{message}");

    // A node that only follows, without anybody to give it to
    let spec = node().spec().clone();
    let shared = SharedNode::new(Node::with_store(spec, Store::in_memory().unwrap()).unwrap());
    shared.set_network(5, 0, false);
    let message = refused(&shared, json!([encoded, { "private": true }]));
    assert!(message.contains("Nothing was sent"), "{message}");
    shared.set_network(5, 1, false);
    let wish = json!([encoded, { "private": true }]);
    methods::call(&shared, &filters, "kisi_sendTransaction", &wish).unwrap();
    assert_eq!(shared.lock().waiting(), 0);

    // Without the wish, everything is as before
    for wish in [json!([encoded, { "private": false }]), json!([encoded])] {
        let shared = SharedNode::new(node());
        methods::call(&shared, &filters, "kisi_sendTransaction", &wish).unwrap();
        assert_eq!(shared.lock().waiting(), 1);
    }
}
