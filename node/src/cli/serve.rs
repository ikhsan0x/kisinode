use std::{net::SocketAddr, path::Path, time::Duration};

use anyhow::{Context, Result, anyhow, ensure};
use kisi_chain::{genesis_file, hex};
use kisi_core::{Address, Amount, Genesis, Rules, crypto::SecretKey, crypto::tagged_hash};
use kisinode::{Explain, Node, SharedNode, Store, api, network, random, unix_time};
use serde::Deserialize;
use serde_json::value::RawValue;

use super::wallet;

const GENESIS_FILE: &str = "genesis.json";
const DATABASE_FILE: &str = "chain.sqlite";

/// The public test network, exactly as the website uses it.
const PUBLIC_NETWORK: &str = include_str!("../../../web/static/network.json");

#[derive(Deserialize)]
struct PublicNetwork {
    genesis: Box<RawValue>,
    nodes: Vec<String>,
}

/// Starting balance of the only account in a new test network.
const INITIAL_BALANCE: &str = "1000000";

pub fn init(
    dir: &Path,
    wallet: &Path,
    owner: Option<&str>,
    chain_id: u64,
    slot_seconds: u64,
) -> Result<()> {
    let path = dir.join(GENESIS_FILE);
    ensure!(!path.exists(), "{} sudah ada", path.display());
    let owner = owner
        .map(|text| text.parse::<Address>())
        .transpose()
        .map_err(|error| anyhow!(error.explain()))?;
    let account = wallet::open(wallet)?;
    let owner = owner.unwrap_or_else(|| account.address());
    let balance: Amount = INITIAL_BALANCE.parse()?;
    let genesis = Genesis {
        chain_id,
        start_time: unix_time().as_secs(),
        rules: Rules {
            slot_seconds,
            ..Rules::default()
        },
        community_pool: community_pool(),
        validators: vec![account.public_key()],
        balances: vec![(owner, balance)],
    };
    genesis.check()?;
    std::fs::create_dir_all(dir)?;
    std::fs::write(&path, genesis_file::to_json(&genesis)?)
        .with_context(|| format!("tidak bisa menulis {}", path.display()))?;
    println!("Jaringan uji dibuat di {}", dir.display());
    println!("Saldo awal {balance} KISI untuk {owner}");
    Ok(())
}

/// An address without a key. Phase 5 adds rules for spending from it.
fn community_pool() -> Address {
    let hash = tagged_hash("KISI-v1/community-pool", &[]);
    Address::from_bytes(*hash.first_chunk().expect("a hash has 32 bytes"))
}

/// Runs a node of the public test network, which needs no preparation.
pub fn join(dir: &Path, listen: SocketAddr, mut network: network::Config) -> Result<()> {
    let public: PublicNetwork = serde_json::from_str(PUBLIC_NETWORK)?;
    let genesis = genesis_file::parse(public.genesis.get())?;
    let path = dir.join(GENESIS_FILE);
    if path.exists() {
        ensure!(
            read_genesis(&path)?.hash() == genesis.hash(),
            "{} berisi jaringan lain. Pakai folder lain",
            dir.display()
        );
    } else {
        std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(&path, public.genesis.get()))
            .with_context(|| format!("tidak bisa menulis {}", path.display()))?;
    }
    // A public node names the others itself, or it would try to reach itself
    if network.peers.is_empty() {
        network.peers = public.nodes;
    }
    run(dir, None, listen, network)
}

fn read_genesis(path: &Path) -> Result<Genesis> {
    let json = std::fs::read_to_string(path)
        .with_context(|| format!("tidak bisa membaca {}", path.display()))?;
    genesis_file::parse(&json).with_context(|| format!("isi {} salah", path.display()))
}

pub fn run(
    dir: &Path,
    wallet: Option<&Path>,
    listen: SocketAddr,
    network: network::Config,
) -> Result<()> {
    let genesis = read_genesis(&dir.join(GENESIS_FILE))?;
    let key = wallet.map(wallet::open).transpose()?.map(|a| a.into_key());
    let node = Node::with_store(genesis, Store::open(&dir.join(DATABASE_FILE))?)?;
    println!("Blok terbaru: {}", node.tip().height);
    tokio::runtime::Runtime::new()?.block_on(serve(node, key, listen, network))
}

async fn serve(
    node: Node,
    key: Option<SecretKey>,
    listen: SocketAddr,
    network: network::Config,
) -> Result<()> {
    let node = SharedNode::new(node);
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .with_context(|| format!("tidak bisa memakai alamat {listen}"))?;
    println!("API: http://{}", listener.local_addr()?);

    let server = axum::serve(listener, api::router(node.clone()));
    tokio::select! {
        result = server => result?,
        result = network::run(node.clone(), network) => result?,
        result = produce_blocks(node, key) => result?,
        () = asked_to_stop() => println!("Berhenti."),
    }
    Ok(())
}

/// Ctrl+C, or the signal that service managers and containers send. As the first
/// process of a container, the node would otherwise ignore that one. The next
/// one could then start while this validator still signs blocks.
async fn asked_to_stop() {
    let interrupt = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate()).expect("no reason to be refused");
        tokio::select! {
            _ = interrupt => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = interrupt.await;
}

/// Tries to produce a block at the start of every slot. Only returns on errors,
/// after which the node cannot trust its own storage anymore.
async fn produce_blocks(node: SharedNode, key: Option<SecretKey>) -> Result<()> {
    let Some(key) = key else {
        println!("Tanpa wallet validator: node ini tidak memproduksi blok.");
        return std::future::pending().await;
    };
    let key = std::sync::Arc::new(key);
    loop {
        // In its own statement, or the node stays locked while this sleeps
        let wait = until_next_slot(node.lock().genesis());
        tokio::time::sleep(wait).await;
        // A block on top of an old one would start a second branch
        if node.is_syncing() {
            continue;
        }
        let (node, key) = (node.clone(), key.clone());
        let block = tokio::task::spawn_blocking(move || {
            let mut node = node.lock();
            match node.genesis().slot_at(unix_time().as_secs()) {
                Some(slot) => node.produce(slot, &key, &random()),
                None => Ok(None),
            }
        })
        .await??;
        if let Some(block) = block {
            println!(
                "Blok {} dengan {} transaksi: {}",
                block.header.height,
                block.transactions.len(),
                hex(&block.header.id())
            );
        }
    }
}

fn until_next_slot(genesis: &Genesis) -> Duration {
    let now = unix_time();
    let next = match genesis.slot_at(now.as_secs()) {
        Some(slot) => genesis.slot_time(slot + 1),
        None => genesis.start_time,
    };
    Duration::from_secs(next).saturating_sub(now)
}
