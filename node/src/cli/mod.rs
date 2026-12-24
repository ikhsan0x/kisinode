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
    },
    /// Mengelola wallet.
    #[command(subcommand)]
    Wallet(wallet::Command),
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
            listen,
            p2p,
            peers,
            behind_proxy,
        } => {
            let network = network::Config {
                listen: p2p,
                peers,
                proxy_header: behind_proxy,
            };
            serve::run(&dir, wallet.as_deref(), listen, network)
        }
        Command::Wallet(command) => wallet::run(command),
    }
}
