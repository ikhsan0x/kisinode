//! What RPC tells about the calls that blocks make by themselves, see kips/kip-10.md.

use kisi_chain::Storage;
use kisi_core::{
    Action, Address, Amount, ChainSpec, Genesis, KISI_SCHEDULER, Rules, Transaction,
    TransactionBody, Upgrade,
    crypto::SecretKey,
    evm::keccak,
    ledger::{SYSTEM_SENDER, automatic_id},
    wallet::{Account, SeedPhrase},
};
use serde_json::{Value, json};

use super::{
    filters::Filters,
    methods,
    views::{address, bytes},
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
    super::answer(&server, &serde_json::to_vec(body).unwrap(), || Ok(()))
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

#[test]
fn filters_keep_only_what_they_need() {
    let node = node();
    let filters = Filters::default();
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
