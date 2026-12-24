mod serve;
mod wallet;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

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
        /// Wallet yang menjadi validator dan memegang saldo awal.
        #[arg(long)]
        wallet: PathBuf,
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
        listen: std::net::SocketAddr,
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
            chain_id,
            slot_seconds,
        } => serve::init(&dir, &wallet, chain_id, slot_seconds),
        Command::Run {
            dir,
            wallet,
            listen,
        } => serve::run(&dir, wallet.as_deref(), listen),
        Command::Wallet(command) => wallet::run(command),
    }
}
