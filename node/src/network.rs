//! Connections to other nodes over WebSocket.
//!
//! All decisions are made by [`kisi_net::Engine`] on one thread. The tasks here
//! only move bytes between it and the sockets.

use std::{
    collections::BTreeMap,
    net::{IpAddr, SocketAddr},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use kisi_core::{
    Transaction,
    block::{Block, Header},
    crypto::{Hash, Signature},
    ledger::{BlockError, InvalidTransaction, verify_header, verify_proposer},
};
use kisi_net::{
    Chain, DisconnectReason, Engine, ImportError, MAX_MESSAGE_LEN, Message, Output, PeerId,
    TransactionVerdict,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpListener, TcpStream},
    sync::{Semaphore, mpsc},
    time::timeout,
};
use tokio_tungstenite::{
    WebSocketStream, accept_async_with_config, connect_async_with_config,
    tungstenite::{Message as Frame, protocol::WebSocketConfig},
};

use crate::{Node, SharedNode, SubmitError, random, unix_time};

const MAX_INCOMING: usize = 64;
/// Messages that may wait for a slow peer. More than one full batch of blocks.
const MAX_QUEUED: usize = 64;
const TICK: Duration = Duration::from_millis(100);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(60);
/// How long a node that misbehaved cannot connect again.
const BAN: Duration = Duration::from_secs(600);
/// A validator waits this long after starting to hear about newer blocks, before
/// it dares to propose one.
const STARTUP_GRACE: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Default)]
pub struct Config {
    /// Where to accept connections, if at all.
    pub listen: Option<SocketAddr>,
    /// Nodes to stay connected to, such as `ws://example.com:5475`.
    pub peers: Vec<String>,
}

enum Event {
    Connected {
        id: PeerId,
        outgoing: bool,
        /// For the log.
        name: String,
        ip: Option<IpAddr>,
        /// Dropping this closes the connection.
        link: mpsc::Sender<Message>,
    },
    Received(PeerId, Vec<u8>),
    Disconnected(PeerId),
    Tick,
}

/// Shared by all connection tasks.
#[derive(Clone)]
struct Hub {
    events: mpsc::Sender<Event>,
    next_id: Arc<AtomicU64>,
    banned: Arc<Mutex<BTreeMap<IpAddr, Instant>>>,
}

/// Runs until the storage fails. Prints the address it listens on.
pub async fn run(node: SharedNode, config: Config) -> Result<()> {
    if config.listen.is_none() && config.peers.is_empty() {
        return std::future::pending().await;
    }
    node.set_network(0, !config.peers.is_empty());
    let (events, receiver) = mpsc::channel(256);
    let hub = Hub {
        events,
        next_id: Arc::default(),
        banned: Arc::default(),
    };
    if let Some(address) = config.listen {
        let listener = TcpListener::bind(address)
            .await
            .with_context(|| format!("tidak bisa memakai alamat {address}"))?;
        println!("P2P: ws://{}", listener.local_addr()?);
        tokio::spawn(accept(listener, hub.clone()));
    }
    for peer in config.peers {
        tokio::spawn(stay_connected(peer, hub.clone()));
    }
    let ticks = hub.events.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(TICK);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        while ticks.send(Event::Tick).await.is_ok() {
            interval.tick().await;
        }
    });
    // Signatures and storage take milliseconds, which is too long for the
    // threads that serve the sockets
    tokio::task::spawn_blocking(move || decide(&node, receiver, &hub.banned)).await?
}

/// Feeds events to the engine and carries out what it decides.
fn decide(
    node: &SharedNode,
    mut events: mpsc::Receiver<Event>,
    banned: &Mutex<BTreeMap<IpAddr, Instant>>,
) -> Result<()> {
    struct Peer {
        link: mpsc::Sender<Message>,
        name: String,
        ip: Option<IpAddr>,
    }
    let started = Instant::now();
    let mut peers: BTreeMap<PeerId, Peer> = BTreeMap::new();
    let mut engine = Engine::new(random(), &ChainView::now(&mut node.lock()));
    let mut waiting_for_peers = node.is_syncing();

    while let Some(event) = events.blocking_recv() {
        let now = started.elapsed().as_millis() as u64;
        let mut guard = node.lock();
        let mut chain = ChainView::now(&mut guard);
        let output = match event {
            Event::Connected {
                id,
                outgoing,
                name,
                ip,
                link,
            } => {
                peers.insert(id, Peer { link, name, ip });
                engine.connected(id, outgoing, &chain, now)?
            }
            Event::Received(id, bytes) => engine.received(id, &bytes, &mut chain, now)?,
            Event::Disconnected(id) => {
                if let Some(peer) = peers.remove(&id) {
                    println!("Terputus dari {}.", peer.name);
                }
                engine.disconnected(id, &mut chain, now)?
            }
            Event::Tick => engine.tick(&mut chain, now)?,
        };
        let behind = engine.is_behind(&chain);
        drop(guard);

        waiting_for_peers &= engine.peer_count() == 0 && started.elapsed() < STARTUP_GRACE;
        node.set_network(engine.peer_count(), behind || waiting_for_peers);
        for action in output {
            match action {
                Output::Send(id, message) => {
                    let failed = peers
                        .get(&id)
                        .is_some_and(|peer| peer.link.try_send(message).is_err());
                    if failed {
                        // Too slow, or already gone. Closing the link makes the
                        // connection report itself as disconnected
                        peers.remove(&id);
                    }
                }
                Output::Disconnect(id, reason) => {
                    if let Some(peer) = peers.remove(&id) {
                        println!("Koneksi {} ditutup: {}", peer.name, explain(&reason));
                        if let (Some(ip), DisconnectReason::Misbehaved(_)) = (peer.ip, &reason) {
                            let mut banned = banned.lock().expect("no code panics with this lock");
                            banned.retain(|_, until| *until > Instant::now());
                            banned.insert(ip, Instant::now() + BAN);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn explain(reason: &DisconnectReason) -> String {
    match reason {
        DisconnectReason::OtherNetwork => "node itu milik jaringan lain.".into(),
        DisconnectReason::OtherVersion => "versi protokolnya berbeda.".into(),
        DisconnectReason::Duplicate => "sudah terhubung ke node yang sama.".into(),
        DisconnectReason::Timeout => "tidak menjawab.".into(),
        DisconnectReason::OtherBranch => "rantainya bercabang dari rantai node ini.".into(),
        DisconnectReason::Misbehaved(detail) => format!("melanggar aturan ({detail})."),
    }
}

/// A message is a single frame, so both limits are the same.
fn websocket_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE_LEN))
        .max_frame_size(Some(MAX_MESSAGE_LEN))
}

async fn accept(listener: TcpListener, hub: Hub) {
    let slots = Arc::new(Semaphore::new(MAX_INCOMING));
    loop {
        let slot = slots.clone().acquire_owned().await;
        let slot = slot.expect("the semaphore is never closed");
        let Ok((socket, address)) = listener.accept().await else {
            // Usually out of file descriptors. Give others time to close some
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        };
        if hub.is_banned(address.ip()) {
            continue;
        }
        let hub = hub.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let _ = socket.set_nodelay(true);
            let handshake = accept_async_with_config(socket, Some(websocket_config()));
            if let Ok(Ok(socket)) = timeout(HANDSHAKE_TIMEOUT, handshake).await {
                hub.connection(socket, false, address.to_string(), Some(address.ip()))
                    .await;
            }
        });
    }
}

async fn stay_connected(url: String, hub: Hub) {
    let mut delay = Duration::from_secs(1);
    let mut reported = false;
    loop {
        match dial(&url).await {
            Ok(socket) => {
                reported = false;
                let connected = Instant::now();
                hub.connection(socket, true, url.clone(), None).await;
                if connected.elapsed() > MAX_RETRY_DELAY {
                    delay = Duration::from_secs(1);
                }
            }
            Err(error) if !reported => {
                println!("Belum bisa terhubung ke {url}: {error:#}. Terus dicoba.");
                reported = true;
            }
            Err(_) => {}
        }
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(MAX_RETRY_DELAY);
    }
}

async fn dial(url: &str) -> Result<WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>> {
    let connecting = connect_async_with_config(url, Some(websocket_config()), true);
    let (socket, _) = timeout(HANDSHAKE_TIMEOUT, connecting)
        .await
        .context("tidak menjawab")??;
    Ok(socket)
}

impl Hub {
    fn is_banned(&self, ip: IpAddr) -> bool {
        let banned = self.banned.lock().expect("no code panics with this lock");
        banned.get(&ip).is_some_and(|until| *until > Instant::now())
    }

    /// Serves one connection until either side closes it.
    async fn connection<S: AsyncRead + AsyncWrite + Unpin>(
        &self,
        socket: WebSocketStream<S>,
        outgoing: bool,
        name: String,
        ip: Option<IpAddr>,
    ) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (link, mut queue) = mpsc::channel::<Message>(MAX_QUEUED);
        let connected = Event::Connected {
            id,
            outgoing,
            name,
            ip,
            link,
        };
        // Fails only while the node shuts down
        if self.events.send(connected).await.is_err() {
            return;
        }
        let (mut sink, mut stream) = socket.split();
        let write = async {
            while let Some(message) = queue.recv().await {
                let frame = Frame::Binary(message.encode().into());
                if !matches!(timeout(WRITE_TIMEOUT, sink.send(frame)).await, Ok(Ok(()))) {
                    break;
                }
            }
        };
        let read = async {
            while let Some(Ok(frame)) = stream.next().await {
                let received = match frame {
                    Frame::Binary(bytes) => Event::Received(id, bytes.into()),
                    // Answered by the library
                    Frame::Ping(_) | Frame::Pong(_) => continue,
                    Frame::Text(_) | Frame::Close(_) | Frame::Frame(_) => break,
                };
                if self.events.send(received).await.is_err() {
                    break;
                }
            }
        };
        tokio::select! {
            () = write => {}
            () = read => {}
        }
        let _ = timeout(Duration::from_secs(1), sink.close()).await;
        let _ = self.events.send(Event::Disconnected(id)).await;
    }
}

/// A node at one moment in time, as the network engine sees it.
pub struct ChainView<'a> {
    node: &'a mut Node,
    /// Unix time in seconds.
    now: u64,
}

impl<'a> ChainView<'a> {
    pub fn now(node: &'a mut Node) -> Self {
        Self::at(node, unix_time().as_secs())
    }

    pub fn at(node: &'a mut Node, now: u64) -> Self {
        Self { node, now }
    }

    fn check_time(&self, header: &Header) -> Result<(), ImportError> {
        // One slot of tolerance, since no two clocks agree exactly
        let current = self.node.genesis().slot_at(self.now).unwrap_or(0);
        if header.slot > current + 1 {
            return Err(ImportError::Invalid("block from the future".into()));
        }
        Ok(())
    }
}

fn import_error(error: BlockError) -> ImportError {
    match error {
        BlockError::Storage(error) => ImportError::Storage(error),
        BlockError::WrongParent => ImportError::OtherBranch,
        error => ImportError::Invalid(error.to_string()),
    }
}

impl Chain for ChainView<'_> {
    fn genesis(&self) -> Hash {
        self.node.genesis().hash()
    }

    fn tip(&self) -> &Header {
        self.node.tip()
    }

    fn block(&self, height: u64) -> Result<Option<Block>> {
        if height > self.node.tip().height {
            return Ok(None);
        }
        self.node.store().block(height)
    }

    fn signed_tip(&self) -> Result<Option<(Header, Signature)>> {
        let tip = self.node.tip();
        let signature = self.node.store().signature(tip.height)?;
        Ok(signature.map(|signature| (tip.clone(), signature)))
    }

    fn check_signature(&self, header: &Header, signature: &Signature) -> Result<(), ImportError> {
        self.check_time(header)?;
        verify_proposer(self.node.genesis(), header, signature).map_err(import_error)
    }

    fn check_header(&self, header: &Header, signature: &Signature) -> Result<(), ImportError> {
        self.check_time(header)?;
        let node = &self.node;
        verify_header(node.genesis(), node.tip(), header, signature).map_err(import_error)
    }

    fn import(&mut self, block: &Block) -> Result<(), ImportError> {
        self.check_time(&block.header)?;
        self.node.import(block).map_err(import_error)
    }

    fn waiting(&self, id: &Hash) -> Option<&Transaction> {
        self.node.waiting_transaction(id)
    }

    fn waiting_ids(&self) -> Vec<Hash> {
        self.node.waiting_ids()
    }

    fn take_new_transactions(&mut self) -> Vec<Hash> {
        self.node.mempool().take_new()
    }

    fn submit(&mut self, tx: Transaction) -> Result<TransactionVerdict> {
        use InvalidTransaction as Invalid;
        match self.node.submit(tx) {
            Ok(_) => Ok(TransactionVerdict::Accepted),
            Err(SubmitError::Invalid(Invalid::NonceTooHigh { .. })) => {
                Ok(TransactionVerdict::TooEarly)
            }
            // Happens to honest nodes that are a block ahead or behind
            Err(SubmitError::Invalid(
                Invalid::NonceTooLow { .. } | Invalid::InsufficientBalance,
            ))
            | Err(SubmitError::Pool(_)) => Ok(TransactionVerdict::NotNeeded),
            Err(SubmitError::Invalid(_) | SubmitError::TooLargeForBlock) => {
                Ok(TransactionVerdict::Invalid)
            }
            Err(SubmitError::Storage(error)) => Err(error),
        }
    }
}
