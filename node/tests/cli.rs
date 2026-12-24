//! Runs the real program, the way a user does.

use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Output, Stdio},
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
}

impl Running {
    fn start(dir: &Path) -> Self {
        let args = [
            "run",
            "net",
            "--wallet",
            "a.kisi",
            "--listen",
            "127.0.0.1:0",
        ];
        let mut process = kisinode(dir, &args).stdout(Stdio::piped()).spawn().unwrap();
        let mut lines = BufReader::new(process.stdout.take().unwrap()).lines();
        let url = loop {
            let line = lines.next().expect("the node stopped early").unwrap();
            if let Some(url) = line.strip_prefix("API: ") {
                break url.to_owned();
            }
        };
        // Keep reading, or the node blocks once the pipe is full
        std::thread::spawn(move || lines.for_each(drop));
        Self { process, url }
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
        .timeout_global(Some(std::time::Duration::from_secs(5)))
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
