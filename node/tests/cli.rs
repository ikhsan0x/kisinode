//! Runs the real program, the way a user does.

use std::{io::Read, net::TcpListener, process::Stdio, time::Duration};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

mod common;
use common::{Running, after, fail, kisinode, succeed, wait_until};

#[test]
fn send_money_and_survive_crashes() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let created = succeed(dir, &["wallet", "create", "a.kisi"]);
    assert_eq!(created.matches(". ").count(), 24, "{created}");
    let bob = succeed(dir, &["wallet", "create", "b.kisi"]);
    let bob = after(&bob, "Address:").to_owned();
    succeed(
        dir,
        &["init", "net", "--wallet", "a.kisi", "--slot-seconds", "1"],
    );

    // Every round kills the node right after the transaction was confirmed
    for round in 1..=3 {
        let node = Running::start(dir);
        let sent = succeed(
            dir,
            &[
                "wallet", "send", "a.kisi", &bob, "1.25", "--node", &node.url,
            ],
        );
        assert!(sent.contains(&format!("in block {round}")), "{sent}");
    }

    let node = Running::start(dir);
    let show = |wallet| succeed(dir, &["wallet", "show", wallet, "--node", &node.url]);
    assert_eq!(after(&show("b.kisi"), "Balance:"), "3.75 KISI");
    let alice: f64 = after(&show("a.kisi"), "Balance:")
        .trim_end_matches(" KISI")
        .parse()
        .unwrap();
    // Alice is also the validator, so only the community share of the fees is gone
    assert!(alice < 999_996.25 && alice > 999_996.24, "{alice}");

    let send = |to: &str, amount: &str| {
        fail(
            dir,
            &["wallet", "send", "b.kisi", to, amount, "--node", &node.url],
        )
    };
    assert!(send(&bob, "3.75").contains("The balance does not cover"));
    assert!(send(&bob, "1,5").contains("with a point"));
    assert!(send(&bob[..30], "1").contains("mistyped"));
}

/// Validator - relay - reader, each a process of its own. The reader only knows
/// the relay.
#[test]
fn three_nodes_stay_in_sync() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    succeed(dir, &["wallet", "create", "a.kisi"]);
    let bob = succeed(dir, &["wallet", "create", "b.kisi"]);
    let bob = after(&bob, "Address:").to_owned();
    succeed(
        dir,
        &["init", "net", "--wallet", "a.kisi", "--slot-seconds", "1"],
    );
    for name in ["relay", "reader"] {
        std::fs::create_dir(dir.join(name)).unwrap();
        let copy = dir.join(name).join("genesis.json");
        std::fs::copy(dir.join("net/genesis.json"), copy).unwrap();
    }
    let any = "127.0.0.1:0";
    let validator = Running::start_with(dir, &["net", "--wallet", "a.kisi", "--p2p", any]);
    let send = |node: &Running| {
        succeed(
            dir,
            &["wallet", "send", "a.kisi", &bob, "1", "--node", &node.url],
        )
    };
    send(&validator);

    let relay = Running::start_with(dir, &["relay", "--p2p", any, "--peer", &validator.p2p]);
    let reader = Running::start_with(dir, &["reader", "--peer", &relay.p2p]);
    let agree = |a: &Running, b: &Running| a.status().block == b.status().block;
    wait_until("the reader catches up", || agree(&reader, &validator));
    assert_eq!(reader.status().peers, 1);
    assert_eq!(relay.status().peers, 2);

    // Sent at the far end, included by the validator, and confirmed back there
    assert!(send(&reader).contains("in block 2"));
    assert_eq!(validator.status().height, 2);

    // The relay crashes, and the chain moves on without the reader
    let address = relay.p2p.trim_start_matches("ws://").to_owned();
    drop(relay);
    send(&validator);
    assert_eq!(reader.status().height, 2);
    let args = ["relay", "--p2p", &address, "--peer", &validator.p2p];
    let relay = Running::start_with(dir, &args);
    wait_until("the reader reconnects", || agree(&reader, &validator));
    assert_eq!(relay.status().height, 3);

    // A node of another network is refused
    succeed(dir, &["init", "other", "--wallet", "b.kisi"]);
    let stranger = Running::start_with(dir, &["other", "--peer", &validator.p2p]);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(stranger.status().peers, 0);
}

/// Four validators as separate programs, one of which is killed and comes back.
#[test]
fn four_validators_go_on_without_one() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let names = ["v0", "v1", "v2", "v3"];
    let mut init = vec!["init", "v0", "--slot-seconds", "1", "--wallet", "v0.kisi"];
    let mut keys = Vec::new();
    for name in names {
        let wallet = format!("{name}.kisi");
        succeed(dir, &["wallet", "create", &wallet]);
        keys.push(succeed(dir, &["wallet", "key", &wallet]).trim().to_owned());
    }
    for key in &keys[1..] {
        init.extend(["--validator", key]);
    }
    assert!(succeed(dir, &init).contains("4 validator"));
    for name in &names[1..] {
        std::fs::create_dir(dir.join(name)).unwrap();
        let copy = dir.join(name).join("genesis.json");
        std::fs::copy(dir.join("v0/genesis.json"), copy).unwrap();
    }
    // Everyone connects to those that were started before
    let start = |name: &str, listen: &str, peers: &[String]| {
        let wallet = format!("{name}.kisi");
        let mut args = vec![name, "--wallet", &wallet, "--p2p", listen];
        for peer in peers {
            args.extend(["--peer", peer]);
        }
        Running::start_with(dir, &args)
    };
    let (mut running, mut addresses) = (Vec::new(), Vec::new());
    for name in names {
        let node = start(name, "127.0.0.1:0", &addresses);
        addresses.push(node.p2p.clone());
        running.push(node);
    }
    let bob = succeed(dir, &["wallet", "create", "bob.kisi"]);
    let bob = after(&bob, "Address:").to_owned();
    let send = |node: &Running| {
        let send = ["wallet", "send", "v0.kisi", &bob, "1", "--node", &node.url];
        succeed(dir, &send)
    };
    wait_until("connected", || {
        running.iter().all(|n| n.status().peers == 3)
    });
    let status = running[0].status();
    assert_eq!((status.validators, status.is_validator), (4, true));
    assert!(send(&running[1]).contains("in block 1"));

    drop(running.pop());
    (2..=4).for_each(|height| {
        assert!(send(&running[1]).contains(&format!("in block {height}")));
    });
    let address = addresses[3].trim_start_matches("ws://");
    running.push(start("v3", address, &addresses[..3]));
    let last = |n: usize| running[n].status().block;
    wait_until("the last one catches up", || last(3) == last(0));

    // Another one goes, so the one that came back has to help
    running.remove(1);
    assert!(send(&running[0]).contains("in block 5"));
}

/// The whole way of a validator, with nothing but the commands from the guide.
#[test]
fn stake_makes_validators() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let names = ["v0", "v1", "v2", "v3"];
    let mut keys = Vec::new();
    let mut addresses = Vec::new();
    for name in ["v0", "v1", "v2", "v3", "v4"] {
        let wallet = format!("{name}.kisi");
        let created = succeed(dir, &["wallet", "create", &wallet]);
        addresses.push(after(&created, "Address:").to_owned());
        keys.push(succeed(dir, &["wallet", "key", &wallet]).trim().to_owned());
    }
    let mut init = vec!["init", "v0", "--slot-seconds", "1", "--wallet", "v0.kisi"];
    for key in &keys[1..4] {
        init.extend(["--validator", key]);
    }
    succeed(dir, &init);
    let upgrades = r#"[{"slot": 2, "staking": {
        "period_slots": 8, "max_validators": 5, "min_stake": "1000",
        "unbonding_periods": 1, "min_total_stake": "100000", "min_validators": 4,
        "faucet": null
    }}]"#;
    let genesis = std::fs::read(dir.join("v0/genesis.json")).unwrap();
    for name in ["v0", "v1", "v2", "v3", "v4"] {
        std::fs::create_dir_all(dir.join(name)).unwrap();
        std::fs::write(dir.join(name).join("genesis.json"), &genesis).unwrap();
        std::fs::write(dir.join(name).join("upgrades.json"), upgrades).unwrap();
    }
    let (mut running, mut peers): (Vec<Running>, Vec<String>) = (Vec::new(), Vec::new());
    let start = |name: &str, peers: &[String]| {
        let wallet = format!("{name}.kisi");
        let mut args = vec![name, "--wallet", &wallet, "--p2p", "127.0.0.1:0"];
        for peer in peers {
            args.extend(["--peer", peer]);
        }
        Running::start_with(dir, &args)
    };
    for name in names {
        let node = start(name, &peers);
        peers.push(node.p2p.clone());
        running.push(node);
    }
    wait_until("connected", || {
        running.iter().all(|node| node.status().peers == 3)
    });
    let url = running[0].url.clone();
    let stake = |args: &[&str]| succeed(dir, &[&["stake"], args, &["--node", &url]].concat());
    wait_until("the upgrade", || {
        let args = ["wallet", "send", "v0.kisi", &addresses[4], "3000"];
        succeed(dir, &[&args[..], &["--node", &url]].concat());
        let args = ["stake", "show", "--node", &url];
        kisinode(dir, &args).output().unwrap().status.success()
    });
    assert!(stake(&["show"]).contains("when the stake reaches 100000 KISI"));

    let mut delegate = vec!["delegate", "v0.kisi", "400000"];
    delegate.extend(addresses[..4].iter().map(String::as_str));
    assert!(stake(&delegate).contains("100000 KISI to"));
    let active = |count: usize| stake(&["show"]).matches("% of the votes").count() == count;
    let every = Duration::from_millis(300);
    let patiently = |what: &str, done: &dyn Fn() -> bool| {
        let start = std::time::Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(60), "{what}");
            std::thread::sleep(every);
        }
    };
    patiently("the first election", &|| {
        stake(&["show"]).contains("KISI per day")
    });
    assert!(active(4));

    // Somebody else joins, with a share of the rewards for the others
    let refused = |args: &[&str]| fail(dir, &[&["stake"], args, &["--node", &url]].concat());
    assert!(refused(&["register", "v4.kisi", "9999"]).contains("The balance does not cover"));
    let registered = stake(&["register", "v4.kisi", "2000", "--commission", "7"]);
    assert!(registered.contains("Fee for registering: 10 KISI"));
    let fifth = start("v4", &peers);
    patiently("the second election", &|| active(5));
    assert!(stake(&["show"]).contains("commission 7%"));
    wait_until("it votes", || fifth.status().is_validator);

    // Rewards arrive, and money can come back
    let own = || stake(&["show", &addresses[4]]);
    patiently("a reward", &|| {
        let shown = own();
        let amount = after(&shown, "Delegated:").trim_end_matches(" KISI");
        amount.parse::<f64>().unwrap() > 2000.0
    });
    stake(&["withdraw", "v4.kisi", &addresses[4], "--amount", "500"]);
    assert!(own().contains("Withdrawn: "));
    assert!(refused(&["claim", "v4.kisi"]).contains("No withdrawal has finished"));
    patiently("the withdrawal", &|| own().contains("can be claimed now"));
    // The name of this command until December 2026
    stake(&["ambil", "v4.kisi"]);
    assert!(!own().contains("Withdrawn"));
}

#[test]
fn accounts_move_to_a_new_network() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    succeed(dir, &["wallet", "create", "a.kisi"]);
    let bob = succeed(dir, &["wallet", "create", "b.kisi"]);
    let bob = after(&bob, "Address:").to_owned();
    let init = ["init", "net", "--wallet", "a.kisi", "--slot-seconds", "1"];
    succeed(dir, &init);
    let node = Running::start(dir);
    let send = |node: &Running, amount: &str| {
        let send = ["wallet", "send", "a.kisi", &bob, amount];
        succeed(dir, &[&send[..], &["--node", &node.url]].concat())
    };
    send(&node, "2.5");
    send(&node, "1");
    let show = |node: &Running, wallet: &str| {
        let shown = succeed(dir, &["wallet", "show", wallet, "--node", &node.url]);
        after(&shown, "Balance:").to_owned()
    };
    let before = [show(&node, "a.kisi"), show(&node, "b.kisi")];
    assert_eq!(before[1], "3.5 KISI");
    drop(node);

    let state = succeed(dir, &["export", "net"]);
    std::fs::write(dir.join("state.json"), &state).unwrap();
    std::fs::rename(dir.join("net"), dir.join("old")).unwrap();
    succeed(dir, &[&init[..], &["--state", "state.json"]].concat());
    let node = Running::start(dir);
    assert_eq!([show(&node, "a.kisi"), show(&node, "b.kisi")], before);
    // Continues with the third transaction, but the key has to be sent again
    assert!(send(&node, "1").contains("in block 1"));
    assert_eq!(show(&node, "b.kisi"), "4.5 KISI");
    drop(node);
    // Also works for a network that began this way
    let state = succeed(dir, &["export", "net"]);
    assert!(state.contains(": 3\n"), "{state}");
}

/// The node once held its lock while it slept until the next slot.
#[test]
fn the_api_answers_between_two_blocks() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    succeed(dir, &["wallet", "create", "a.kisi"]);
    let slow = ["init", "net", "--wallet", "a.kisi", "--slot-seconds", "60"];
    succeed(dir, &slow);
    let node = Running::start(dir);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .into();
    for _ in 0..3 {
        agent.get(format!("{}/status", node.url)).call().unwrap();
    }
}

#[test]
fn wallets_are_protected() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    succeed(dir, &["wallet", "create", "a.kisi"]);
    let before = std::fs::read(dir.join("a.kisi")).unwrap();
    assert!(fail(dir, &["wallet", "create", "a.kisi"]).contains("exists already"));
    assert_eq!(std::fs::read(dir.join("a.kisi")).unwrap(), before);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = dir.join("a.kisi").metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    let wrong = kisinode(dir, &["init", "net", "--wallet", "a.kisi"])
        .env("KISINODE_PASSWORD", "bukan ini")
        .output()
        .unwrap();
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("the password is wrong"));
    assert!(!dir.join("net").exists());

    let offline = ["wallet", "show", "a.kisi", "--node", "http://127.0.0.1:1"];
    assert!(fail(dir, &offline).contains("cannot reach"));
}

/// Connects as a proxy would for a visitor with this address, says something, and
/// returns whether the node still talks to that visitor afterwards.
async fn visit(url: &str, (header, ip): (&'static str, &str), message: &'static [u8]) -> bool {
    let mut request = url.into_client_request().unwrap();
    request.headers_mut().insert(header, ip.parse().unwrap());
    let Ok((mut socket, _)) = connect_async(request).await else {
        return false;
    };
    // The node introduces itself first
    assert!(matches!(socket.next().await, Some(Ok(Message::Binary(_)))));
    socket.send(Message::Binary(message.into())).await.unwrap();
    let answer = tokio::time::timeout(Duration::from_millis(500), socket.next()).await;
    // Still open if there was nothing to read
    answer.is_err()
}

#[test]
fn a_banned_visitor_does_not_lock_out_others_behind_the_same_proxy() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    succeed(dir, &["wallet", "create", "a.kisi"]);
    succeed(dir, &["init", "net", "--wallet", "a.kisi"]);
    let run = |extra: &[&str]| {
        let args = [&["net", "--p2p", "127.0.0.1:0"], extra].concat();
        Running::start_with(dir, &args)
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();

    for (option, header) in [
        ("--behind-proxy", "X-Real-IP"),
        ("--behind-proxy=X-Client", "X-Client"),
    ] {
        let node = run(&[option]);
        runtime.block_on(async {
            let bad = (header, "203.0.113.7");
            assert!(!visit(&node.p2p, bad, b"garbage").await);
            assert!(!visit(&node.p2p, bad, b"").await, "banned");
            let polite = connect_async(node.p2p.as_str()).await;
            assert!(polite.is_ok(), "others are still welcome");
            assert!(!visit(&node.p2p, (header, "203.0.113.8"), b"garbage").await);
        });
    }

    // Without a proxy, the header counts for nothing. And nobody is banned for the address
    // of this machine, since a proxy that the node was not told about may stand behind it
    let node = run(&[]);
    runtime.block_on(async {
        let bad = ("X-Real-IP", "203.0.113.7");
        assert!(!visit(&node.p2p, bad, b"garbage").await);
        assert!(visit(&node.p2p, bad, b"").await || connect_async(node.p2p.as_str()).await.is_ok());
    });
}

#[test]
fn someone_else_can_hold_the_initial_balance() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    succeed(dir, &["wallet", "create", "a.kisi"]);
    let owner = succeed(dir, &["wallet", "create", "b.kisi"]);
    let owner = after(&owner, "Address:").to_owned();
    let init = |owner| ["init", "net", "--wallet", "a.kisi", "--owner", owner];
    assert!(fail(dir, &init("kisi1wrong")).contains("mistyped"));
    succeed(dir, &init(&owner));

    let node = Running::start(dir);
    let show = |wallet| succeed(dir, &["wallet", "show", wallet, "--node", &node.url]);
    assert_eq!(after(&show("a.kisi"), "Balance:"), "0 KISI");
    assert_eq!(after(&show("b.kisi"), "Balance:"), "1000000 KISI");
}

#[test]
fn encrypts_connections_to_wss_addresses() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    succeed(dir, &["wallet", "create", "a.kisi"]);
    succeed(dir, &["init", "net", "--wallet", "a.kisi"]);
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let _node = Running::start_with(dir, &["net", "--peer", &format!("wss://localhost:{port}")]);

    let (mut socket, _) = server.accept().unwrap();
    let mut start = [0; 6];
    socket.read_exact(&mut start).unwrap();
    // A TLS handshake record that starts with a ClientHello
    assert_eq!((start[0], start[1], start[5]), (22, 3, 1));
}

#[test]
fn the_benchmark_returns_the_coins_even_after_an_interruption() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    succeed(dir, &["wallet", "create", "a.kisi"]);
    let source = succeed(dir, &["wallet", "create", "b.kisi"]);
    let source = after(&source, "Address:").to_owned();
    let init = ["init", "net", "--wallet", "a.kisi", "--slot-seconds", "1"];
    succeed(dir, &[&init[..], &["--owner", &source]].concat());
    std::fs::create_dir(dir.join("pc")).unwrap();
    std::fs::copy(dir.join("net/genesis.json"), dir.join("pc/genesis.json")).unwrap();
    let validator = ["net", "--wallet", "a.kisi", "--p2p", "127.0.0.1:0"];
    let validator = Running::start_with(dir, &validator);
    // As on the computer of a user: it relays, but produces no blocks
    let node = Running::start_with(dir, &["pc", "--peer", &validator.p2p]);
    wait_until("connected", || node.status().peers == 1);

    let bench = ["bench", "--wallet", "b.kisi", "--node", &node.url];
    let run = |extra: &[&str]| succeed(dir, &[&bench[..], extra].concat());
    let balance = || {
        let shown = succeed(dir, &["wallet", "show", "b.kisi", "--node", &node.url]);
        let shown = after(&shown, "Balance:")
            .trim_end_matches(" KISI")
            .to_owned();
        shown.parse::<f64>().unwrap()
    };
    let refuse = |extra: &[&str]| fail(dir, &[&bench[..], extra].concat());
    assert!(refuse(&["--chain-id", "1"]).contains("not 1"));
    assert!(refuse(&["--max-fee", "0"]).contains("--max-fee"));
    let output = run(&["--accounts", "45", "--rounds", "2"]);
    assert!(output.contains("180 transactions"), "{output}");
    assert!(balance() > 999_998.0, "{output}");

    // Stops while the new addresses hold the coins
    let interrupted = [&bench[..], &["--accounts", "10", "--amount", "100"]].concat();
    let mut interrupted = kisinode(dir, &interrupted)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait_until("coins are out", || balance() < 999_100.0);
    interrupted.kill().unwrap();
    interrupted.wait().unwrap();
    run(&["--collect"]);
    assert!(balance() > 999_990.0);
    let refused = fail(dir, &[&bench[..], &["--amount", "50000"]].concat());
    assert!(refused.contains("the balance does not cover"), "{refused}");
}

#[test]
fn joins_the_public_network_without_preparation() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    // Fails before it connects to anybody, because the API address is taken
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap().to_string();
    let join = ["join", "data", "--listen", &address];
    assert!(fail(dir, &join).contains("cannot use the address"));
    let genesis = std::fs::read_to_string(dir.join("data/genesis.json")).unwrap();
    assert!(genesis.contains("\"chain_id\": 5474"));

    succeed(dir, &["wallet", "create", "a.kisi"]);
    succeed(dir, &["init", "other", "--wallet", "a.kisi"]);
    let other = fail(dir, &["join", "other", "--listen", &address]);
    assert!(other.contains("another network"), "{other}");
}

/// A checkpoint of a running node, as `HEIGHT:ID`.
fn checkpoint(node: &Running) -> Option<String> {
    let request =
        json!({ "jsonrpc": "2.0", "id": 1, "method": "kisi_getCheckpoint", "params": [] });
    let mut response = ureq::post(&node.rpc).send_json(request).unwrap();
    let answer: Value = response.body_mut().read_json().unwrap();
    let checkpoint = answer["result"]["checkpoint"].as_str();
    checkpoint.map(str::to_owned)
}

#[test]
fn a_new_server_starts_with_a_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    succeed(dir, &["wallet", "create", "a.kisi"]);
    let bob = succeed(dir, &["wallet", "create", "b.kisi"]);
    let bob = after(&bob, "Address:").to_owned();
    let init = ["init", "net", "--wallet", "a.kisi", "--slot-seconds", "1"];
    succeed(dir, &init);
    // Periods of two seconds, so that there is a snapshot every twelve. There is never
    // enough stake to elect anybody
    let upgrades = json!([{ "slot": 1, "staking": {
        "period_slots": 2, "max_validators": 4, "min_stake": "1", "unbonding_periods": 1_000,
        "min_total_stake": "900000000", "min_validators": 4, "faucet": null,
    }}]);
    std::fs::write(dir.join("net/upgrades.json"), upgrades.to_string()).unwrap();
    for name in ["late", "full", "wrong"] {
        std::fs::create_dir(dir.join(name)).unwrap();
        for file in ["genesis.json", "upgrades.json"] {
            std::fs::copy(dir.join("net").join(file), dir.join(name).join(file)).unwrap();
        }
    }
    let any = "127.0.0.1:0";
    let public = ["--p2p", any, "--rpc", any];
    let validator = [&["net", "--wallet", "a.kisi"][..], &public].concat();
    let validator = Running::start_with(dir, &validator);
    let send = |node: &Running| {
        let args = ["wallet", "send", "a.kisi", &bob, "1", "--node", &node.url];
        succeed(dir, &args)
    };
    assert_eq!(checkpoint(&validator), None);
    let mut found = None;
    wait_until("there is a snapshot", || {
        send(&validator);
        found = checkpoint(&validator);
        found.is_some()
    });
    let found = found.unwrap();
    let height: u64 = found.split_once(':').unwrap().0.parse().unwrap();
    assert!(height > 1, "{found}");
    send(&validator);

    let agree = |a: &Running, b: &Running| a.status().block == b.status().block;
    let join = |name, more: &[&str]| {
        let peer = ["--peer", &validator.p2p, "--checkpoint", &found];
        Running::start_with(dir, &[&[name][..], &public, &peer, more].concat())
    };
    let late = join("late", &["--snapshot"]);
    wait_until("the state arrives", || agree(&late, &validator));
    let ask = |node: &Running, method: &str, params: Value| {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let mut response = ureq::post(&node.rpc).send_json(request).unwrap();
        response.body_mut().read_json::<Value>().unwrap()["result"].clone()
    };
    for (method, params) in [
        ("eth_getBalance", json!([bob, "latest"])),
        (
            "eth_getBlockByNumber",
            json!([format!("0x{:x}", height + 1), false]),
        ),
        ("kisi_getCheckpoint", json!([])),
    ] {
        let expected = ask(&validator, method, params.clone());
        assert!(!expected.is_null(), "{method}");
        assert_eq!(ask(&late, method, params), expected, "{method}");
    }
    // It has never seen the blocks before
    for number in [1, height] {
        let block = json!([format!("0x{number:x}"), false]);
        assert!(ask(&late, "eth_getBlockByNumber", block.clone()).is_null());
        assert!(ask(&late, "kisi_getBlock", block).is_null());
    }
    // Goes on after a crash, and passes the snapshot on
    drop(late);
    send(&validator);
    let late = join("late", &["--snapshot"]);
    wait_until("the node goes on", || agree(&late, &validator));
    send(&late);

    // Without --snapshot, it checks all blocks, but only on the right chain
    let full = join("full", &[]);
    wait_until("the node catches up", || agree(&full, &validator));
    let first = json!(["0x1", false]);
    let expected = ask(&validator, "eth_getBlockByNumber", first.clone());
    assert_eq!(ask(&full, "eth_getBlockByNumber", first), expected);
    drop(full);
    let false_one = format!("{height}:{}", "ab".repeat(32));
    let args = [
        "wrong",
        "--peer",
        &validator.p2p,
        "--checkpoint",
        &false_one,
    ];
    let wrong = Running::start_with(dir, &args);
    wait_until("the node stops before the block", || {
        wrong.status().height == height - 1
    });
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(wrong.status().height, height - 1);
    assert!(wrong.status().syncing);

    let error = fail(dir, &["run", "full", "--checkpoint", &false_one]);
    assert!(error.contains("does not hold the right chain"), "{error}");
    let error = fail(dir, &["run", "new", "--checkpoint", "12:34"]);
    assert!(error.contains("64 hexadecimal digits"), "{error}");
    let empty = dir.join("empty");
    std::fs::create_dir(&empty).unwrap();
    std::fs::copy(dir.join("net/genesis.json"), empty.join("genesis.json")).unwrap();
    let error = fail(dir, &["run", "empty", "--snapshot"]);
    assert!(error.contains("--checkpoint"), "{error}");
}

/// What a wallet refuses to sign, whatever the node says, and that it warns about a
/// password that others can read.
#[test]
fn the_wallet_checks_what_the_node_says() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    succeed(dir, &["wallet", "create", "a.kisi"]);
    let bob = succeed(dir, &["wallet", "create", "b.kisi"]);
    let bob = after(&bob, "Address:").to_owned();
    let init = ["init", "net", "--wallet", "a.kisi", "--chain-id", "7"];
    succeed(dir, &[&init[..], &["--slot-seconds", "1"]].concat());
    let node = Running::start(dir);
    let send = |more: &[&str]| {
        let args = [&["wallet", "send", "a.kisi", &bob, "1", "--node"], more].concat();
        let mut command = kisinode(dir, &args);
        // Or a request to an address of this computer could go through a proxy
        for name in [
            "http_proxy",
            "HTTP_PROXY",
            "https_proxy",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "all_proxy",
        ] {
            command.env_remove(name);
        }
        command.output().unwrap()
    };
    let refused = |more: &[&str]| {
        let output = send(more);
        assert!(!output.status.success(), "{more:?} should fail");
        String::from_utf8(output.stderr).unwrap()
    };
    let sent = |more: &[&str]| {
        let output = send(more);
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{more:?}: {said}");
    };

    let costly = refused(&[&node.url, "--max-fee", "0"]);
    assert!(costly.contains("--max-fee"), "{costly}");
    let other = refused(&[&node.url, "--chain-id", "8"]);
    assert!(other.contains("--chain-id 7"), "{other}");
    sent(&[&node.url]);

    // The same node, reached by an address that does not name this computer
    if cfg!(target_os = "linux") {
        let away = node.url.replace("127.0.0.1", "0.0.0.0");
        let unknown = refused(&[&away]);
        assert!(unknown.contains("network 7, not 5474"), "{unknown}");
        sent(&[&away, "--chain-id", "7"]);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("password");
        std::fs::write(&path, common::PASSWORD).unwrap();
        for (mode, warns) in [(0o600, false), (0o640, true), (0o604, true)] {
            let permissions = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&path, permissions).unwrap();
            let output = common::kisinode(dir, &["wallet", "key", "a.kisi"])
                .env_remove("KISINODE_PASSWORD")
                .env("KISINODE_PASSWORD_FILE", &path)
                .output()
                .unwrap();
            assert!(output.status.success());
            let said = String::from_utf8(output.stderr).unwrap();
            assert_eq!(said.contains("Warning"), warns, "{mode:o}: {said}");
        }
    }
}
