mod bench;
mod cloudflare;
mod contract;
mod dashboard;
mod export;
mod serve;
mod speed;
mod stake;
mod wallet;

use std::{net::SocketAddr, path::PathBuf};

use anyhow::{Result, ensure};
use clap::{Parser, Subcommand};
use kisi_chain::Checkpoint;
use kisinode::network;
use tokio_tungstenite::tungstenite::http::HeaderName;

/// Node and wallet of Kisinode, a post-quantum blockchain for education.
///
/// Not audited. Do not use it for anything of real value.
#[derive(Parser)]
#[command(name = "kisinode", version)]
pub struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Make a new test network.
    Init(serve::InitOptions),
    /// Run a node.
    Run {
        /// Folder with the data of the node.
        dir: PathBuf,
        /// Wallet of the validator. Without it, the node only follows.
        #[arg(long)]
        wallet: Option<PathBuf>,
        #[command(flatten)]
        network: NetworkOptions,
    },
    /// Join the public test network. Needs no preparation. Without --peer, it
    /// connects to all public nodes.
    Join {
        /// Folder with the data of the node. Made if it does not exist.
        #[arg(default_value = "kisinode-data")]
        dir: PathBuf,
        /// Wallet of the validator. Without it, the node only follows.
        #[arg(long)]
        wallet: Option<PathBuf>,
        #[command(flatten)]
        network: NetworkOptions,
    },
    /// Print the balances and nonces of all accounts, for `init --state` of a new
    /// network. The node must not be running.
    Export {
        /// Folder with the data of the node.
        dir: PathBuf,
    },
    /// Measure the network: send to many new addresses and back again.
    Bench(bench::Options),
    /// Measure this computer: how long it needs to check full blocks. Tells whether it
    /// is fast enough for a validator.
    Speed(speed::Options),
    /// Login code and public name of the dashboard, see `run --dashboard`.
    #[command(subcommand)]
    Dashboard(dashboard::Command),
    /// Deploy, call and read smart contracts.
    #[command(subcommand)]
    Contract(contract::Command),
    /// Delegate KISI to validators, or become one.
    #[command(subcommand)]
    Stake(stake::Command),
    /// Manage wallets.
    #[command(subcommand)]
    Wallet(wallet::Command),
}

#[derive(clap::Args)]
struct NetworkOptions {
    /// Address of the local API.
    #[arg(long, default_value = "127.0.0.1:5474")]
    listen: SocketAddr,
    /// Accept connections of other nodes at this address, such as 0.0.0.0:5475.
    #[arg(long)]
    p2p: Option<SocketAddr>,
    /// Open JSON-RPC to everybody at this address, such as 0.0.0.0:8545. Ethereum
    /// tools can read the chain there. Better not on a validator.
    #[arg(long)]
    rpc: Option<SocketAddr>,
    /// Another node to connect to, such as ws://192.168.1.5:5475 or
    /// wss://node.kevincode.space. Can be repeated.
    #[arg(long = "peer")]
    peers: Vec<String>,
    /// Read the address of visitors from this header, by default X-Real-IP. Only safe
    /// if all connections come through a proxy that writes this header itself.
    #[arg(
        long,
        value_name = "HEADER",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "X-Real-IP"
    )]
    behind_proxy: Option<HeaderName>,
    /// A block that has to be a part of the chain, from somebody you trust. For the
    /// public network: https://kisiscan.kevincode.space/checkpoint
    #[arg(long, value_name = "HEIGHT:ID")]
    checkpoint: Option<Checkpoint>,
    /// Start with the state at the checkpoint, which takes seconds, instead of checking
    /// all blocks before it. Only for a new folder. Such a node cannot tell anybody about
    /// older blocks.
    #[arg(long)]
    snapshot: bool,
    /// Serve a page to watch and manage the validator, by default at 127.0.0.1:5476.
    /// Only addresses of this machine are allowed.
    #[arg(
        long,
        value_name = "ADDRESS",
        num_args = 0..=1,
        default_missing_value = "127.0.0.1:5476"
    )]
    dashboard: Option<SocketAddr>,
}

impl NetworkOptions {
    fn start(&self) -> serve::Start {
        serve::Start {
            checkpoint: self.checkpoint,
            snapshot: self.snapshot,
        }
    }

    fn config(self) -> Result<network::Config> {
        // Anybody who can reach it can try codes, and it speaks plain HTTP
        ensure!(
            self.dashboard
                .is_none_or(|address| address.ip().is_loopback()),
            "--dashboard only takes an address of this machine, such as 127.0.0.1:5476. \
             To reach it from elsewhere, use an SSH tunnel or a proxy on this machine"
        );
        ensure!(
            self.behind_proxy.is_none() || self.p2p.is_some() || self.rpc.is_some(),
            "--behind-proxy is only useful together with --p2p or --rpc"
        );
        Ok(network::Config {
            listen: self.p2p,
            peers: self.peers,
            proxy_header: self.behind_proxy,
        })
    }
}

pub fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Init(options) => serve::init(&options),
        Command::Run {
            dir,
            wallet,
            network,
        } => {
            let (listen, rpc, start) = (network.listen, network.rpc, network.start());
            let (wallet, dashboard) = (wallet.as_deref(), network.dashboard);
            let config = network.config()?;
            serve::run(&dir, wallet, listen, rpc, config, start, dashboard)
        }
        Command::Join {
            dir,
            wallet,
            network,
        } => {
            let (listen, rpc, start) = (network.listen, network.rpc, network.start());
            let (wallet, dashboard) = (wallet.as_deref(), network.dashboard);
            let config = network.config()?;
            serve::join(&dir, wallet, listen, rpc, config, start, dashboard)
        }
        Command::Export { dir } => export::run(&dir),
        Command::Bench(options) => bench::run(&options),
        Command::Speed(options) => speed::run(&options),
        Command::Contract(command) => contract::run(command),
        Command::Dashboard(command) => dashboard::run(command),
        Command::Stake(command) => stake::run(command),
        Command::Wallet(command) => wallet::run(command),
    }
}
