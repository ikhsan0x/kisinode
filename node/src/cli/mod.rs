mod bench;
mod serve;
mod wallet;

use std::{net::SocketAddr, path::PathBuf};

use anyhow::Result;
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
    /// Membuat jaringan uji baru dengan satu validator.
    Init {
        /// Folder data node.
        dir: PathBuf,
        /// Wallet yang menjadi validator.
        #[arg(long)]
        wallet: PathBuf,
        /// Alamat yang memegang saldo awal. Bawaannya wallet validator.
        #[arg(long)]
        owner: Option<String>,
        /// Nomor jaringan.
        #[arg(long, default_value_t = 5474)]
        chain_id: u64,
        /// Lama satu slot dalam detik.
        #[arg(long, default_value_t = 6)]
        slot_seconds: u64,
    },
    /// Menjalankan node.
    Run {
        /// Folder data node.
        dir: PathBuf,
        /// Wallet validator. Tanpa ini, node tidak memproduksi blok.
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
        #[command(flatten)]
        network: NetworkOptions,
    },
    /// Mengukur jaringan: mengirim ke banyak alamat baru, lalu balik lagi.
    Bench(bench::Options),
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
    /// Node lain yang dihubungi, misalnya ws://192.168.1.5:5475 atau
    /// wss://node.kevincode.space. Boleh diulang.
    #[arg(long = "peer")]
    peers: Vec<String>,
    /// Baca alamat pengunjung dari header ini, bawaannya X-Real-IP. Hanya aman
    /// jika semua koneksi datang lewat proxy yang menulis header itu sendiri.
    #[arg(
        long,
        requires = "p2p",
        value_name = "HEADER",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "X-Real-IP"
    )]
    behind_proxy: Option<HeaderName>,
}

impl NetworkOptions {
    fn config(self) -> network::Config {
        network::Config {
            listen: self.p2p,
            peers: self.peers,
            proxy_header: self.behind_proxy,
        }
    }
}

pub fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Init {
            dir,
            wallet,
            owner,
            chain_id,
            slot_seconds,
        } => serve::init(&dir, &wallet, owner.as_deref(), chain_id, slot_seconds),
        Command::Run {
            dir,
            wallet,
            network,
        } => serve::run(&dir, wallet.as_deref(), network.listen, network.config()),
        Command::Join { dir, network } => serve::join(&dir, network.listen, network.config()),
        Command::Bench(options) => bench::run(&options),
        Command::Wallet(command) => wallet::run(command),
    }
}
