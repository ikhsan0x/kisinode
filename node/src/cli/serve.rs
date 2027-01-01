use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow, ensure};
use kisi_chain::{Checkpoint, genesis_file, trusted_slots};
use kisi_core::{Address, ChainSpec, Genesis, Rules, crypto::tagged_hash, wallet::Account};
use kisinode::{Explain, Node, SharedNode, Store, api, dashboard, network, random, rpc, unix_time};
use serde::Deserialize;
use serde_json::value::RawValue;

use super::{export::Accounts, wallet};

const GENESIS_FILE: &str = "genesis.json";
/// Optional, for networks other than the public one.
const UPGRADES_FILE: &str = "upgrades.json";
const DATABASE_FILE: &str = "chain.sqlite";

/// The public test network, exactly as the website uses it.
const PUBLIC_NETWORK: &str = include_str!("../../../web/static/network.json");

#[derive(Deserialize)]
struct PublicNetwork {
    genesis: Box<RawValue>,
    upgrades: Box<RawValue>,
    nodes: Vec<String>,
    /// Missing on a network that is still new.
    checkpoint: Option<PublicCheckpoint>,
}

/// Comes with the program, so it is as trustworthy as the program itself.
#[derive(Deserialize)]
struct PublicCheckpoint {
    block: String,
    /// Unix time at which this block belonged to the chain, and was one of the newest.
    seen: u64,
}

/// What a node believes before it has heard from others.
#[derive(Clone, Copy)]
pub struct Start {
    pub checkpoint: Option<Checkpoint>,
    pub snapshot: bool,
}

fn public_network() -> Result<PublicNetwork> {
    Ok(serde_json::from_str(PUBLIC_NETWORK)?)
}

/// Number of the public network, which is the one that `join` connects to.
pub fn public_chain_id() -> Result<u64> {
    let genesis = genesis_file::parse(public_network()?.genesis.get())?;
    Ok(genesis.chain_id)
}

/// Starting balance of the only account in a new test network.
const INITIAL_BALANCE: &str = "1000000";

#[derive(clap::Args)]
pub struct InitOptions {
    /// Folder with the data of the node.
    dir: PathBuf,
    /// Wallet that becomes the validator.
    #[arg(long, required_unless_present = "validators")]
    wallet: Option<PathBuf>,
    /// Public key of another validator, from `kisinode wallet key`. Can be repeated.
    #[arg(long = "validator", value_name = "KUNCI")]
    validators: Vec<String>,
    /// Address that holds the starting balance. By default the wallet of the validator.
    #[arg(long, required_unless_present_any = ["wallet", "state"])]
    owner: Option<String>,
    /// Balances and nonces of an older network, from `kisinode export`.
    #[arg(long, conflicts_with = "owner")]
    state: Option<PathBuf>,
    /// Number of the network. A transaction counts on every network with the same number, so
    /// one that replaces another network needs a new one.
    #[arg(long, default_value_t = 5474)]
    chain_id: u64,
    /// Length of one slot in seconds.
    #[arg(long, default_value_t = 6)]
    slot_seconds: u64,
}

pub fn init(options: &InitOptions) -> Result<()> {
    let path = options.dir.join(GENESIS_FILE);
    ensure!(!path.exists(), "{} exists already", path.display());
    let owner = options.owner.as_deref().map(str::parse::<Address>);
    let owner = owner
        .transpose()
        .map_err(|error| anyhow!(error.explain()))?;
    let account = options.wallet.as_deref().map(wallet::open).transpose()?;
    let own_key = account.iter().map(|account| Ok(account.public_key()));
    let keys = options.validators.iter();
    let keys =
        keys.map(|key| genesis_file::key_from_text(key).context("the key of a validator is wrong"));
    let validators = own_key.chain(keys).collect::<Result<Vec<_>>>()?;

    let (balances, nonces) = match &options.state {
        Some(state) => {
            let accounts = Accounts::read(state)?;
            (accounts.balances()?, accounts.nonces()?)
        }
        None => {
            let owner = owner.or(account.map(|account| account.address()));
            let owner = owner.context("use --owner or --wallet")?;
            println!("Starting balance of {INITIAL_BALANCE} KISI for {owner}");
            (vec![(owner, INITIAL_BALANCE.parse()?)], Vec::new())
        }
    };
    let genesis = Genesis {
        chain_id: options.chain_id,
        start_time: unix_time().as_secs(),
        rules: Rules {
            slot_seconds: options.slot_seconds,
            ..Rules::default()
        },
        community_pool: community_pool(),
        validators,
        balances,
        nonces,
    };
    let json = genesis_file::to_json(&genesis)?;
    let count = genesis.validators.len();
    ChainSpec::new(genesis, vec![])?;
    std::fs::create_dir_all(&options.dir)?;
    std::fs::write(&path, json).with_context(|| format!("cannot write {}", path.display()))?;
    println!(
        "Made a test network with {count} validators in {}",
        options.dir.display()
    );
    Ok(())
}

/// An address without a key. Phase 5 adds rules for spending from it.
fn community_pool() -> Address {
    let hash = tagged_hash("KISI-v1/community-pool", &[]);
    Address::from_bytes(*hash.first_chunk().expect("a hash has 32 bytes"))
}

/// Runs a node of the public test network, which needs no preparation.
pub fn join(
    dir: &Path,
    wallet: Option<&Path>,
    listen: SocketAddr,
    rpc: Option<SocketAddr>,
    mut network: network::Config,
    start: Start,
    dashboard: Option<SocketAddr>,
) -> Result<()> {
    let public = public_network()?;
    let genesis = genesis_file::parse(public.genesis.get())?;
    let path = dir.join(GENESIS_FILE);
    if path.exists() {
        // An older file may be unreadable by now, which means the same
        let same = read_genesis(&path).is_ok_and(|found| found.hash() == genesis.hash());
        ensure!(
            same,
            "{} holds another network. Use another folder",
            dir.display()
        );
    } else {
        std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(&path, public.genesis.get()))
            .with_context(|| format!("cannot write {}", path.display()))?;
    }
    // A public node names the others itself, or it would try to reach itself
    if network.peers.is_empty() {
        network.peers = public.nodes;
    }
    run(dir, wallet, listen, rpc, network, start, dashboard)
}

fn read_genesis(path: &Path) -> Result<Genesis> {
    let json =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    genesis_file::parse(&json)
        .with_context(|| format!("the content of {} is wrong", path.display()))
}

/// The rules of the network in this folder. For the public one, new versions of
/// this program bring the upgrades with them.
fn read_spec(dir: &Path) -> Result<ChainSpec> {
    let genesis = read_genesis(&dir.join(GENESIS_FILE))?;
    let public = public_network()?;
    let path = dir.join(UPGRADES_FILE);
    let upgrades = if genesis.hash() == genesis_file::parse(public.genesis.get())?.hash() {
        genesis_file::parse_upgrades(public.upgrades.get())?
    } else if path.exists() {
        let json = std::fs::read_to_string(&path)?;
        genesis_file::parse_upgrades(&json)
            .with_context(|| format!("the content of {} is wrong", path.display()))?
    } else {
        Vec::new()
    };
    ChainSpec::new(genesis, upgrades)
        .with_context(|| format!("the content of {} is wrong", dir.display()))
}

pub fn open(dir: &Path) -> Result<Node> {
    let spec = read_spec(dir)?;
    Node::with_store(spec, Store::open(&dir.join(DATABASE_FILE))?)
}

pub fn run(
    dir: &Path,
    wallet: Option<&Path>,
    listen: SocketAddr,
    rpc: Option<SocketAddr>,
    network: network::Config,
    start: Start,
    dashboard: Option<SocketAddr>,
) -> Result<()> {
    let phrase = wallet.map(wallet::open_phrase).transpose()?;
    let account = || phrase.as_ref().map(|phrase| Account::new(phrase, 0, 0));
    let key = account().map(Account::into_key);
    // The dashboard signs with a copy of its own
    let dashboard = dashboard.map(|address| (address, account()));
    drop(phrase);
    let mut node = open(dir)?;
    println!("Newest block: {}", node.tip().height);
    prepare(&mut node, start)?;
    let total = node.validators().keys().len();
    if let Some(key) = key {
        node.vote_with(key, random())?;
        if dashboard::wants_to_stop(dir) {
            node.leave();
            println!(
                "This validator was told to stop, so it does not check in anymore. \
                 Start it again in the dashboard."
            );
        }
        if node.is_validator() {
            println!("This node is one of {total} validators.");
        } else {
            println!("This wallet does not vote yet. The node only follows for now.");
            println!("To become a validator: kisinode stake register --help");
        }
    } else {
        println!("Without the wallet of a validator, this node only follows {total} validators.");
    }
    let dashboard = dashboard.map(|(address, account)| (dir.to_owned(), account, address));
    tokio::runtime::Runtime::new()?.block_on(serve(node, listen, rpc, network, dashboard))
}

/// Tells the node which chain is the right one.
fn prepare(node: &mut Node, start: Start) -> Result<()> {
    let public = public_network()?;
    let is_public = node.genesis().hash() == genesis_file::parse(public.genesis.get())?.hash();
    let built_in = public.checkpoint.filter(|_| is_public);
    let now = unix_time().as_secs();
    let genesis = node.genesis();
    let slot = genesis.slot_at(now).unwrap_or(0);
    let trusted = trusted_slots(node.spec(), slot).saturating_mul(genesis.rules.slot_seconds);
    let tip_age = now.saturating_sub(genesis.slot_time(node.tip().slot));
    let is_fresh = built_in
        .as_ref()
        .is_some_and(|checkpoint| now.saturating_sub(checkpoint.seen) <= trusted);
    let built_in = built_in.map(|checkpoint| checkpoint.block.parse());
    let checkpoint = start.checkpoint.or(built_in.transpose()?);
    if let Some(checkpoint) = checkpoint {
        node.trust(checkpoint, false)
            .context("this folder does not hold the right chain. Use an empty one")?;
    }
    let has_blocks = node.tip().height > 0;
    if start.snapshot && has_blocks {
        println!("This folder has blocks already, so --snapshot changes nothing.");
    } else if start.snapshot {
        ensure!(
            start.checkpoint.is_some() || is_fresh,
            "this program is too old to know a recent block. Update it, or look one up at \
             https://kisiscan.kevincode.space/checkpoint and pass it with --checkpoint"
        );
        node.start_from_checkpoint();
        if let Some(checkpoint) = checkpoint {
            println!(
                "Asking others for the state after block {}.",
                checkpoint.height
            );
        }
    }
    let is_safe = start.checkpoint.is_some() || is_fresh;
    if has_blocks && tip_age > trusted && !is_safe {
        println!(
            "WARNING: this node was off for {} days. Validators that have left since then could \
             show it a false chain without losing anything. To be sure, look up a recent block at \
             https://kisiscan.kevincode.space/checkpoint and pass it with --checkpoint.",
            tip_age / 86_400
        );
    }
    Ok(())
}

async fn serve(
    node: Node,
    listen: SocketAddr,
    public: Option<SocketAddr>,
    network: network::Config,
    dashboard: Option<(PathBuf, Option<Account>, SocketAddr)>,
) -> Result<()> {
    let node = SharedNode::new(node);
    let bind = async |address: SocketAddr| {
        let listener = tokio::net::TcpListener::bind(address).await;
        listener.with_context(|| format!("cannot use the address {address}"))
    };
    let listener = bind(listen).await?;
    println!("API: http://{}", listener.local_addr()?);
    let local = api::router(node.clone()).merge(rpc::local_router(node.clone()));
    let server = axum::serve(listener, local);

    let public = match public {
        Some(address) => {
            let listener = bind(address).await?;
            println!("RPC: http://{}", listener.local_addr()?);
            Some(listener)
        }
        None => None,
    };
    // A task of its own, so that no failure of it reaches the node
    if let Some((dir, account, address)) = dashboard {
        tokio::spawn(dashboard::serve(node.clone(), dir, account, address));
    }
    let (shared, proxy_header) = (node.clone(), network.proxy_header.clone());
    let public = async {
        match public {
            Some(listener) => rpc::serve_public(shared, listener, proxy_header).await,
            None => std::future::pending().await,
        }
    };
    tokio::select! {
        result = server => result?,
        result = public => result?,
        result = network::run(node, network) => result?,
        () = asked_to_stop() => println!("Stopped."),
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
