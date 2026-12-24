//! Runs the real program, the way a user does.

use std::{
    io::{BufRead, BufReader, Read},
    net::TcpListener,
    path::Path,
    process::{Child, Command, Output, Stdio},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use kisinode::api::Status;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

const PASSWORD: &str = "kata sandi uji";

fn kisinode(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_kisinode"));
    command
        .current_dir(dir)
        .env("KISINODE_PASSWORD", PASSWORD)
        .args(args);
    command
}

fn output(dir: &Path, args: &[&str]) -> Output {
    kisinode(dir, args).output().unwrap()
}

/// Runs a command that must succeed and returns what it printed.
fn succeed(dir: &Path, args: &[&str]) -> String {
    let output = output(dir, args);
    let text = |bytes| String::from_utf8(bytes).unwrap();
    assert!(output.status.success(), "{args:?}: {}", text(output.stderr));
    text(output.stdout)
}

fn fail(dir: &Path, args: &[&str]) -> String {
    let output = output(dir, args);
    assert!(!output.status.success(), "{args:?} should fail");
    String::from_utf8(output.stderr).unwrap()
}

fn after<'a>(text: &'a str, label: &str) -> &'a str {
    let line = text.lines().find(|line| line.starts_with(label));
    line.unwrap_or_else(|| panic!("no {label:?} in {text}"))[label.len()..].trim()
}

/// A running node that is killed without warning when dropped.
struct Running {
    process: Child,
    url: String,
    /// Address for other nodes, if it accepts any.
    p2p: String,
}

impl Running {
    fn status(&self) -> Status {
        let mut response = ureq::get(format!("{}/status", self.url)).call().unwrap();
        response.body_mut().read_json().unwrap()
    }
}

/// Polls until `done`, or fails after 20 seconds.
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("timed out: {what}");
}

impl Running {
    fn start(dir: &Path) -> Self {
        Self::start_with(dir, &["net", "--wallet", "a.kisi"])
    }

    fn start_with(dir: &Path, args: &[&str]) -> Self {
        let args = [&["run", "--listen", "127.0.0.1:0"], args].concat();
        let mut process = kisinode(dir, &args).stdout(Stdio::piped()).spawn().unwrap();
        let mut lines = BufReader::new(process.stdout.take().unwrap()).lines();
        // The two addresses may appear in any order
        let (mut url, mut p2p) = (None, None);
        while url.is_none() || (p2p.is_none() && args.contains(&"--p2p")) {
            let line = lines.next().expect("the node stopped early").unwrap();
            if let Some(address) = line.strip_prefix("API: ") {
                url = Some(address.to_owned());
            } else if let Some(address) = line.strip_prefix("P2P: ") {
                p2p = Some(address.to_owned());
            }
        }
        // Keep reading, or the node blocks once the pipe is full
        std::thread::spawn(move || lines.for_each(drop));
        Self {
            process,
            url: url.unwrap_or_default(),
            p2p: p2p.unwrap_or_default(),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // SIGKILL on Unix: no chance to clean up, as in a crash
        self.process.kill().unwrap();
        self.process.wait().unwrap();
    }
}

#[test]
fn send_money_and_survive_crashes() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let created = succeed(dir, &["wallet", "create", "a.kisi"]);
    assert_eq!(created.matches(". ").count(), 24, "{created}");
    let bob = succeed(dir, &["wallet", "create", "b.kisi"]);
    let bob = after(&bob, "Alamat:").to_owned();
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
        assert!(sent.contains(&format!("masuk blok {round}")), "{sent}");
    }

    let node = Running::start(dir);
    let show = |wallet| succeed(dir, &["wallet", "show", wallet, "--node", &node.url]);
    assert_eq!(after(&show("b.kisi"), "Saldo:"), "3.75 KISI");
    let alice: f64 = after(&show("a.kisi"), "Saldo:")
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
    assert!(send(&bob, "3.75").contains("Saldo tidak cukup"));
    assert!(send(&bob, "1,5").contains("titik"));
    assert!(send(&bob[..40], "1").contains("salah ketik"));
}

/// Validator - relay - reader, each a process of its own. The reader only knows
/// the relay.
#[test]
fn three_nodes_stay_in_sync() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    succeed(dir, &["wallet", "create", "a.kisi"]);
    let bob = succeed(dir, &["wallet", "create", "b.kisi"]);
    let bob = after(&bob, "Alamat:").to_owned();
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
    assert!(send(&reader).contains("masuk blok 2"));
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
    assert!(fail(dir, &["wallet", "create", "a.kisi"]).contains("sudah ada"));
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
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("password salah"));
    assert!(!dir.join("net").exists());

    let offline = ["wallet", "show", "a.kisi", "--node", "http://127.0.0.1:1"];
    assert!(fail(dir, &offline).contains("tidak bisa dihubungi"));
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

    // Without a proxy, visitors cannot hide behind a header
    let node = run(&[]);
    runtime.block_on(async {
        let bad = ("X-Real-IP", "203.0.113.7");
        assert!(!visit(&node.p2p, bad, b"garbage").await);
        assert!(connect_async(node.p2p.as_str()).await.is_err());
    });
}

#[test]
fn someone_else_can_hold_the_initial_balance() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    succeed(dir, &["wallet", "create", "a.kisi"]);
    let owner = succeed(dir, &["wallet", "create", "b.kisi"]);
    let owner = after(&owner, "Alamat:").to_owned();
    let init = |owner| ["init", "net", "--wallet", "a.kisi", "--owner", owner];
    assert!(fail(dir, &init("kisi1salah")).contains("salah ketik"));
    succeed(dir, &init(&owner));

    let node = Running::start(dir);
    let show = |wallet| succeed(dir, &["wallet", "show", wallet, "--node", &node.url]);
    assert_eq!(after(&show("a.kisi"), "Saldo:"), "0 KISI");
    assert_eq!(after(&show("b.kisi"), "Saldo:"), "1000000 KISI");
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
    let source = after(&source, "Alamat:").to_owned();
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
        let shown = after(&shown, "Saldo:").trim_end_matches(" KISI").to_owned();
        shown.parse::<f64>().unwrap()
    };
    let output = run(&["--accounts", "45", "--rounds", "2"]);
    assert!(output.contains("180 transaksi"), "{output}");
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
    assert!(refused.contains("saldo tidak cukup"), "{refused}");
}

#[test]
fn joins_the_public_network_without_preparation() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    // Fails before it connects to anybody, because the API address is taken
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap().to_string();
    let join = ["join", "data", "--listen", &address];
    assert!(fail(dir, &join).contains("tidak bisa memakai alamat"));
    let genesis = std::fs::read_to_string(dir.join("data/genesis.json")).unwrap();
    assert!(genesis.contains("\"chain_id\": 5474"));

    succeed(dir, &["wallet", "create", "a.kisi"]);
    succeed(dir, &["init", "other", "--wallet", "a.kisi"]);
    let other = fail(dir, &["join", "other", "--listen", &address]);
    assert!(other.contains("jaringan lain"), "{other}");
}
