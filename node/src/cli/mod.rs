mod bench;
mod contract;
mod export;
mod serve;
mod stake;
mod wallet;

use std::{net::SocketAddr, path::PathBuf};

use anyhow::{Result, ensure};
use clap::{Parser, Subcommand};
use kisinode::network;
use tokio_tungstenite::tungstenite::http::HeaderName;

/// Node dan wallet Kisinode, blockchain post-quantum untuk edukasi.
///
/// Belum diaudit. Jangan dipakai untuk nilai nyata.
#[derive(Parser)]
#[command(name = "kisinode", version)]
pub struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Membuat jaringan uji baru.
    Init(serve::InitOptions),
    /// Menjalankan node.
    Run {
        /// Folder data node.
        dir: PathBuf,
        /// Wallet validator. Tanpa ini, node hanya mengikuti.
        #[arg(long)]
        wallet: Option<PathBuf>,
        #[command(flatten)]
        network: NetworkOptions,
    },
    /// Ikut jaringan uji publik. Tidak perlu menyiapkan apa pun. Tanpa --peer,
    /// menghubungi semua node publik.
    Join {
        /// Folder data node. Dibuat jika belum ada.
        #[arg(default_value = "kisinode-data")]
        dir: PathBuf,
        /// Wallet validator. Tanpa ini, node hanya mengikuti.
        #[arg(long)]
        wallet: Option<PathBuf>,
        #[command(flatten)]
        network: NetworkOptions,
    },
    /// Mencetak saldo dan nonce semua akun, untuk `init --state` di jaringan baru.
    /// Node-nya harus sedang mati.
    Export {
        /// Folder data node.
        dir: PathBuf,
    },
    /// Mengukur jaringan: mengirim ke banyak alamat baru, lalu balik lagi.
    Bench(bench::Options),
    /// Memasang, menjalankan, dan membaca smart contract.
    #[command(subcommand)]
    Contract(contract::Command),
    /// Menitipkan KISI ke validator, atau menjadi validator.
    #[command(subcommand)]
    Stake(stake::Command),
    /// Mengelola wallet.
    #[command(subcommand)]
    Wallet(wallet::Command),
}

#[derive(clap::Args)]
struct NetworkOptions {
    /// Alamat API lokal.
    #[arg(long, default_value = "127.0.0.1:5474")]
    listen: SocketAddr,
    /// Terima koneksi dari node lain di alamat ini, misalnya 0.0.0.0:5475.
    #[arg(long)]
    p2p: Option<SocketAddr>,
    /// Buka JSON-RPC untuk umum di alamat ini, misalnya 0.0.0.0:8545. Dengan ini,
    /// alat Ethereum bisa membaca rantai. Sebaiknya bukan di validator.
    #[arg(long)]
    rpc: Option<SocketAddr>,
    /// Node lain yang dihubungi, misalnya ws://192.168.1.5:5475 atau
    /// wss://node.kevincode.space. Boleh diulang.
    #[arg(long = "peer")]
    peers: Vec<String>,
    /// Baca alamat pengunjung dari header ini, bawaannya X-Real-IP. Hanya aman
    /// jika semua koneksi datang lewat proxy yang menulis header itu sendiri.
    #[arg(
        long,
        value_name = "HEADER",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "X-Real-IP"
    )]
    behind_proxy: Option<HeaderName>,
}

impl NetworkOptions {
    fn config(self) -> Result<network::Config> {
        ensure!(
            self.behind_proxy.is_none() || self.p2p.is_some() || self.rpc.is_some(),
            "--behind-proxy hanya berguna bersama --p2p atau --rpc"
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
            let (listen, rpc) = (network.listen, network.rpc);
            serve::run(&dir, wallet.as_deref(), listen, rpc, network.config()?)
        }
        Command::Join {
            dir,
            wallet,
            network,
        } => {
            let (listen, rpc) = (network.listen, network.rpc);
            serve::join(&dir, wallet.as_deref(), listen, rpc, network.config()?)
        }
        Command::Export { dir } => export::run(&dir),
        Command::Bench(options) => bench::run(&options),
        Command::Contract(command) => contract::run(command),
        Command::Stake(command) => stake::run(command),
        Command::Wallet(command) => wallet::run(command),
    }
}
