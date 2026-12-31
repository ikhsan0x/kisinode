//! What the commands do with this server, behind a trait so that tests can run
//! without root and without systemd.

use std::{
    io::{BufRead, Write},
    path::PathBuf,
    process::Command,
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use zeroize::Zeroizing;

use super::api;

/// Where cloudflared says whether it is connected.
pub const METRICS: &str = "127.0.0.1:20241";
/// Larger than any release of cloudflared so far.
const MAX_DOWNLOAD: u64 = 200 * 1024 * 1024;

/// Where things are on the server.
pub struct Paths {
    /// Owned by root: the note and the token of the tunnel.
    pub etc: PathBuf,
    pub lib: PathBuf,
    pub units: PathBuf,
}

impl Default for Paths {
    fn default() -> Self {
        Self {
            etc: "/etc/kisinode".into(),
            lib: "/usr/local/lib/kisinode".into(),
            units: "/etc/systemd/system".into(),
        }
    }
}

pub trait System {
    fn say(&mut self, text: &str);
    /// Asks on the terminal. A secret is not shown while typed.
    fn ask(&mut self, question: &str, secret: bool) -> Result<Zeroizing<String>>;
    /// Whether this is a server where the commands can work at all.
    fn check(&mut self) -> Result<()>;
    fn systemctl(&mut self, arguments: &[&str]) -> Result<()>;
    fn download(&mut self, url: &str) -> Result<Vec<u8>>;
    /// Whether cloudflared has a connection to Cloudflare.
    fn tunnel_connected(&mut self) -> bool;
    fn wait(&mut self);
}

pub struct Server;

impl System for Server {
    fn say(&mut self, text: &str) {
        println!("{text}");
    }

    fn ask(&mut self, question: &str, secret: bool) -> Result<Zeroizing<String>> {
        if secret {
            return Ok(Zeroizing::new(rpassword::prompt_password(question)?));
        }
        print!("{question}");
        std::io::stdout().flush()?;
        let mut line = String::new();
        let read = std::io::stdin().lock().read_line(&mut line)?;
        ensure!(read > 0, "no answer");
        Ok(Zeroizing::new(line.trim().to_owned()))
    }

    fn check(&mut self) -> Result<()> {
        ensure!(
            cfg!(target_os = "linux"),
            "this only works on Linux with systemd"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let me = std::fs::metadata("/proc/self").context("cannot read /proc")?;
            ensure!(me.uid() == 0, "please run this as root, with sudo");
        }
        ensure!(
            std::path::Path::new("/run/systemd/system").is_dir(),
            "systemd is not running here"
        );
        Ok(())
    }

    fn systemctl(&mut self, arguments: &[&str]) -> Result<()> {
        let status = Command::new("systemctl")
            .args(arguments)
            .status()
            .context("cannot run systemctl")?;
        ensure!(status.success(), "systemctl {} failed", arguments.join(" "));
        Ok(())
    }

    fn download(&mut self, url: &str) -> Result<Vec<u8>> {
        let agent: ureq::Agent = api::agent(Duration::from_secs(300), false)
            .https_only(true)
            .build()
            .into();
        let mut response = agent
            .get(url)
            .call()
            .with_context(|| format!("cannot download {url}"))?;
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_DOWNLOAD)
            .read_to_vec();
        bytes.with_context(|| format!("cannot download {url}"))
    }

    fn tunnel_connected(&mut self) -> bool {
        let agent: ureq::Agent = api::agent(Duration::from_secs(2), true).build().into();
        // Answers 200 only with at least one connection
        agent.get(format!("http://{METRICS}/ready")).call().is_ok()
    }

    fn wait(&mut self) {
        std::thread::sleep(Duration::from_secs(1));
    }
}
