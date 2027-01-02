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
use kisi_net::{DisconnectReason, Engine, MAX_MESSAGE_LEN, Output, PeerId};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpListener, TcpStream},
    sync::{OwnedSemaphorePermit, Semaphore, mpsc},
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

use crate::{
    Node, SharedNode,
    load::{Backlog, Load, Outgoing},
    random,
    rpc::limit::{WIDER, household, neighborhood},
    unix_time,
};

/// Every browser of the network may keep a connection to a public server.
const MAX_INCOMING: usize = 500;
/// Of those, from one address, or one /64 of IPv6, which is usually one customer.
const MAX_PER_ADDRESS: usize = 20;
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
        link: mpsc::Sender<Outgoing>,
        load: Arc<Load>,
    },
    /// The permit is for one of the places of this address.
    Received(PeerId, Vec<u8>, OwnedSemaphorePermit),
    Disconnected(PeerId),
    Tick,
}

/// Shared by all connection tasks.
#[derive(Clone)]
struct Hub {
    events: mpsc::Sender<Event>,
    next_id: Arc<AtomicU64>,
    banned: Arc<Mutex<BTreeMap<IpAddr, Instant>>>,
    /// How many incoming connections each address has.
    incoming: Arc<Mutex<BTreeMap<IpAddr, usize>>>,
    /// What each address demands from this node.
    loads: Arc<Mutex<BTreeMap<IpAddr, Arc<Load>>>>,
}

/// Runs until the storage fails. Prints the address it listens on.
///
/// Also makes validators vote, and a validator that is alone produce blocks. So
/// this is needed even without any connections.
pub async fn run(node: SharedNode, config: Config) -> Result<()> {
    node.set_network(0, 0, !config.peers.is_empty());
    let (events, receiver) = mpsc::channel(256);
    let hub = Hub {
        events,
        next_id: Arc::default(),
        banned: Arc::default(),
        incoming: Arc::default(),
        loads: Arc::default(),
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
        link: mpsc::Sender<Outgoing>,
        name: String,
        ip: Option<IpAddr>,
        load: Arc<Load>,
    }
    let started = Instant::now();
    let mut peers: BTreeMap<PeerId, Peer> = BTreeMap::new();
    let mut engine = Engine::new(random(), true, &ChainView::at(&mut node.lock(), 0));
    let mut waiting_for_peers = node.is_syncing();
    let mut log = Log::new(&node.lock());

    let backlog = Backlog::default();
    let mut last_tick = Instant::now();
    let mut next = None;

    while let Some(mut event) = next.take().or_else(|| events.blocking_recv()) {
        // The turn of the node itself does not wait behind what peers have sent
        if matches!(event, Event::Tick) {
            last_tick = Instant::now();
        } else if last_tick.elapsed() > TICK {
            last_tick = Instant::now();
            next = Some(std::mem::replace(&mut event, Event::Tick));
        }
        let now = started.elapsed().as_millis() as u64;
        let mut guard = node.lock();
        let began = Instant::now();
        let mut chain = ChainView::at(&mut guard, unix_time().as_secs());
        let mut sender = None;
        let output = match event {
            Event::Connected {
                id,
                outgoing,
                name,
                ip,
                link,
                load,
            } => {
                let peer = Peer {
                    link,
                    name,
                    ip,
                    load,
                };
                peers.insert(id, peer);
                engine.connected(id, outgoing, &chain, now)?
            }
            Event::Received(id, bytes, _place) => {
                let output = engine.received(id, &bytes, &mut chain, now)?;
                // What the node needs is not at the expense of whoever has brought it
                let spent = if engine.was_useful() {
                    Duration::ZERO
                } else {
                    began.elapsed()
                };
                let load = peers.get(&id).map(|peer| peer.load.clone());
                sender = load.map(|load| (id, load, spent));
                output
            }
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
        node.set_network(
            engine.peer_count(),
            engine.private_peers(),
            behind || waiting_for_peers,
        );
        let mut answers = 0;
        for action in output {
            match action {
                Output::Send(id, message) => {
                    let failed = peers.get(&id).is_some_and(|peer| {
                        let bytes = message.encode();
                        if sender.as_ref().is_some_and(|(sender, ..)| *sender == id) {
                            answers += bytes.len();
                        }
                        let outgoing = backlog.add(bytes, &peer.load);
                        outgoing.is_none_or(|outgoing| peer.link.try_send(outgoing).is_err())
                    });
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
                            banned.insert(subscriber(ip), Instant::now() + BAN);
                            drop(banned);
                            // Its other connections report themselves as closed
                            let is_same = |other: IpAddr| subscriber(other) == subscriber(ip);
                            peers.retain(|_, peer| !peer.ip.is_some_and(is_same));
                        }
                    }
                }
            }
        }
        if let Some((_, load, spent)) = sender {
            load.charge(spent, answers, Instant::now());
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
        // Without a proxy, the address is known before anything is read
        let direct = match &proxy_header {
            None if !is_shared(address.ip()) => match hub.take_place(address.ip()) {
                Some(place) => Some(place),
                None => continue,
            },
            _ => None,
        };
        // Closed at once if there is no room, so that they try somebody else
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let hub = hub.clone();
        let proxy_header = proxy_header.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let _direct = direct;
            let mut forwarded = None;
            let _ = socket.set_nodelay(true);
            // Strangers may share an address of the own network, so it names nobody
            let mut ip = Some(address.ip()).filter(|ip| !is_shared(*ip));
            let check = |request: &Request, response: Response| {
                if let Some(header) = &proxy_header {
                    ip = address_in(request.headers(), header);
                }
                if ip.is_some_and(|ip| hub.is_banned(ip)) {
                    return Err(refusal(StatusCode::FORBIDDEN));
                }
                if let (Some(_), Some(ip)) = (&proxy_header, ip) {
                    forwarded = hub.take_place(ip);
                    if forwarded.is_none() {
                        return Err(refusal(StatusCode::TOO_MANY_REQUESTS));
                    }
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

/// The address that a proxy wrote into this header. Of a list, only the last entry is
/// from the proxy. Anything before it may come from the visitor.
pub(crate) fn address_in(headers: &HeaderMap, header: &HeaderName) -> Option<IpAddr> {
    let value = headers.get_all(header).iter().next_back()?;
    let last = value.to_str().ok()?.rsplit(',').next()?;
    last.trim().parse().ok()
}

/// What limits and bans count as one: an IPv4 address, or a /64 of IPv6.
fn subscriber(ip: IpAddr) -> IpAddr {
    household(ip)
}

/// Addresses of the own machine and network, which many may share.
pub(crate) fn is_shared(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            let [first, second, ..] = ip.octets();
            let carrier = first == 100 && (64..128).contains(&second);
            ip.is_loopback() || ip.is_private() || ip.is_link_local() || carrier
        }
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// One of the incoming connections of an address, until it is dropped.
struct Place {
    incoming: Arc<Mutex<BTreeMap<IpAddr, usize>>>,
    address: IpAddr,
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut incoming = self.incoming.lock().expect("no code panics with this lock");
        if let Some(count) = incoming.get_mut(&self.address) {
            *count -= 1;
            if *count == 0 {
                incoming.remove(&self.address);
            }
        }
    }
}

fn refusal(status: StatusCode) -> ErrorResponse {
    let mut response = ErrorResponse::new(None);
    *response.status_mut() = status;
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
        let until = banned.get(&subscriber(ip));
        until.is_some_and(|until| *until > Instant::now())
    }

    /// Connections of unknown addresses count for themselves.
    fn load_of(&self, ip: Option<IpAddr>) -> Arc<Load> {
        let Some(ip) = ip else {
            return Arc::default();
        };
        let mut loads = self.loads.lock().expect("no code panics with this lock");
        // Whoever connects again is not done with what it owes
        let now = Instant::now();
        loads.retain(|_, load| Arc::strong_count(load) > 1 || !load.is_forgettable(now));
        loads.entry(subscriber(ip)).or_default().clone()
    }

    /// `None` if this address has all that it may.
    fn take_place(&self, ip: IpAddr) -> Option<Place> {
        let address = subscriber(ip);
        let mut incoming = self.incoming.lock().expect("no code panics with this lock");
        let wide = neighborhood(address);
        let near = incoming
            .iter()
            .filter(|(other, _)| neighborhood(**other) == wide);
        let near = near.map(|(_, count)| count).sum::<usize>();
        if wide.is_some() && near >= MAX_PER_ADDRESS * WIDER as usize {
            return None;
        }
        let count = incoming.entry(address).or_default();
        (*count < MAX_PER_ADDRESS).then(|| {
            *count += 1;
            Place {
                incoming: self.incoming.clone(),
                address,
            }
        })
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
        let (link, mut queue) = mpsc::channel(MAX_QUEUED);
        let load = self.load_of(ip);
        let connected = Event::Connected {
            id,
            outgoing,
            name,
            ip,
            link,
            load: load.clone(),
        };
        // Fails only while the node shuts down
        if self.events.send(connected).await.is_err() {
            return;
        }
        let (mut sink, mut stream) = socket.split();
        let write = async {
            while let Some(mut message) = queue.recv().await {
                // Counts until it is sent
                let frame = Frame::Binary(std::mem::take(&mut message.bytes).into());
                if !matches!(timeout(WRITE_TIMEOUT, sink.send(frame)).await, Ok(Ok(()))) {
                    break;
                }
            }
        };
        let read = async {
            while let Some(Ok(frame)) = stream.next().await {
                let bytes = match frame {
                    Frame::Binary(bytes) => bytes.into(),
                    // Answered by the library
                    Frame::Ping(_) | Frame::Pong(_) => continue,
                    Frame::Text(_) | Frame::Close(_) | Frame::Frame(_) => break,
                };
                let Some(place) = load.turn().await else {
                    break;
                };
                let received = Event::Received(id, bytes, place);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_addresses_that_many_share() {
        let shared = |text: &str| is_shared(text.parse().unwrap());
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.0.1",
            "100.64.0.1",
            "100.127.255.255",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
        ] {
            assert!(shared(ip), "{ip}");
        }
        for ip in ["203.0.113.1", "100.63.0.1", "100.128.0.1", "2001:db8::1"] {
            assert!(!shared(ip), "{ip}");
        }
    }
}
