//! Contracts from the command line and over JSON-RPC, with the real program.

use std::{collections::BTreeMap, path::Path};

use kisinode::random;
use serde_json::{Value, json};

mod common;
use common::{Running, after, fail, succeed};

const TOKEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../contracts/build/Token.json");
const PROBE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../contracts/build/Probe.json");

/// A network with one validator, where contracts exist from the start.
fn start(dir: &Path) -> (Running, String) {
    let created = succeed(dir, &["wallet", "create", "a.kisi"]);
    let address = after(&created, "Address:").to_owned();
    let init = ["init", "net", "--wallet", "a.kisi", "--slot-seconds", "1"];
    succeed(dir, &init);
    let upgrades = r#"[{"slot": 1, "contracts": true}]"#;
    std::fs::write(dir.join("net/upgrades.json"), upgrades).unwrap();
    let args = ["net", "--wallet", "a.kisi", "--rpc", "127.0.0.1:0"];
    (Running::start_with(dir, &args), address)
}

fn post(url: &str, body: &[u8]) -> (u16, Value) {
    let request = ureq::post(url).config().http_status_as_error(false).build();
    let mut response = request.send(body).unwrap();
    let status = response.status().as_u16();
    (status, response.body_mut().read_json().unwrap())
}

fn ask(url: &str, method: &str, params: Value) -> Value {
    let request = json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params});
    let (_, reply) = post(url, request.to_string().as_bytes());
    assert_eq!(reply["id"], 7);
    reply
}

#[test]
fn deploy_call_and_read_a_token() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let (node, alice) = start(dir);
    let bob = succeed(dir, &["wallet", "create", "b.kisi"]);
    let bob = after(&bob, "Address:").to_owned();
    let run = |args: &[&str]| succeed(dir, &[args, &["--node", &node.url]].concat());
    let refuse = |args: &[&str]| fail(dir, &[args, &["--node", &node.url]].concat());

    let missing = refuse(&["contract", "deploy", "a.kisi", TOKEN, "Kopi"]);
    assert!(missing.contains("3 arguments are needed"), "{missing}");
    let deployed = run(&[
        "contract",
        "deploy",
        "a.kisi",
        TOKEN,
        "Kopi Susu",
        "KOPI",
        "1000",
    ]);
    let token = after(&deployed, "Contract:").to_owned();
    let read = |function: &str, arguments: &[&str]| {
        let args = [&["contract", "read", &token, function], arguments].concat();
        run(&args).trim().to_owned()
    };
    assert_eq!(read("name() returns (string)", &[]), "Kopi Susu");
    let balance = "balanceOf(address) returns (uint256)";
    assert_eq!(read(balance, &[&alice]), "1000");

    let transfer = "transfer(address,uint256)";
    let call = |amount| ["contract", "call", "a.kisi", &token, transfer, &bob, amount];
    run(&call("250"));
    assert_eq!(read(balance, &[&bob]), "250");
    // Refused before anything is paid. The contract gives no text, only a code
    let refused = refuse(&call("9999"));
    let reason = format!(
        "the contract refuses: ERC20InsufficientBalance(sender: {alice}, balance: 750, needed: 9999)"
    );
    assert!(refused.contains(&reason), "{refused}");
    let nothing = refuse(&["contract", "call", "a.kisi", &bob, transfer, &bob, "1"]);
    assert!(nothing.contains("there is no contract"), "{nothing}");

    // A payable function, and a plain transfer to a contract that refuses it
    let deployed = run(&["contract", "deploy", "a.kisi", PROBE]);
    let probe = after(&deployed, "Contract:").to_owned();
    let deposit = ["contract", "call", "a.kisi", &probe, "deposit()", "--value"];
    let refused = refuse(&[&deposit[..], &["2"]].concat());
    assert!(refused.contains("send exactly 1 KISI"), "{refused}");
    run(&[&deposit[..], &["1"]].concat());
    let deposits = "deposits(address) returns (uint256)";
    let read = ["contract", "read", &probe, deposits, &alice];
    assert_eq!(run(&read).trim(), "1000000000000000000");
    let refused = refuse(&["contract", "call", "a.kisi", &probe, "fail(uint256)", "1"]);
    assert!(refused.contains("an error with the code 0x"), "{refused}");
    let refused = refuse(&["wallet", "send", "a.kisi", &probe, "1"]);
    assert!(refused.contains("the contract refuses"), "{refused}");
    run(&["wallet", "send", "a.kisi", &bob, "2.5"]);
    check_native_blocks(&node.rpc);
}

/// An explorer only reads these blocks. It has to end up with the same balances as the
/// node, and all of them together are the coins that exist.
fn check_native_blocks(url: &str) {
    let number = |value: &Value| {
        let digits = value.as_str().unwrap().trim_start_matches("0x");
        u128::from_str_radix(digits, 16).unwrap()
    };
    let height = number(&ask(url, "eth_blockNumber", json!([]))["result"]);
    let (mut balances, mut kinds) = (BTreeMap::new(), Vec::new());
    for height in 0..=height {
        let tag = format!("{height:#x}");
        let block = &ask(url, "kisi_getBlock", json!([tag]))["result"];
        let ethereum = &ask(url, "eth_getBlockByNumber", json!([tag, false]))["result"];
        assert_eq!(block["hash"], ethereum["hash"]);
        assert_eq!(block["size"], ethereum["size"]);
        assert_eq!(block["hasSigners"], height > 0);
        for account in block["accounts"].as_array().unwrap() {
            let address = account["address"].as_str().unwrap().to_owned();
            balances.insert(address, number(&account["balance"]));
        }
        for tx in block["transactions"].as_array().unwrap() {
            kinds.push(tx["kind"].as_str().unwrap().to_owned());
            let receipt = &ask(url, "eth_getTransactionReceipt", json!([tx["hash"]]))["result"];
            assert_eq!(tx["gasUsed"], receipt["gasUsed"]);
            assert_eq!(tx["created"], receipt["contractAddress"]);
            let logs = |value: &Value| value["logs"].as_array().unwrap().len();
            assert_eq!(logs(tx), logs(receipt));
            let parts = number(&tx["gasStart"]) + number(&tx["gasSize"]);
            assert!(parts <= number(&tx["gasUsed"]));
        }
    }
    assert_eq!(kinds, ["create", "call", "create", "call", "transfer"]);
    for (address, balance) in &balances {
        let real = &ask(url, "eth_getBalance", json!([address, "latest"]))["result"];
        assert_eq!(number(real), *balance, "{address}");
    }
    let genesis = &ask(url, "kisi_getBlock", json!(["0x0"]))["result"]["accounts"];
    let genesis = genesis.as_array().unwrap().iter();
    let supply: u128 = genesis.map(|account| number(&account["balance"])).sum();
    assert_eq!(balances.values().sum::<u128>(), supply);
    let unknown = ask(url, "kisi_getBlock", json!(["0xffff"]));
    assert_eq!(unknown["result"], Value::Null);
}

#[test]
fn strangers_cannot_harm_the_node() {
    let dir = tempfile::tempdir().unwrap();
    let (node, alice) = start(dir.path());
    let url = &node.rpc;
    assert_eq!(ask(url, "eth_chainId", json!([]))["result"], "0x1562");

    // The old kind of signature, with an explanation
    let refused = ask(url, "eth_sendRawTransaction", json!(["0x02f8"]));
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(message.contains("quantum"), "{message}");
    // ethers looks for these words, and then tries another way
    let unknown = ask(url, "eth_newThing", json!([{}]));
    assert_eq!(unknown["error"]["code"], -32_601);
    let message = unknown["error"]["message"].as_str().unwrap();
    assert!(message.contains("does not exist"));

    // Nonsense in every place
    let values = [
        json!(null),
        json!([]),
        json!({}),
        json!(""),
        json!("0x"),
        json!("0xzz"),
        json!("0x+1"),
        json!("latest"),
        json!(-1),
        json!(1e300),
        json!("0xffffffffffffffffffffffffffffffffffffffffffff"),
        json!("0xffffffffffffffff"),
        json!(format!("0x{}", "f".repeat(64))),
        json!(alice),
        json!({"blockHash": 5}),
        json!({"to": alice, "value": "0xffffffffffffffffffffffffffffffff"}),
        json!({"to": alice, "gas": "0x1"}),
        json!({"input": "0x5b600056"}),
        json!({"input": format!("0x{}", "00".repeat(60_000))}),
        json!({"fromBlock": "0x5", "toBlock": "0x1"}),
        json!({"fromBlock": "0x0", "toBlock": "0xffffffffffffffff", "topics": [[], null]}),
        json!({"topics": "0x"}),
        json!({"blockStateCalls": [{"calls": [{}, {"to": alice, "value": "0x1"}]}, {}]}),
        json!({"tracer": "callTracer", "tracerConfig": {"onlyTopCall": 5}}),
        json!({ alice.clone(): {"code": "0x5b600056", "balance": "0x7", "state": {"0x0": "0x1"}} }),
        json!({"number": "0xffffffffffffffff", "time": "0xffffffffffffffff"}),
    ];
    let methods = [
        "eth_getBalance",
        "eth_getTransactionCount",
        "eth_getCode",
        "eth_getStorageAt",
        "eth_call",
        "eth_estimateGas",
        "eth_feeHistory",
        "eth_getBlockByNumber",
        "eth_getBlockByHash",
        "eth_getBlockReceipts",
        "eth_getBlockTransactionCountByNumber",
        "eth_getTransactionByHash",
        "eth_getTransactionByBlockNumberAndIndex",
        "eth_getTransactionReceipt",
        "eth_getLogs",
        "eth_newFilter",
        "eth_newBlockFilter",
        "eth_getFilterChanges",
        "eth_getFilterLogs",
        "eth_uninstallFilter",
        "eth_subscribe",
        "eth_createAccessList",
        "eth_simulateV1",
        "eth_getTransactionBySenderAndNonce",
        "eth_getProof",
        "debug_traceCall",
        "debug_traceTransaction",
        "debug_traceBlockByNumber",
        "web3_sha3",
        "txpool_status",
        "kisi_getSessions",
        "kisi_getRandomness",
        "kisi_getRules",
        "kisi_prepareTransaction",
        "kisi_sendTransaction",
    ];
    let local = format!("{}/rpc", node.url);
    for method in methods {
        for value in &values {
            for params in [
                value.clone(),
                json!([value]),
                json!([value, value]),
                json!([alice, value]),
                json!([value, value, value]),
            ] {
                let reply = ask(&local, method, params.clone());
                let code = &reply["error"]["code"];
                assert_ne!(code, -32_603, "{method} {params}: {reply}");
            }
        }
    }
    for body in [&b""[..], b"{", b"[]", b"5", b"[1, 2]", b"\xff"] {
        let (_, reply) = post(url, body);
        assert!(reply.get("error").or(reply[0].get("error")).is_some());
    }
    let batch = vec![json!({"method": "eth_chainId"}); 101];
    let (_, reply) = post(url, json!(batch).to_string().as_bytes());
    assert_eq!(reply["error"]["code"], -32_600);
    let garbage: [u8; 400] = random();
    post(url, &garbage);
    assert_eq!(node.status().height, 0);

    // Somebody who asks without a pause has to wait, but the node itself does not
    let endless = json!({
        "method": "eth_call",
        "params": [{"input": "0x5b600056"}],
    });
    let batch = json!(vec![endless; 100]).to_string();
    let mut limited = false;
    for _ in 0..200 {
        let (status, reply) = post(url, batch.as_bytes());
        let last = reply.as_array().and_then(|replies| replies.last());
        let last = last.unwrap_or(&reply);
        limited = status == 429 || last["error"]["code"] == -32_005;
        if limited {
            break;
        }
    }
    assert!(limited, "the limit never applied");
    assert_eq!(ask(&local, "eth_chainId", json!([]))["result"], "0x1562");
}
