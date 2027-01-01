//! The dashboard of the real program, the way an installed server runs it.

use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    path::Path,
    process::Stdio,
};

use serde_json::{Value, json};

mod common;
use common::{PASSWORD, Running, fail, kisinode, succeed};

fn network(dir: &Path) {
    succeed(dir, &["wallet", "create", "a.kisi"]);
    succeed(
        dir,
        &["init", "net", "--wallet", "a.kisi", "--slot-seconds", "1"],
    );
}

const NODE: [&str; 4] = ["net", "--wallet", "a.kisi", "--dashboard"];

const PAGE: &str = "x-kisi-page";

fn new_code(dir: &Path) -> String {
    let printed = succeed(dir, &["dashboard", "code", "net"]);
    let code = printed.lines().find_map(|line| line.strip_prefix("  "));
    code.unwrap().to_owned()
}

/// Returns the cookie of a new session, and what the page sends besides it.
fn log_in(url: &str, code: &str) -> (String, String) {
    let response = ureq::post(format!("{url}/api/login"))
        .header("Origin", url)
        .send_json(json!({ "code": code }))
        .unwrap();
    let of = |name: &str| response.headers()[name].to_str().unwrap().to_owned();
    let cookie = of("set-cookie").split(';').next().unwrap().to_owned();
    (cookie, of(PAGE))
}

fn state(url: &str, (cookie, page): &(String, String)) -> Value {
    let request = ureq::get(format!("{url}/api/state"))
        .header("Cookie", cookie)
        .header(PAGE, page);
    request.call().unwrap().body_mut().read_json().unwrap()
}

#[test]
fn a_wish_to_stop_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    network(dir);
    let node = Running::start_with(dir, &NODE);
    let code = new_code(dir);
    let cookie = log_in(&node.dashboard, &code);
    let first = state(&node.dashboard, &cookie);
    assert_eq!(first["phase"], "votes");
    assert!(first["wallet"]["address"].is_string(), "{first}");
    // Nothing of the API of the node is here
    for path in ["rpc", "status", "transactions"] {
        let url = format!("{}/{path}", node.dashboard);
        let got = ureq::get(&url).call();
        assert!(matches!(got, Err(ureq::Error::StatusCode(404))), "{path}");
        let request = ureq::post(&url).header("Origin", &node.dashboard);
        let got = request.send_json(json!({}));
        assert!(matches!(got, Err(ureq::Error::StatusCode(404))), "{path}");
    }
    let stopped = ureq::post(format!("{}/api/action", node.dashboard))
        .header("Origin", &node.dashboard)
        .header("Cookie", &cookie.0)
        .header(PAGE, &cookie.1)
        .send_json(json!({"action": {"kind": "stop"}}))
        .unwrap();
    assert_eq!(stopped.status(), 202);
    drop(node);

    let node = Running::start_with(dir, &NODE);
    let told = |line: &String| line.contains("told to stop");
    assert!(node.printed.iter().any(told), "{:?}", node.printed);
    // Sessions end with the program, codes do not
    let cookie = log_in(&node.dashboard, &code);
    assert_eq!(state(&node.dashboard, &cookie)["phase"], "leaving");
}

#[test]
fn a_password_file_opens_the_wallet() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    network(dir);
    let key = |password: &str| {
        std::fs::write(dir.join("password"), password).unwrap();
        kisinode(dir, &["wallet", "key", "a.kisi"])
            .env_remove("KISINODE_PASSWORD")
            .env("KISINODE_PASSWORD_FILE", "password")
            .output()
            .unwrap()
    };
    assert!(key(PASSWORD).status.success());
    assert!(key(&format!("{PASSWORD}\n")).status.success());
    assert!(key(&format!("{PASSWORD}\r\n")).status.success());
    // Only one new line is not a part of it
    assert!(!key(&format!("{PASSWORD}\n\n")).status.success());
    // The variable wins
    std::fs::write(dir.join("password"), "something else").unwrap();
    let both = kisinode(dir, &["wallet", "key", "a.kisi"])
        .env("KISINODE_PASSWORD_FILE", "password")
        .output()
        .unwrap();
    assert!(both.status.success());
}

#[test]
fn the_dashboard_only_listens_on_this_machine() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    network(dir);
    for address in ["0.0.0.0:0", "192.168.1.5:5476", "[::]:5476"] {
        let error = fail(
            dir,
            &[
                "run",
                "net",
                "--listen",
                "127.0.0.1:0",
                "--dashboard",
                address,
            ],
        );
        assert!(
            error.contains("only takes an address of this machine"),
            "{error}"
        );
    }
}

#[test]
fn a_taken_port_does_not_stop_the_node() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    network(dir);
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap().to_string();
    let args = [
        "run",
        "net",
        "--wallet",
        "a.kisi",
        "--listen",
        "127.0.0.1:0",
        "--dashboard",
        &address,
    ];
    let mut command = kisinode(dir, &args);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut process = command.spawn().unwrap();
    let mut errors = BufReader::new(process.stderr.take().unwrap()).lines();
    let error = errors.next().unwrap().unwrap();
    assert!(error.contains("The dashboard does not run"), "{error}");
    let mut lines = BufReader::new(process.stdout.take().unwrap()).lines();
    let url = lines.find_map(|line| line.unwrap().strip_prefix("API: ").map(str::to_owned));
    let status = ureq::get(format!("{}/status", url.unwrap())).call();
    process.kill().unwrap();
    process.wait().unwrap();
    assert!(status.is_ok());
}

#[test]
fn the_host_name_is_set_and_removed() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    std::fs::create_dir(dir.join("net")).unwrap();
    succeed(dir, &["dashboard", "host", "net", "val.example.com"]);
    let stored = std::fs::read_to_string(dir.join("net/dashboard-host")).unwrap();
    assert_eq!(stored, "val.example.com");
    succeed(dir, &["dashboard", "host", "net", "--remove"]);
    assert!(!dir.join("net/dashboard-host").exists());
    assert!(fail(dir, &["dashboard", "code", "nowhere"]).contains("no folder"));
}
