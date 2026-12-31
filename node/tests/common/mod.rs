//! Starts the real program. Not every test file needs all of this.
#![allow(dead_code)]

use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Output, Stdio},
    time::Duration,
};

use kisinode::api::Status;

pub const PASSWORD: &str = "kata sandi uji";

pub fn kisinode(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_kisinode"));
    command
        .current_dir(dir)
        .env("KISINODE_PASSWORD", PASSWORD)
        .args(args);
    command
}

pub fn output(dir: &Path, args: &[&str]) -> Output {
    kisinode(dir, args).output().unwrap()
}

/// Runs a command that must succeed and returns what it printed.
pub fn succeed(dir: &Path, args: &[&str]) -> String {
    let output = output(dir, args);
    let text = |bytes| String::from_utf8(bytes).unwrap();
    assert!(output.status.success(), "{args:?}: {}", text(output.stderr));
    text(output.stdout)
}

pub fn fail(dir: &Path, args: &[&str]) -> String {
    let output = output(dir, args);
    assert!(!output.status.success(), "{args:?} should fail");
    String::from_utf8(output.stderr).unwrap()
}

pub fn after<'a>(text: &'a str, label: &str) -> &'a str {
    let line = text.lines().find(|line| line.starts_with(label));
    line.unwrap_or_else(|| panic!("no {label:?} in {text}"))[label.len()..].trim()
}

/// A running node that is killed without warning when dropped.
pub struct Running {
    pub process: Child,
    pub url: String,
    /// Address for other nodes, if it accepts any.
    pub p2p: String,
    /// The same for JSON-RPC.
    pub rpc: String,
    /// The same for the dashboard, if it is started with a plain `--dashboard`.
    pub dashboard: String,
    /// What it printed until all addresses were there.
    pub printed: Vec<String>,
}

impl Running {
    pub fn status(&self) -> Status {
        let mut response = ureq::get(format!("{}/status", self.url)).call().unwrap();
        response.body_mut().read_json().unwrap()
    }
}

/// Polls until `done`, or fails after 20 seconds.
pub fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("timed out: {what}");
}

impl Running {
    pub fn start(dir: &Path) -> Self {
        Self::start_with(dir, &["net", "--wallet", "a.kisi"])
    }

    pub fn start_with(dir: &Path, args: &[&str]) -> Self {
        let args = [&["run", "--listen", "127.0.0.1:0"], args].concat();
        let mut process = kisinode(dir, &args).stdout(Stdio::piped()).spawn().unwrap();
        let mut lines = BufReader::new(process.stdout.take().unwrap()).lines();
        // The addresses may appear in any order
        let mut addresses = BTreeMap::new();
        let wanted = [Some("API"), args.contains(&"--p2p").then_some("P2P")]
            .into_iter()
            .chain([args.contains(&"--rpc").then_some("RPC")])
            .chain([args.contains(&"--dashboard").then_some("Dashboard")]);
        let wanted = wanted.flatten().count();
        let mut printed = Vec::new();
        while addresses.len() < wanted {
            let line = lines.next().expect("the node stopped early").unwrap();
            if let Some((name @ ("API" | "P2P" | "RPC" | "Dashboard"), address)) =
                line.split_once(": ")
            {
                addresses.insert(name.to_owned(), address.to_owned());
            }
            printed.push(line);
        }
        let mut address = |name| addresses.remove(name).unwrap_or_default();
        // Keep reading, or the node blocks once the pipe is full
        std::thread::spawn(move || lines.for_each(drop));
        Self {
            process,
            url: address("API"),
            p2p: address("P2P"),
            rpc: address("RPC"),
            dashboard: address("Dashboard"),
            printed,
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
