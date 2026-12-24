use std::collections::{BTreeMap, BTreeSet};

use kisi_core::{
    Transaction,
    block::{Block, Header},
    crypto::{Hash, Signature},
};

use crate::message::{Hello, Message, NewBlock};

const VERSION: u16 = 2;

/// Blocks per request while catching up.
const BATCH: u8 = 16;
/// Ids or transactions per message. A thousand ids are 32 KB.
const MAX_IDS: usize = 1_000;
/// Transactions per answer. Each has at most 64 KB, but a normal one 2.5 KB.
const MAX_ANSWER_BYTES: usize = 128 * 1024;
/// Remembered ids per peer. Forgetting one only costs a repeated offer.
const MAX_KNOWN: usize = 10_000;
/// Invalid transactions a peer may send. Some are normal, because two nodes can
/// be a block apart. Recovers by one per second.
const MAX_BAD_TRANSACTIONS: u32 = 100;

const HELLO_TIMEOUT_MS: u64 = 10_000;
/// Pause before asking again for transactions that arrived in the wrong order.
const RETRY_WAITING_MS: u64 = 1_000;
/// After this, a transaction may be requested from someone else.
const TRANSACTION_TIMEOUT_MS: u64 = 5_000;
/// How long a peer may take for a block it claims to have. A 100 KB block needs
/// up to 5 seconds on a very bad connection, see docs/PHASE-0B.md.
const ANSWER_TIMEOUT_MS: u64 = 10_000;
/// Shows that a peer is alive, and how long messages take. Proxies also close
/// connections that are silent for about a minute.
const PING_EVERY_MS: u64 = 10_000;
const DEAD_AFTER_MS: u64 = 60_000;

/// Names one connection. Never reused.
pub type PeerId = u64;

/// What the engine needs from the node it runs in.
pub trait Chain {
    fn genesis(&self) -> Hash;
    fn tip(&self) -> &Header;
    /// A block with all transactions, or `None` if it is not available.
    fn block(&self, height: u64) -> anyhow::Result<Option<Block>>;
    /// Every block from this height up to the tip is available.
    fn first_block(&self) -> anyhow::Result<u64>;
    /// The tip with its signature, or `None` if there is only block 0.
    fn signed_tip(&self) -> anyhow::Result<Option<(Header, Signature)>>;
    /// Checks that a validator signed this header, and that it is not from the
    /// future. Says nothing about the blocks before it.
    fn check_signature(&self, header: &Header, signature: &Signature) -> Result<(), ImportError>;
    /// Like `check_signature`, but the header also has to follow the tip.
    fn check_header(&self, header: &Header, signature: &Signature) -> Result<(), ImportError>;
    /// Checks and stores the block after the tip.
    fn import(&mut self, block: &Block) -> Result<(), ImportError>;

    /// A transaction that waits for a block.
    fn waiting(&self, id: &Hash) -> Option<&Transaction>;
    /// Earlier transactions of a sender come before later ones.
    fn waiting_ids(&self) -> Vec<Hash>;
    /// Ids of transactions that started waiting since the last call.
    fn take_new_transactions(&mut self) -> Vec<Hash>;
    fn submit(&mut self, tx: Transaction) -> anyhow::Result<TransactionVerdict>;
}

#[derive(Debug)]
pub enum ImportError {
    /// No honest node would send this.
    Invalid(String),
    /// Belongs to another branch of the chain.
    OtherBranch,
    /// The storage failed. The node has to stop.
    Storage(anyhow::Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionVerdict {
    Accepted,
    /// Known, outdated, or no room for it.
    NotNeeded,
    /// An earlier transaction of the same sender has not arrived yet.
    TooEarly,
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "almost every output is a message, so boxing them would save nothing"
)]
pub enum Output {
    Send(PeerId, Message),
    Disconnect(PeerId, DisconnectReason),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisconnectReason {
    OtherNetwork,
    OtherVersion,
    /// Connected to ourselves, or a second time to the same node.
    Duplicate,
    Timeout,
    /// The peer follows another branch. Phase 4 decides which one wins.
    OtherBranch,
    /// The peer broke the protocol or sent something invalid.
    Misbehaved(String),
}

/// Keeps one node in step with its peers.
pub struct Engine {
    node: [u8; 16],
    peers: BTreeMap<PeerId, Peer>,
    /// Blocks being downloaded to catch up.
    download: Option<Download>,
    /// A new block that still lacks some transactions.
    assembly: Option<Assembly>,
    /// Transactions on their way, and when to give up on them. Keeps the node
    /// from requesting the same one from every peer that offers it.
    requested: BTreeMap<Hash, u64>,
    /// Tip that the peers were told about.
    announced: Hash,
    output: Vec<Output>,
}

struct Peer {
    outgoing: bool,
    /// Node id from its Hello. `None` until that arrives.
    node: Option<[u8; 16]>,
    /// Highest block it has proven to have.
    height: u64,
    /// Oldest block it had when it connected.
    first_block: u64,
    /// When to ask for all its waiting transactions. Happens only while this node
    /// is up to date, since it cannot judge them otherwise.
    ask_waiting: Option<u64>,
    /// Transactions that it has, so there is no point in offering them.
    known: BTreeSet<Hash>,
    connected_at: u64,
    last_heard: u64,
    next_ping: u64,
    /// When the ping was sent that has no answer yet.
    ping_sent: Option<u64>,
    /// Milliseconds that the last ping took, there and back.
    latency: Option<u64>,
    bad_transactions: u32,
    bad_since: u64,
}

struct Download {
    peer: PeerId,
    next: u64,
    last: u64,
    deadline: u64,
}

struct Assembly {
    peer: PeerId,
    header: Header,
    signature: Signature,
    transactions: Vec<Option<Transaction>>,
    deadline: u64,
}

/// Stops handling a message. `Storage` stops the whole node.
enum Failure {
    Peer(DisconnectReason),
    Storage(anyhow::Error),
}

impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Self {
        Self::Storage(error)
    }
}

impl From<ImportError> for Failure {
    fn from(error: ImportError) -> Self {
        match error {
            ImportError::Invalid(reason) => Self::Peer(DisconnectReason::Misbehaved(reason)),
            ImportError::OtherBranch => Self::Peer(DisconnectReason::OtherBranch),
            ImportError::Storage(error) => Self::Storage(error),
        }
    }
}

fn misbehaved(reason: &str) -> Failure {
    Failure::Peer(DisconnectReason::Misbehaved(reason.into()))
}

/// All methods take the time in milliseconds from any fixed starting point, and
/// return what the caller has to do. An error means that the storage failed.
impl Engine {
    /// `node` has to be random. See [`Hello::node`].
    pub fn new(node: [u8; 16], chain: &impl Chain) -> Self {
        Self {
            node,
            peers: BTreeMap::new(),
            download: None,
            assembly: None,
            requested: BTreeMap::new(),
            announced: chain.tip().id(),
            output: Vec::new(),
        }
    }

    /// Number of peers that have introduced themselves.
    pub fn peer_count(&self) -> usize {
        self.peers.values().filter(|p| p.node.is_some()).count()
    }

    /// Milliseconds that a message to each peer and its answer take together.
    /// Leaves out peers that were not measured yet.
    pub fn latencies(&self) -> impl Iterator<Item = (PeerId, u64)> {
        let peers = self.peers.iter();
        peers.filter_map(|(id, peer)| Some((*id, peer.latency?)))
    }

    /// Whether some peer has blocks that this node lacks. A validator must not
    /// propose then, because its block would start another branch.
    pub fn is_behind(&self, chain: &impl Chain) -> bool {
        let height = chain.tip().height;
        self.peers.values().any(|peer| peer.height > height)
    }

    /// Highest block that any peer has proven to have. Tells how far a node that
    /// catches up still has to go.
    pub fn best_height(&self) -> u64 {
        let heights = self.peers.values().map(|peer| peer.height);
        heights.max().unwrap_or(0)
    }

    /// `outgoing` tells whether this node opened the connection.
    pub fn connected(
        &mut self,
        id: PeerId,
        outgoing: bool,
        chain: &impl Chain,
        now: u64,
    ) -> anyhow::Result<Vec<Output>> {
        let peer = Peer {
            outgoing,
            node: None,
            height: 0,
            first_block: 0,
            ask_waiting: Some(now),
            known: BTreeSet::new(),
            connected_at: now,
            last_heard: now,
            next_ping: now,
            ping_sent: None,
            latency: None,
            bad_transactions: 0,
            bad_since: now,
        };
        self.peers.insert(id, peer);
        let hello = Hello {
            version: VERSION,
            genesis: chain.genesis(),
            node: self.node,
            tip: chain.signed_tip()?,
            first_block: chain.first_block()?,
        };
        self.send(id, Message::Hello(hello));
        Ok(std::mem::take(&mut self.output))
    }

    pub fn disconnected(
        &mut self,
        id: PeerId,
        chain: &mut impl Chain,
        now: u64,
    ) -> anyhow::Result<Vec<Output>> {
        self.forget(id);
        self.advance(chain, now)
    }

    /// Handles the raw bytes of one message.
    pub fn received(
        &mut self,
        id: PeerId,
        bytes: &[u8],
        chain: &mut impl Chain,
        now: u64,
    ) -> anyhow::Result<Vec<Output>> {
        // Messages may still arrive after the engine has dropped a peer
        if let Some(peer) = self.peers.get_mut(&id) {
            peer.last_heard = now;
            let result = Message::decode(bytes)
                .ok_or_else(|| misbehaved("unreadable message"))
                .and_then(|message| self.handle(id, message, chain, now));
            match result {
                Ok(()) => {}
                Err(Failure::Peer(reason)) => self.disconnect(id, reason),
                Err(Failure::Storage(error)) => return Err(error),
            }
        }
        self.advance(chain, now)
    }

    /// Has to be called several times per second. Spreads whatever the node
    /// itself has added since, and notices peers that no longer answer.
    pub fn tick(&mut self, chain: &mut impl Chain, now: u64) -> anyhow::Result<Vec<Output>> {
        let mut late: BTreeSet<PeerId> = BTreeSet::new();
        for (id, peer) in &mut self.peers {
            let silence = now.saturating_sub(peer.last_heard);
            let waited = now.saturating_sub(peer.connected_at);
            if silence > DEAD_AFTER_MS || (peer.node.is_none() && waited > HELLO_TIMEOUT_MS) {
                late.insert(*id);
            } else if peer.node.is_some() && peer.ping_sent.is_none() && now >= peer.next_ping {
                peer.next_ping = now + PING_EVERY_MS;
                peer.ping_sent = Some(now);
                self.output.push(Output::Send(*id, Message::Ping));
            }
            let recovered = now.saturating_sub(peer.bad_since) / 1_000;
            peer.bad_transactions = peer
                .bad_transactions
                .saturating_sub(recovered.try_into().unwrap_or(u32::MAX));
            peer.bad_since += recovered * 1_000;
        }
        let requests = self.requested.len();
        self.requested.retain(|_, deadline| now <= *deadline);
        if self.requested.len() < requests {
            // Someone else may still have what did not arrive
            let peers = self.peers.values_mut();
            peers.for_each(|peer| peer.ask_waiting = Some(now));
        }
        let download = self.download.as_ref().map(|d| (d.peer, d.deadline));
        let assembly = self.assembly.as_ref().map(|a| (a.peer, a.deadline));
        for (peer, deadline) in download.into_iter().chain(assembly) {
            if now > deadline {
                late.insert(peer);
            }
        }
        for id in late {
            self.disconnect(id, DisconnectReason::Timeout);
        }
        self.advance(chain, now)
    }

    fn send(&mut self, id: PeerId, message: Message) {
        self.output.push(Output::Send(id, message));
    }

    fn disconnect(&mut self, id: PeerId, reason: DisconnectReason) {
        self.forget(id);
        self.output.push(Output::Disconnect(id, reason));
    }

    fn forget(&mut self, id: PeerId) {
        self.peers.remove(&id);
        self.download.take_if(|download| download.peer == id);
        self.assembly.take_if(|assembly| assembly.peer == id);
    }

    fn peer(&mut self, id: PeerId) -> &mut Peer {
        self.peers.get_mut(&id).expect("checked in received")
    }

    fn handle(
        &mut self,
        id: PeerId,
        message: Message,
        chain: &mut impl Chain,
        now: u64,
    ) -> Result<(), Failure> {
        if let Message::Hello(hello) = message {
            return self.on_hello(id, &hello, chain);
        }
        if self.peer(id).node.is_none() {
            return Err(misbehaved("no introduction"));
        }
        match message {
            Message::Hello(_) => unreachable!("handled above"),
            Message::Ping => self.send(id, Message::Pong),
            Message::Pong => {
                let peer = self.peer(id);
                if let Some(sent) = peer.ping_sent.take() {
                    peer.latency = Some(now.saturating_sub(sent));
                }
            }
            Message::GetBlocks { from, count } => {
                let end = from.saturating_add(count.min(BATCH).into());
                for height in from..end {
                    match chain.block(height)? {
                        Some(block) => self.send(id, Message::Block(block)),
                        None => break,
                    }
                }
            }
            Message::Block(block) => self.on_block(id, &block, chain, now)?,
            Message::NewBlock(announcement) => self.on_new_block(id, announcement, chain, now)?,
            Message::GetBlockTransactions { height, positions } => {
                if let Some(block) = chain.block(height)? {
                    let transactions = positions
                        .iter()
                        .map(|position| block.transactions.get(usize::from(*position)).cloned())
                        .collect::<Option<Vec<_>>>()
                        .filter(|found| found.len() <= block.transactions.len())
                        .ok_or_else(|| misbehaved("asked for impossible transactions"))?;
                    let answer = Message::BlockTransactions {
                        height,
                        transactions,
                    };
                    self.send(id, answer);
                }
            }
            Message::BlockTransactions {
                height,
                transactions,
            } => self.on_block_transactions(id, height, transactions, chain)?,
            Message::GetWaiting => {
                let ids = chain.waiting_ids();
                for some in ids.chunks(MAX_IDS) {
                    self.send(id, Message::HaveTransactions(some.to_vec()));
                }
                remember(&mut self.peer(id).known, ids);
            }
            Message::HaveTransactions(ids) => {
                if ids.len() > MAX_IDS {
                    return Err(misbehaved("too many ids"));
                }
                if self.is_behind(chain) {
                    self.peer(id).ask_waiting = Some(now);
                } else {
                    let wanted: Vec<Hash> = ids
                        .iter()
                        .filter(|id| {
                            chain.waiting(id).is_none() && !self.requested.contains_key(*id)
                        })
                        .copied()
                        .collect();
                    if !wanted.is_empty() {
                        let deadline = now + TRANSACTION_TIMEOUT_MS;
                        self.requested
                            .extend(wanted.iter().map(|id| (*id, deadline)));
                        self.send(id, Message::GetTransactions(wanted));
                    }
                }
                remember(&mut self.peer(id).known, ids);
            }
            Message::GetTransactions(ids) => {
                if ids.len() > MAX_IDS {
                    return Err(misbehaved("too many ids"));
                }
                self.send_transactions(id, &ids, chain);
            }
            Message::Transactions(transactions) => {
                for tx in transactions {
                    let hash = tx.body.id();
                    self.requested.remove(&hash);
                    remember(&mut self.peer(id).known, [hash]);
                    match chain.submit(tx)? {
                        TransactionVerdict::Accepted | TransactionVerdict::NotNeeded => {}
                        TransactionVerdict::TooEarly => {
                            self.peer(id).ask_waiting = Some(now + RETRY_WAITING_MS);
                        }
                        TransactionVerdict::Invalid => self.peer(id).bad_transactions += 1,
                    }
                }
                if self.peer(id).bad_transactions > MAX_BAD_TRANSACTIONS {
                    return Err(misbehaved("too many invalid transactions"));
                }
            }
        }
        Ok(())
    }

    fn on_hello(&mut self, id: PeerId, hello: &Hello, chain: &impl Chain) -> Result<(), Failure> {
        if hello.version != VERSION {
            return Err(Failure::Peer(DisconnectReason::OtherVersion));
        }
        if hello.genesis != chain.genesis() {
            return Err(Failure::Peer(DisconnectReason::OtherNetwork));
        }
        if self.peer(id).node.is_some() {
            return Err(misbehaved("introduced itself twice"));
        }
        if hello.node == self.node {
            return Err(Failure::Peer(DisconnectReason::Duplicate));
        }
        let other = self.peers.iter().find(|(_, p)| p.node == Some(hello.node));
        if let Some((other, other_outgoing)) = other.map(|(id, p)| (*id, p.outgoing)) {
            // Two nodes that call each other at the same moment must agree on
            // which connection to keep, or both get closed. The one that the
            // node with the smaller id has opened survives
            let outgoing = self.peer(id).outgoing;
            let preferred = outgoing == (self.node < hello.node);
            if outgoing == other_outgoing || !preferred {
                return Err(Failure::Peer(DisconnectReason::Duplicate));
            }
            self.disconnect(other, DisconnectReason::Duplicate);
        }
        if let Some((header, signature)) = &hello.tip {
            chain.check_signature(header, signature)?;
        }
        let peer = self.peer(id);
        peer.node = Some(hello.node);
        peer.height = hello.tip.as_ref().map_or(0, |(header, _)| header.height);
        peer.first_block = hello.first_block;
        Ok(())
    }

    /// A block that was requested with [`Message::GetBlocks`].
    fn on_block(
        &mut self,
        id: PeerId,
        block: &Block,
        chain: &mut impl Chain,
        now: u64,
    ) -> Result<(), Failure> {
        let expected = self
            .download
            .as_mut()
            .filter(|download| download.peer == id && download.next == block.header.height);
        let Some(download) = expected else {
            // Leftover of a download that another source has made obsolete
            return Ok(());
        };
        download.next += 1;
        download.deadline = now + ANSWER_TIMEOUT_MS;
        if download.next > download.last {
            self.download = None;
        }
        // The same block may have arrived as an announcement in the meantime
        if block.header.height > chain.tip().height {
            chain.import(block)?;
        }
        Ok(())
    }

    fn on_new_block(
        &mut self,
        id: PeerId,
        new: NewBlock,
        chain: &mut impl Chain,
        now: u64,
    ) -> Result<(), Failure> {
        let height = new.header.height;
        let ours = chain.tip().height;
        if height <= ours {
            let peer = self.peer(id);
            // Nothing depends on this claim, since it is not ahead
            peer.height = peer.height.max(height);
            return Ok(());
        }
        let next = height == ours + 1;
        if next {
            chain.check_header(&new.header, &new.signature)?;
        } else {
            chain.check_signature(&new.header, &new.signature)?;
        }
        let peer = self.peer(id);
        peer.height = peer.height.max(height);
        remember(&mut peer.known, new.transactions.iter().copied());
        // Anything else is downloaded in order, see `catch_up`
        if !next || self.assembly.is_some() || self.download.is_some() {
            return Ok(());
        }

        let transactions: Vec<_> = new
            .transactions
            .iter()
            .map(|id| chain.waiting(id).cloned())
            .collect();
        let missing: Vec<u16> = (0..)
            .zip(&transactions)
            .filter(|(_, tx)| tx.is_none())
            .map(|(position, _)| position)
            .collect();
        self.assembly = Some(Assembly {
            peer: id,
            header: new.header,
            signature: new.signature,
            transactions,
            deadline: now + ANSWER_TIMEOUT_MS,
        });
        if missing.is_empty() {
            self.finish_assembly(chain)
        } else {
            let request = Message::GetBlockTransactions {
                height,
                positions: missing,
            };
            self.send(id, request);
            Ok(())
        }
    }

    fn on_block_transactions(
        &mut self,
        id: PeerId,
        height: u64,
        transactions: Vec<Transaction>,
        chain: &mut impl Chain,
    ) -> Result<(), Failure> {
        let expected = self
            .assembly
            .as_mut()
            .filter(|assembly| assembly.peer == id && assembly.header.height == height);
        let Some(assembly) = expected else {
            return Ok(());
        };
        let mut gaps = assembly.transactions.iter_mut().filter(|tx| tx.is_none());
        for tx in transactions {
            let gap = gaps
                .next()
                .ok_or_else(|| misbehaved("more transactions than requested"))?;
            *gap = Some(tx);
        }
        if gaps.next().is_some() {
            return Err(misbehaved("fewer transactions than requested"));
        }
        self.finish_assembly(chain)
    }

    fn finish_assembly(&mut self, chain: &mut impl Chain) -> Result<(), Failure> {
        let Some(assembly) = self.assembly.take() else {
            return Ok(());
        };
        let transactions: Vec<Transaction> = assembly.transactions.into_iter().flatten().collect();
        // An id does not cover the signature. The sender may have signed the same
        // transaction twice, and this node may hold the other version. Then
        // `advance` downloads the whole block, because the peer is still ahead
        if !assembly.header.commits_to(&transactions) {
            return Ok(());
        }
        let block = Block {
            header: assembly.header,
            transactions,
            signature: assembly.signature,
        };
        if block.header.height > chain.tip().height {
            chain.import(&block)?;
        }
        Ok(())
    }

    fn send_transactions(&mut self, to: PeerId, ids: &[Hash], chain: &impl Chain) {
        let (mut answer, mut bytes) = (Vec::new(), 0);
        for tx in ids.iter().filter_map(|id| chain.waiting(id)) {
            bytes += tx.encode().len();
            answer.push(tx.clone());
            if bytes >= MAX_ANSWER_BYTES {
                self.send(to, Message::Transactions(std::mem::take(&mut answer)));
                bytes = 0;
            }
        }
        if !answer.is_empty() {
            self.send(to, Message::Transactions(answer));
        }
    }

    /// Does whatever the current situation allows, and returns all output.
    fn advance(&mut self, chain: &mut impl Chain, now: u64) -> anyhow::Result<Vec<Output>> {
        self.announce(chain, now)?;
        self.catch_up(chain, now);
        Ok(std::mem::take(&mut self.output))
    }

    fn announce(&mut self, chain: &mut impl Chain, now: u64) -> anyhow::Result<()> {
        // Until then, blocks are old news and transactions cannot be judged
        if self.is_behind(chain) {
            return Ok(());
        }
        for (id, peer) in &mut self.peers {
            if peer.node.is_some() && peer.ask_waiting.take_if(|at| *at <= now).is_some() {
                self.output.push(Output::Send(*id, Message::GetWaiting));
            }
        }
        let new_transactions = chain.take_new_transactions();
        let tip = chain.tip().id();
        if tip != self.announced {
            self.announced = tip;
            let height = chain.tip().height;
            if let Some(block) = chain.block(height)? {
                let message = Message::NewBlock(NewBlock::from(&block));
                for (id, peer) in &mut self.peers {
                    if peer.node.is_some() && peer.height < height {
                        self.output.push(Output::Send(*id, message.clone()));
                    }
                }
            }
        }
        for (id, peer) in &mut self.peers {
            let news: Vec<Hash> = new_transactions
                .iter()
                .filter(|tx| !peer.known.contains(*tx))
                .copied()
                .collect();
            if peer.node.is_some() && !news.is_empty() {
                for some in news.chunks(MAX_IDS) {
                    let message = Message::HaveTransactions(some.to_vec());
                    self.output.push(Output::Send(*id, message));
                }
                remember(&mut peer.known, news);
            }
        }
        Ok(())
    }

    /// Requests the next blocks if some peer has more than this node.
    fn catch_up(&mut self, chain: &impl Chain, now: u64) {
        if self.download.is_some() || self.assembly.is_some() {
            return;
        }
        let height = chain.tip().height;
        let useful = |peer: &Peer| peer.height > height && peer.first_block <= height + 1;
        let useful = self.peers.iter().filter(|(_, peer)| useful(peer));
        let Some((&id, peer)) = useful.max_by_key(|(_, peer)| peer.height) else {
            return;
        };
        let last = peer.height.min(height + u64::from(BATCH));
        self.download = Some(Download {
            peer: id,
            next: height + 1,
            last,
            deadline: now + ANSWER_TIMEOUT_MS,
        });
        let count = (last - height) as u8;
        self.send(
            id,
            Message::GetBlocks {
                from: height + 1,
                count,
            },
        );
    }
}

fn remember(known: &mut BTreeSet<Hash>, ids: impl IntoIterator<Item = Hash>) {
    if known.len() > MAX_KNOWN {
        known.clear();
    }
    known.extend(ids);
}
