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
use kisi_chain::{ChainView, Fault, Storage, hex};
use kisi_net::{DisconnectReason, Engine, MAX_MESSAGE_LEN, Message, Output, PeerId};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpListener, TcpStream},
    sync::{Semaphore, mpsc},
    time::timeout,
};
use tokio_tungstenite::{
    WebSocketStream, accept_hdr_async_with_config, connect_async_with_config,
    tungstenite::{
        Message as Frame,
        handshake::server::{ErrorResponse, Request, Response},
        http::{HeaderMap, HeaderName, StatusCode},
        protocol::WebSocketConfig,
    },
};

use crate::{Node, SharedNode, random, unix_time};

/// Every browser of the network may keep a connection to a public server.
const MAX_INCOMING: usize = 500;
/// Messages that may wait for a slow peer. Enough for a full batch of blocks, or
/// for all votes of two slots.
const MAX_QUEUED: usize = 160;
const TICK: Duration = Duration::from_millis(100);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(60);
/// How long a node that misbehaved cannot connect again.
const BAN: Duration = Duration::from_secs(600);
/// How long the node counts as catching up while it still looks for others.
const STARTUP_GRACE: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Default)]
pub struct Config {
    /// Where to accept connections, if at all.
    pub listen: Option<SocketAddr>,
    /// Nodes to stay connected to, such as `ws://192.168.1.5:5475` or
    /// `wss://example.com`.
    pub peers: Vec<String>,
    /// Set if all connections come from a reverse proxy, which names the real
    /// address in this header. Without one, anybody could claim any address.
    pub proxy_header: Option<HeaderName>,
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
///
/// Also makes validators vote, and a validator that is alone produce blocks. So
/// this is needed even without any connections.
pub async fn run(node: SharedNode, config: Config) -> Result<()> {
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
            .with_context(|| format!("cannot use the address {address}"))?;
        println!("P2P: ws://{}", listener.local_addr()?);
        tokio::spawn(accept(listener, config.proxy_header, hub.clone()));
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
    let mut engine = Engine::new(random(), true, &ChainView::at(&mut node.lock(), 0));
    let mut waiting_for_peers = node.is_syncing();
    let mut log = Log::new(&node.lock());

    while let Some(event) = events.blocking_recv() {
        let now = started.elapsed().as_millis() as u64;
        let mut guard = node.lock();
        let mut chain = ChainView::at(&mut guard, unix_time().as_secs());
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
                    println!("Disconnected from {}.", peer.name);
                }
                engine.disconnected(id, &mut chain, now)?
            }
            Event::Tick => engine.tick(&mut chain, now)?,
        };
        let behind = engine.is_behind(&chain);
        log.update(&mut guard, behind)?;
        node.announce(&guard);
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
                        println!(
                            "Closed the connection to {}: {}",
                            peer.name,
                            explain(&reason)
                        );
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

/// Tells the operator what happens on the chain.
struct Log {
    height: u64,
    outdated: bool,
    voting: bool,
    listening: bool,
    /// Whether it waits for a snapshot, and how much of it was there last time.
    arrived: Option<f64>,
}

impl Log {
    fn new(node: &Node) -> Self {
        Self {
            height: node.tip().height,
            outdated: false,
            voting: node.is_validator(),
            listening: false,
            arrived: node.arrived(),
        }
    }

    fn update(&mut self, node: &mut Node, behind: bool) -> Result<()> {
        let arrived = node.arrived();
        if arrived != self.arrived {
            if let Some(share) = arrived {
                println!("{:.0}% of the state has arrived.", share * 100.0);
            } else if node.store().first_block()? > 1 {
                println!("The state after block {} is complete.", node.tip().height);
            } else {
                println!("Nobody has this state, so this node checks all blocks instead.");
            }
            self.arrived = arrived;
        }
        let tip = node.tip();
        // Thousands of old blocks would only hide everything else
        if tip.height > self.height && !behind {
            println!("Block {} is final: {}", tip.height, hex(&tip.id()));
            self.height = tip.height;
        }
        // While it catches up, others are elected in every block or so
        if node.is_validator() != self.voting && !behind {
            self.voting = !self.voting;
            println!(
                "{}",
                if self.voting {
                    "This node is an active validator now."
                } else {
                    "This node is no longer an active validator."
                }
            );
        }
        if node.is_listening() != self.listening && !behind {
            self.listening = !self.listening;
            println!(
                "{}",
                if self.listening {
                    "This data folder has never voted, so the node only listens for one and a half hours. \
                 If another machine still uses this wallet, both could be punished."
                } else {
                    "Done listening. This node votes from now on."
                }
            );
        }
        if node.is_outdated() && !self.outdated {
            println!("UPDATE THIS PROGRAM: the network follows new rules that it does not know.");
            self.outdated = true;
        }
        for fault in node.take_faults() {
            match fault {
                Fault::DoubleVote {
                    validator, first, ..
                } => println!(
                    "CHEATED: validator {validator} has voted for two different blocks at height {} in slot {}.",
                    first.ballot.height, first.ballot.slot
                ),
                Fault::SameKey => {
                    node.stop_voting()?;
                    println!(
                        "STOPPED: another machine votes with the same wallet. This node does not \
                         vote anymore, so that you do not lose a part of your stake. Turn one \
                         of them off, then start this node again."
                    );
                }
                Fault::InvalidBlock {
                    validator,
                    slot,
                    reason,
                } => println!(
                    "Validator {validator} has proposed a wrong block in slot {slot}: {reason}."
                ),
            }
        }
        Ok(())
    }
}

fn explain(reason: &DisconnectReason) -> String {
    match reason {
        DisconnectReason::OtherNetwork => "that node belongs to another network.".into(),
        DisconnectReason::OtherVersion => "the version of the protocol is different.".into(),
        DisconnectReason::Duplicate => "already connected to the same node.".into(),
        DisconnectReason::Timeout => "it does not answer.".into(),
        DisconnectReason::OtherBranch => {
            "its final blocks are different. If this happens with all others, this folder holds \
             a false chain, and you need an empty one."
                .into()
        }
        DisconnectReason::OtherRules => {
            "it follows other rules. One of the two programs has to be updated.".into()
        }
        DisconnectReason::Misbehaved(detail) => format!("it broke the rules ({detail})."),
    }
}

/// A message is a single frame, so both limits are the same.
fn websocket_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE_LEN))
        .max_frame_size(Some(MAX_MESSAGE_LEN))
}

async fn accept(listener: TcpListener, proxy_header: Option<HeaderName>, hub: Hub) {
    let slots = Arc::new(Semaphore::new(MAX_INCOMING));
    loop {
        let Ok((socket, address)) = listener.accept().await else {
            // Usually out of file descriptors. Give others time to close some
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        };
        // Closed at once if there is no room, so that they try somebody else
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let hub = hub.clone();
        let proxy_header = proxy_header.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let _ = socket.set_nodelay(true);
            let mut ip = Some(address.ip());
            let check = |request: &Request, response: Response| {
                if let Some(header) = &proxy_header {
                    ip = address_in(request.headers(), header);
                }
                if ip.is_some_and(|ip| hub.is_banned(ip)) {
                    return Err(forbidden());
                }
                Ok(response)
            };
            let handshake = accept_hdr_async_with_config(socket, check, Some(websocket_config()));
            if let Ok(Ok(socket)) = timeout(HANDSHAKE_TIMEOUT, handshake).await {
                let name = ip.map_or_else(|| address.to_string(), |ip| ip.to_string());
                hub.connection(socket, false, name, ip).await;
            }
        });
    }
}

/// The address that a proxy wrote into this header.
pub(crate) fn address_in(headers: &HeaderMap, header: &HeaderName) -> Option<IpAddr> {
    let value = headers.get(header)?;
    value.to_str().ok()?.trim().parse().ok()
}

fn forbidden() -> ErrorResponse {
    let mut response = ErrorResponse::new(None);
    *response.status_mut() = StatusCode::FORBIDDEN;
    response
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
                println!("Cannot connect to {url} yet: {error:#}. Trying again.");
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
        .context("no answer")??;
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
