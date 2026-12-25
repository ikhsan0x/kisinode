use std::collections::{BTreeMap, BTreeSet, VecDeque};

use kisi_core::{
    Transaction,
    block::{Block, Header},
    consensus::{Certificate, Vote},
    crypto::{Hash, sha3_256},
    state::{Entry, Outline},
};

use crate::message::{Hello, Message, NewBlock, NewProposal};

const VERSION: u16 = 3;
/// The version with [`Message::HaveVotes`]. See [`Hello::node`].
const OFFERS_VOTES: u8 = 4;
/// The version with [`Message::GetSnapshot`].
const HAS_SNAPSHOTS: u8 = 5;
const NEWEST: [u8; 4] = [b'k', b'v', b'0', HAS_SNAPSHOTS];

/// Most blocks per request while catching up. Every node keeps the certificates
/// of the heights that this divides, so a request always ends at one of them.
pub const BATCH: u64 = 16;
/// Ids or transactions per message. A thousand ids are 32 KB.
const MAX_IDS: usize = 1_000;
/// Transactions per answer. Each has at most 64 KB, but a normal one 2.5 KB.
const MAX_ANSWER_BYTES: usize = 128 * 1024;
/// Remembered ids per peer. Forgetting one only costs a repeated offer.
const MAX_KNOWN: usize = 10_000;
/// Messages that may wait until this node has the block before. Enough for two
/// slots with all votes of 32 validators.
const MAX_EARLY: usize = 256;
/// Proposals and votes that this node waits for. Far more than there can be.
const MAX_WANTED: usize = 1_000;
/// Invalid transactions a peer may send. Some are normal, because two nodes can
/// be a block apart. Recovers by one per second.
const MAX_BAD_TRANSACTIONS: u32 = 100;

const HELLO_TIMEOUT_MS: u64 = 10_000;
/// Pause before asking again for transactions that arrived in the wrong order.
const RETRY_WAITING_MS: u64 = 1_000;
/// After this, a transaction may be requested from someone else.
const TRANSACTION_TIMEOUT_MS: u64 = 5_000;
/// The same for a proposal or vote, which is needed soon.
const VOTE_TIMEOUT_MS: u64 = 1_000;
/// How long a peer may take for a block it claims to have. A 100 KB block needs
/// up to 5 seconds on a very bad connection, see docs/PHASE-0B.md.
const ANSWER_TIMEOUT_MS: u64 = 10_000;
/// The same for a part of a snapshot. The other node may have to read its whole state
/// first.
const PIECE_TIMEOUT_MS: u64 = 30_000;
/// How long to look for somebody with the snapshot before going on without.
const GIVE_UP_AFTER_MS: u64 = 15_000;
/// Shows that a peer is alive, and how long messages take. Proxies also close
/// connections that are silent for about a minute.
const PING_EVERY_MS: u64 = 10_000;
const DEAD_AFTER_MS: u64 = 60_000;
/// The same for a connection to a node that has just connected again, which it
/// would hardly do if the old one still worked.
const DOUBTED_AFTER_MS: u64 = 5_000;

/// Names one connection. Never reused.
pub type PeerId = u64;

/// What the engine needs from the node it runs in.
pub trait Chain {
    fn genesis(&self) -> Hash;
    /// Fingerprint of the rules that apply now.
    fn rules(&self) -> Hash;
    /// Whether another node may be right to follow the rules with this
    /// fingerprint. While an upgrade starts, both the old and the new ones are fine.
    fn accepts_rules(&self, rules: &Hash) -> bool;
    fn tip(&self) -> &Header;
    fn header(&self, height: u64) -> anyhow::Result<Option<Header>>;
    /// A block with all transactions, or `None` if it is not available.
    fn block(&self, height: u64) -> anyhow::Result<Option<Block>>;
    /// One of the newest blocks, or one that is being decided.
    fn block_with_id(&self, id: &Hash) -> anyhow::Result<Option<Block>>;
    /// Every block from this height up to the tip is available.
    fn first_block(&self) -> anyhow::Result<u64>;
    /// Newest block that comes with a certificate, or `None` without any.
    fn certified_tip(&self) -> anyhow::Result<Option<(Header, Certificate)>>;
    fn certificate(&self, height: u64) -> anyhow::Result<Option<Certificate>>;
    /// Checks that the validators have accepted this block, and that it is not
    /// from the future. Says nothing about the blocks before it.
    fn check_final(
        &mut self,
        header: &Header,
        certificate: &Certificate,
    ) -> Result<(), ImportError>;
    /// Checks and stores the block after the tip. It is known to be final.
    fn import(
        &mut self,
        block: &Block,
        certificate: Option<&Certificate>,
    ) -> Result<(), ImportError>;

    /// Called several times per second. `behind` tells whether other nodes have
    /// blocks that this one lacks, and `connected` whether there are any.
    fn tick(&mut self, behind: bool, connected: bool) -> anyhow::Result<()>;

    /// Whether this node has the newest block that it was told about by its user.
    fn is_anchored(&self) -> bool;
    /// Somebody has other final blocks. One of the two is on a false chain.
    fn doubt(&mut self);
    /// The block whose state this node wants instead of the blocks before it.
    fn wanted_snapshot(&self) -> Option<Hash>;
    /// What it still needs for that, apart from what was requested already.
    fn next_piece(&self, requested: &BTreeSet<Piece>) -> Option<Piece>;
    /// These check what has arrived. The last part changes the tip of the chain.
    fn add_outline(&mut self, header: Header, outline: Outline) -> Result<(), ImportError>;
    fn add_part(&mut self, number: u32, entries: Vec<Entry>) -> Result<(), ImportError>;
    /// Nobody has the snapshot, so the node has to start with the first block.
    fn give_up_snapshot(&mut self);
    /// An own snapshot for somebody else, or `None` if this node does not have it.
    fn snapshot(&mut self, block: &Hash) -> anyhow::Result<Option<(Header, Outline)>>;
    fn snapshot_part(&mut self, block: &Hash, number: u32) -> anyhow::Result<Option<Vec<Entry>>>;

    /// Checks everything about a proposal that does not need its transactions.
    fn check_proposal(&self, new: &NewProposal) -> Result<Relevance, ImportError>;
    /// Handles a proposal that passed `check_proposal`, with its block.
    fn consider(&mut self, new: NewProposal, block: Block) -> anyhow::Result<()>;
    fn vote(&mut self, vote: Vote) -> Result<Relevance, ImportError>;
    /// The current proposal and votes, for a validator that has just connected.
    fn round(&self) -> Vec<Message>;
    /// Own proposals and votes since the last call.
    fn take_outbox(&mut self) -> Vec<Message>;

    /// A transaction that waits for a block.
    fn waiting(&self, id: &Hash) -> Option<&Transaction>;
    /// Earlier transactions of a sender come before later ones.
    fn waiting_ids(&self) -> Vec<Hash>;
    /// Ids of transactions that started waiting since the last call.
    fn take_new_transactions(&mut self) -> Vec<Hash>;
    fn submit(&mut self, tx: Transaction) -> anyhow::Result<TransactionVerdict>;
}

/// Something that a node needs to start from a snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Piece {
    Outline,
    Part(u32),
}

#[derive(Debug)]
pub enum ImportError {
    /// No honest node would send this.
    Invalid(String),
    /// Does not fit to the blocks of this node, although it is final. Must never
    /// happen unless a third of the validators cheat.
    OtherBranch,
    /// Follows rules that this node does not know.
    OtherRules,
    /// Decided by validators that were elected after the tip of this node. Nobody can
    /// tell yet whether it is final.
    UnknownValidators,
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

/// What to do with a proposal or vote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relevance {
    /// Valid and new, so others may need it too.
    New,
    NotNeeded,
    /// About the block after the next one. Matters soon.
    Early,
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
    /// The peer has other final blocks. See [`ImportError::OtherBranch`].
    OtherBranch,
    /// One of the two nodes has to be updated.
    OtherRules,
    /// The peer broke the protocol or sent something invalid.
    Misbehaved(String),
}

/// Keeps one node in step with its peers.
pub struct Engine {
    node: [u8; 16],
    /// See [`Hello::votes`].
    votes: bool,
    peers: BTreeMap<PeerId, Peer>,
    /// Blocks being downloaded to catch up.
    download: Option<Download>,
    /// Parts of a snapshot on their way, and when to give up on them.
    pieces: BTreeMap<PeerId, (Piece, u64)>,
    /// Since when nobody has the snapshot that this node wants.
    in_vain_since: Option<u64>,
    /// A new block and a proposal that still lack some transactions.
    new_block: Option<Assembly<NewBlock>>,
    proposal: Option<Assembly<NewProposal>>,
    /// Block of the last proposal that was passed on, even if it is invalid. Others
    /// may still ask for its transactions, and must not think that nobody answers.
    passed_on: Option<Block>,
    /// Proposals and votes that need the next block first, and the height of this
    /// node when the last one came.
    early: Vec<(PeerId, Message)>,
    early_height: u64,
    /// Valid proposals and votes on the next block by hash, for those who ask, and
    /// the height they were collected at.
    relayed: BTreeMap<Hash, Message>,
    relayed_height: u64,
    /// Those that were not offered to anyone yet.
    new_votes: Vec<Hash>,
    /// Hashes of all proposals and votes that have arrived, valid or not.
    seen: BTreeSet<Hash>,
    wanted: BTreeMap<Hash, Wanted>,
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
    /// Highest block it says it has, although this node does not know the validators
    /// who decided on it. Good enough to ask for the blocks before that one.
    claim: u64,
    /// Whether it has sent blocks that this node was missing.
    has_helped: bool,
    /// Oldest block it had when it connected.
    first_block: u64,
    /// When to ask for all its waiting transactions. Happens only while this node
    /// is up to date, since it cannot judge them otherwise.
    ask_waiting: Option<u64>,
    /// Whether it wants proposals and votes.
    votes: bool,
    /// Whether it prefers to choose from the votes of others by their hash.
    offers: bool,
    /// Whether it may have the snapshot that this node wants.
    snapshots: bool,
    /// Proposals and votes that it can still ask for.
    offered: BTreeSet<Hash>,
    /// Transactions, proposals and votes that it has, so there is no point in
    /// sending them.
    known: BTreeSet<Hash>,
    connected_at: u64,
    last_heard: u64,
    next_ping: u64,
    /// When the same node tried to connect again. `None` as soon as it is heard
    /// on this connection.
    doubted: Option<u64>,
    /// When the ping was sent that has no answer yet.
    ping_sent: Option<u64>,
    /// Milliseconds that the last ping took, there and back.
    latency: Option<u64>,
    bad_transactions: u32,
    bad_since: u64,
}

/// A proposal or vote that was offered, but has not arrived yet.
struct Wanted {
    /// Who else has it.
    others: Vec<PeerId>,
    deadline: u64,
}

struct Download {
    peer: PeerId,
    /// Headers of the blocks that still have to arrive, and the proof for them.
    /// `None` until that arrives.
    proven: Option<(VecDeque<Header>, Certificate)>,
    deadline: u64,
}

/// A block whose transactions are being collected. `T` is the message that
/// announced it.
struct Assembly<T> {
    peer: PeerId,
    announced: T,
    id: Hash,
    transactions: Vec<Option<Transaction>>,
    /// Whether all of them were requested, instead of only the missing ones.
    everything: bool,
    deadline: u64,
}

/// A message that names the transactions of a block.
trait Announcement {
    fn parts(&self) -> (&Header, &[Hash]);
}

impl Announcement for NewBlock {
    fn parts(&self) -> (&Header, &[Hash]) {
        (&self.header, &self.transactions)
    }
}

impl Announcement for NewProposal {
    fn parts(&self) -> (&Header, &[Hash]) {
        (&self.header, &self.transactions)
    }
}

impl<T: Announcement> Assembly<T> {
    /// Starts with the transactions that this node already has.
    fn new(peer: PeerId, announced: T, chain: &impl Chain, now: u64) -> Self {
        let (header, ids) = announced.parts();
        Self {
            peer,
            id: header.id(),
            transactions: ids.iter().map(|id| chain.waiting(id).cloned()).collect(),
            everything: false,
            deadline: now + ANSWER_TIMEOUT_MS,
            announced,
        }
    }

    /// Fills the gaps with an answer from the peer. Returns whether it fits.
    ///
    /// It may belong to an earlier request, since the same block can come as a
    /// proposal, again as the proposal of a later slot, and as a final block. So an
    /// answer that does not fit is nobody's fault. If the right one never comes, the
    /// deadline takes care of it.
    fn fill(&mut self, answer: Vec<Transaction>) -> bool {
        let gaps = self.transactions.iter_mut().filter(|tx| tx.is_none());
        let gaps: Vec<_> = gaps.collect();
        let fits = gaps.len() == answer.len();
        if fits {
            let filled = gaps.into_iter().zip(answer);
            filled.for_each(|(gap, tx)| *gap = Some(tx));
        }
        fits
    }

    /// The finished block, or the positions of the transactions to ask for.
    fn collect(&mut self) -> Result<Result<Block, Vec<u16>>, Failure> {
        let header = self.announced.parts().0;
        let transactions: Vec<_> = self.transactions.iter().flatten().cloned().collect();
        if transactions.len() == self.transactions.len() {
            if header.commits_to(&transactions) {
                return Ok(Ok(Block {
                    header: header.clone(),
                    transactions,
                }));
            }
            // An id does not cover the signature. The sender may have signed the
            // same transaction twice, and this node may hold the other version
            if self.everything {
                return Err(misbehaved("the block has other transactions"));
            }
            self.everything = true;
            self.transactions.fill(None);
        }
        let positions = (0..).zip(&self.transactions);
        let missing = positions.filter(|(_, tx)| tx.is_none());
        Ok(Err(missing.map(|(i, _)| i).collect()))
    }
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
            ImportError::OtherRules => Self::Peer(DisconnectReason::OtherRules),
            // Blocks come in the order of the elections, so this one was not asked for
            ImportError::UnknownValidators => misbehaved("blocks of unknown validators"),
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
    /// `node` has to be random. See [`Hello::node`] and [`Hello::votes`].
    pub fn new(mut node: [u8; 16], votes: bool, chain: &impl Chain) -> Self {
        node[12..].copy_from_slice(&NEWEST);
        Self {
            node,
            votes,
            peers: BTreeMap::new(),
            download: None,
            pieces: BTreeMap::new(),
            in_vain_since: None,
            new_block: None,
            proposal: None,
            passed_on: None,
            early: Vec::new(),
            early_height: 0,
            relayed: BTreeMap::new(),
            relayed_height: 0,
            new_votes: Vec::new(),
            seen: BTreeSet::new(),
            wanted: BTreeMap::new(),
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

    /// Whether some peer has blocks that this node lacks. Nothing it could propose
    /// or decide matters then.
    pub fn is_behind(&self, chain: &impl Chain) -> bool {
        let height = chain.tip().height;
        let ahead = |peer: &Peer| peer.height.max(peer.claim) > height;
        !chain.is_anchored() || self.peers.values().any(ahead)
    }

    /// The same, but only believes what was proven, or claimed by somebody whose
    /// earlier claims were true. A validator stops proposing because of this, so
    /// nobody may cause it without a reason.
    fn is_surely_behind(&self, chain: &impl Chain) -> bool {
        let height = chain.tip().height;
        let ahead = |peer: &Peer| {
            let claim = if peer.has_helped { peer.claim } else { 0 };
            peer.height.max(claim) > height
        };
        !chain.is_anchored() || self.peers.values().any(ahead)
    }

    /// Highest block that any peer has, as far as this node knows. Tells how far a
    /// node that catches up still has to go.
    pub fn best_height(&self) -> u64 {
        let heights = self.peers.values().map(|peer| peer.height.max(peer.claim));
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
            claim: 0,
            has_helped: false,
            first_block: 0,
            votes: false,
            offers: false,
            snapshots: false,
            offered: BTreeSet::new(),
            ask_waiting: Some(now),
            known: BTreeSet::new(),
            connected_at: now,
            last_heard: now,
            next_ping: now,
            doubted: None,
            ping_sent: None,
            latency: None,
            bad_transactions: 0,
            bad_since: now,
        };
        self.peers.insert(id, peer);
        let hello = Hello {
            version: VERSION,
            genesis: chain.genesis(),
            rules: chain.rules(),
            node: self.node,
            votes: self.votes,
            tip: chain.certified_tip()?,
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
            peer.doubted = None;
            match Message::decode(bytes) {
                Some(message) => self.try_to_handle(id, message, chain, now)?,
                None => {
                    let reason = DisconnectReason::Misbehaved("unreadable message".into());
                    self.disconnect(id, reason);
                }
            }
        }
        self.advance(chain, now)
    }

    /// Handles a message and drops the peer if there is something wrong with it.
    fn try_to_handle(
        &mut self,
        id: PeerId,
        message: Message,
        chain: &mut impl Chain,
        now: u64,
    ) -> anyhow::Result<()> {
        match self.handle(id, message, chain, now) {
            Ok(()) => {}
            Err(Failure::Peer(reason)) => {
                if reason == DisconnectReason::OtherBranch {
                    chain.doubt();
                }
                self.disconnect(id, reason);
            }
            Err(Failure::Storage(error)) => return Err(error),
        }
        Ok(())
    }

    /// Has to be called several times per second. Spreads whatever the node
    /// itself has added since, and notices peers that no longer answer.
    pub fn tick(&mut self, chain: &mut impl Chain, now: u64) -> anyhow::Result<Vec<Output>> {
        let mut late: BTreeSet<PeerId> = BTreeSet::new();
        for (id, peer) in &mut self.peers {
            let silence = now.saturating_sub(peer.last_heard);
            let waited = now.saturating_sub(peer.connected_at);
            let doubted = peer.doubted.map_or(0, |since| now.saturating_sub(since));
            if silence > DEAD_AFTER_MS
                || doubted > DOUBTED_AFTER_MS
                || (peer.node.is_none() && waited > HELLO_TIMEOUT_MS)
            {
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
        // Once there is a block at this height, honest peers forget the others, and
        // cannot answer anymore
        let height = chain.tip().height;
        self.new_block
            .take_if(|assembly| assembly.announced.header.height <= height);
        self.proposal
            .take_if(|assembly| assembly.announced.header.height <= height);
        let deadlines = [
            self.download.as_ref().map(|d| (d.peer, d.deadline)),
            self.new_block.as_ref().map(|a| (a.peer, a.deadline)),
            self.proposal.as_ref().map(|a| (a.peer, a.deadline)),
        ];
        let pieces = self.pieces.iter();
        let pieces = pieces.map(|(peer, (_, deadline))| (*peer, *deadline));
        for (peer, deadline) in deadlines.into_iter().flatten().chain(pieces) {
            if now > deadline {
                late.insert(peer);
            }
        }
        for id in late {
            self.disconnect(id, DisconnectReason::Timeout);
        }
        self.forget_old_votes(chain);
        self.offer_votes();
        self.ask_again_for_votes(now);
        let behind = self.is_surely_behind(chain);
        chain.tick(behind, self.peer_count() > 0)?;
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
        self.pieces.remove(&id);
        self.new_block.take_if(|assembly| assembly.peer == id);
        self.proposal.take_if(|assembly| assembly.peer == id);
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
            return self.on_hello(id, &hello, chain, now);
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
            Message::GetBlocks { from } => self.send_blocks(id, from, chain)?,
            Message::Headers {
                headers,
                certificate,
            } => self.on_headers(id, headers, certificate, chain, now)?,
            Message::Block(block) => self.on_block(id, &block, chain, now)?,
            Message::NewBlock(new) => self.on_new_block(id, new, chain, now)?,
            Message::Proposal(ref new) => {
                self.has_arrived(id, &message);
                match chain.check_proposal(new)? {
                    Relevance::New => self.on_proposal(id, new.clone(), chain, now)?,
                    Relevance::Early => self.keep_for_later(id, message, chain),
                    Relevance::NotNeeded => {}
                }
            }
            Message::Vote(ref vote) => {
                self.has_arrived(id, &message);
                match chain.vote(vote.clone())? {
                    Relevance::New => self.relay(message, chain),
                    Relevance::Early => self.keep_for_later(id, message, chain),
                    Relevance::NotNeeded => {}
                }
            }
            Message::HaveVotes(keys) => {
                if keys.len() > MAX_IDS {
                    return Err(misbehaved("too many votes"));
                }
                self.ask_for_votes(id, keys, now);
            }
            Message::GetVotes(keys) => {
                if keys.len() > MAX_IDS {
                    return Err(misbehaved("too many votes"));
                }
                for key in keys {
                    // Once per offer, so nobody can ask for the same all the time
                    if self.peer(id).offered.remove(&key)
                        && let Some(message) = self.relayed.get(&key)
                    {
                        self.output.push(Output::Send(id, message.clone()));
                    }
                }
            }
            Message::GetSnapshot(block) => {
                let content = chain.snapshot(&block)?;
                self.send(id, Message::Snapshot { block, content });
            }
            Message::Snapshot { block, content } => {
                if self.expects(id, Piece::Outline, &block, chain) {
                    match content {
                        Some((header, outline)) => chain.add_outline(header, outline)?,
                        None => self.peer(id).snapshots = false,
                    }
                }
            }
            Message::GetSnapshotPart { block, number } => {
                let entries = chain.snapshot_part(&block, number)?;
                let answer = Message::SnapshotPart {
                    block,
                    number,
                    entries,
                };
                self.send(id, answer);
            }
            Message::SnapshotPart {
                block,
                number,
                entries,
            } => {
                if self.expects(id, Piece::Part(number), &block, chain) {
                    match entries {
                        Some(entries) => chain.add_part(number, entries)?,
                        None => self.peer(id).snapshots = false,
                    }
                }
            }
            Message::GetBlockTransactions { block, positions } => {
                let passed_on = || self.passed_on.clone().filter(|b| b.header.id() == block);
                if let Some(found) = chain.block_with_id(&block)?.or_else(passed_on) {
                    let transactions = positions
                        .iter()
                        .map(|position| found.transactions.get(usize::from(*position)).cloned())
                        .collect::<Option<Vec<_>>>()
                        .filter(|some| some.len() <= found.transactions.len())
                        .ok_or_else(|| misbehaved("asked for impossible transactions"))?;
                    let answer = Message::BlockTransactions {
                        block,
                        transactions,
                    };
                    self.send(id, answer);
                }
            }
            Message::BlockTransactions {
                block,
                transactions,
            } => self.on_block_transactions(id, block, transactions, chain)?,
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
                if self.is_surely_behind(chain) {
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

    fn on_hello(
        &mut self,
        id: PeerId,
        hello: &Hello,
        chain: &mut impl Chain,
        now: u64,
    ) -> Result<(), Failure> {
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
                // The old one may be dead without anybody having noticed. It has
                // to answer now, or the next attempt succeeds. It is not replaced
                // at once, because anyone could claim to be this node
                let old = self.peer(other);
                if old.doubted.is_none() {
                    old.doubted = Some(now);
                    self.send(other, Message::Ping);
                }
                return Err(Failure::Peer(DisconnectReason::Duplicate));
            }
            self.disconnect(other, DisconnectReason::Duplicate);
        }
        // Before the rules are compared, because this may prove that it is this
        // node that has to be updated
        let (mut height, mut claim) = (0, 0);
        if let Some((header, certificate)) = &hello.tip {
            let ours = chain.header(header.height)?;
            if ours.as_ref() == Some(header) {
                height = header.height;
            } else {
                match chain.check_final(header, certificate) {
                    Ok(()) => height = header.height,
                    Err(ImportError::UnknownValidators) => claim = header.height,
                    Err(error) => return Err(error.into()),
                }
                if ours.is_some() {
                    return Err(Failure::Peer(DisconnectReason::OtherBranch));
                }
            }
        }
        if !chain.accepts_rules(&hello.rules) {
            return Err(Failure::Peer(DisconnectReason::OtherRules));
        }
        let is_new = hello.node[12..15] == NEWEST[..3];
        let speaks = |version| is_new && hello.node[15] >= version;
        if hello.votes {
            for message in chain.round() {
                let key = key(&message);
                remember(&mut self.peer(id).known, [key]);
                self.send(id, message);
            }
        }
        let peer = self.peer(id);
        peer.offers = speaks(OFFERS_VOTES);
        peer.snapshots = speaks(HAS_SNAPSHOTS);
        peer.node = Some(hello.node);
        peer.votes = hello.votes;
        (peer.height, peer.claim) = (height, claim);
        peer.first_block = hello.first_block;
        Ok(())
    }

    /// Answers [`Message::GetBlocks`].
    fn send_blocks(&mut self, id: PeerId, from: u64, chain: &impl Chain) -> Result<(), Failure> {
        let tip = chain.tip().height;
        if from == 0 || from > tip {
            return Ok(());
        }
        let mut blocks: Vec<Block> = Vec::new();
        for height in from..=from.next_multiple_of(BATCH).min(tip) {
            let Some(block) = chain.block(height)? else {
                return Ok(());
            };
            // The receiver only knows the new validators once it has these blocks
            let root = block.header.validators_root;
            if blocks
                .last()
                .is_some_and(|last| last.header.validators_root != root)
            {
                break;
            }
            blocks.push(block);
        }
        let last = from + blocks.len() as u64 - 1;
        let Some(certificate) = chain.certificate(last)? else {
            return Ok(());
        };
        let headers = blocks.iter().map(|block| block.header.clone()).collect();
        let proof = Message::Headers {
            headers,
            certificate,
        };
        self.send(id, proof);
        for block in blocks {
            self.send(id, Message::Block(block));
        }
        Ok(())
    }

    /// The proof for blocks that were requested with [`Message::GetBlocks`].
    fn on_headers(
        &mut self,
        id: PeerId,
        headers: Vec<Header>,
        certificate: Certificate,
        chain: &mut impl Chain,
        now: u64,
    ) -> Result<(), Failure> {
        let waiting = self.download.as_ref();
        if !waiting.is_some_and(|d| d.peer == id && d.proven.is_none()) {
            return Ok(());
        }
        let Some(last) = headers.last().filter(|_| headers.len() as u64 <= BATCH) else {
            return Err(misbehaved("wrong number of headers"));
        };
        match chain.check_final(last, &certificate) {
            // Before the checkpoint, it may as well be this node that is wrong
            Err(ImportError::UnknownValidators) if !chain.is_anchored() => {
                return Err(Failure::Peer(DisconnectReason::OtherBranch));
            }
            result => result?,
        }
        // Every header names its parent, so the certificate confirms them all
        let linked = headers.windows(2).all(|two| {
            two[1].parent == two[0].id() && Some(two[1].height) == two[0].height.checked_add(1)
        });
        if !linked {
            return Err(misbehaved("the headers are not a chain"));
        }
        // Votes may have brought some of these blocks in the meantime
        let ours = chain.tip();
        match headers.iter().find(|header| header.height > ours.height) {
            None => {
                self.download = None;
                return Ok(());
            }
            Some(next) if next.height != ours.height + 1 => {
                return Err(misbehaved("other headers than requested"));
            }
            Some(next) if next.parent != ours.id() => {
                return Err(Failure::Peer(DisconnectReason::OtherBranch));
            }
            Some(_) => {}
        }
        self.peer(id).has_helped = true;
        self.download = Some(Download {
            peer: id,
            proven: Some((headers.into(), certificate)),
            deadline: now + ANSWER_TIMEOUT_MS,
        });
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
        let download = self.download.as_mut().filter(|d| d.peer == id);
        let Some((headers, certificate)) = download.and_then(|download| {
            download.deadline = now + ANSWER_TIMEOUT_MS;
            download.proven.as_mut()
        }) else {
            // Leftover of a download that another source has made obsolete
            return Ok(());
        };
        if headers.pop_front().as_ref() != Some(&block.header) {
            return Err(misbehaved("another block than promised"));
        }
        let certificate = headers.is_empty().then(|| certificate.clone());
        if certificate.is_some() {
            self.download = None;
        }
        if block.header.height > chain.tip().height {
            chain.import(block, certificate.as_ref())?;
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
        if height > ours {
            match chain.check_final(&new.header, &new.certificate) {
                Err(ImportError::UnknownValidators) => {
                    let peer = self.peer(id);
                    peer.claim = peer.claim.max(height);
                    return Ok(());
                }
                result => result?,
            }
        }
        // Nothing depends on this claim if it is not ahead
        let peer = self.peer(id);
        peer.height = peer.height.max(height);
        remember(&mut peer.known, new.transactions.iter().copied());
        // Anything else is downloaded in order, see `catch_up`
        if height != ours + 1 || self.new_block.is_some() || self.download.is_some() {
            return Ok(());
        }
        // Validators have it since it was proposed
        if let Some(block) = chain.block_with_id(&new.header.id())? {
            return Ok(chain.import(&block, Some(&new.certificate))?);
        }
        self.new_block = Some(Assembly::new(id, new, chain, now));
        self.continue_new_block(chain)
    }

    fn on_proposal(
        &mut self,
        id: PeerId,
        new: NewProposal,
        chain: &mut impl Chain,
        now: u64,
    ) -> Result<(), Failure> {
        if let Some(block) = chain.block_with_id(&new.proposal.ballot.block)? {
            self.relay(Message::Proposal(new.clone()), chain);
            return Ok(chain.consider(new, block)?);
        }
        let slot = |new: &NewProposal| new.proposal.ballot.slot;
        let newer = |other: &Assembly<NewProposal>| slot(&new) > slot(&other.announced);
        if self.proposal.as_ref().is_none_or(newer) {
            self.proposal = Some(Assembly::new(id, new, chain, now));
            self.continue_proposal(chain)?;
        }
        Ok(())
    }

    fn on_block_transactions(
        &mut self,
        id: PeerId,
        block: Hash,
        transactions: Vec<Transaction>,
        chain: &mut impl Chain,
    ) -> Result<(), Failure> {
        let new_block = self.new_block.as_mut();
        if let Some(assembly) = new_block.filter(|a| a.peer == id && a.id == block)
            && assembly.fill(transactions.clone())
        {
            return self.continue_new_block(chain);
        }
        let proposal = self.proposal.as_mut();
        if let Some(assembly) = proposal.filter(|a| a.peer == id && a.id == block)
            && assembly.fill(transactions)
        {
            return self.continue_proposal(chain);
        }
        Ok(())
    }

    fn continue_new_block(&mut self, chain: &mut impl Chain) -> Result<(), Failure> {
        let Some(mut assembly) = self.new_block.take() else {
            return Ok(());
        };
        match assembly.collect()? {
            Err(positions) => {
                self.ask_for_transactions(assembly.peer, assembly.id, positions);
                self.new_block = Some(assembly);
            }
            Ok(block) => {
                // Votes may have made it final in the meantime
                if block.header.height > chain.tip().height {
                    chain.import(&block, Some(&assembly.announced.certificate))?;
                }
            }
        }
        Ok(())
    }

    fn continue_proposal(&mut self, chain: &mut impl Chain) -> Result<(), Failure> {
        let Some(mut assembly) = self.proposal.take() else {
            return Ok(());
        };
        match assembly.collect()? {
            Err(positions) => {
                self.ask_for_transactions(assembly.peer, assembly.id, positions);
                self.proposal = Some(assembly);
            }
            Ok(block) => {
                let new = assembly.announced;
                // Time has passed since it arrived
                if chain.check_proposal(&new)? == Relevance::New {
                    self.passed_on = Some(block.clone());
                    self.relay(Message::Proposal(new.clone()), chain);
                    chain.consider(new, block)?;
                }
            }
        }
        Ok(())
    }

    fn ask_for_transactions(&mut self, peer: PeerId, block: Hash, positions: Vec<u16>) {
        self.send(peer, Message::GetBlockTransactions { block, positions });
    }

    fn keep_for_later(&mut self, id: PeerId, message: Message, chain: &impl Chain) {
        self.early_height = chain.tip().height;
        if self.early.len() < MAX_EARLY {
            self.early.push((id, message));
        }
    }

    fn has_arrived(&mut self, id: PeerId, message: &Message) {
        let key = key(message);
        self.wanted.remove(&key);
        remember(&mut self.seen, [key]);
        remember(&mut self.peer(id).known, [key]);
    }

    /// Sends an own proposal or vote to everybody who wants it.
    fn publish(&mut self, message: Message, chain: &impl Chain) {
        let key = self.keep(&message, chain);
        self.push(key, &message, |_| true);
    }

    /// Passes on what somebody else has sent. In a network where everybody is
    /// connected to everybody, all the others have it already, or soon will. So most
    /// peers only get an offer.
    fn relay(&mut self, message: Message, chain: &impl Chain) {
        let key = self.keep(&message, chain);
        self.push(key, &message, |peer| !peer.offers);
        self.new_votes.push(key);
    }

    fn push(&mut self, key: Hash, message: &Message, to: impl Fn(&Peer) -> bool) {
        for (id, peer) in &mut self.peers {
            if peer.votes && !peer.known.contains(&key) && to(peer) {
                remember(&mut peer.known, [key]);
                self.output.push(Output::Send(*id, message.clone()));
            }
        }
    }

    /// Keeps a message for those who will ask for it.
    fn keep(&mut self, message: &Message, chain: &impl Chain) -> Hash {
        self.forget_old_votes(chain);
        let key = key(message);
        remember(&mut self.seen, [key]);
        self.relayed.insert(key, message.clone());
        key
    }

    /// Nobody needs votes anymore once their block is final.
    fn forget_old_votes(&mut self, chain: &impl Chain) {
        let height = chain.tip().height;
        if height > self.relayed_height {
            self.relayed_height = height;
            self.relayed.clear();
            self.new_votes.clear();
            self.wanted.clear();
            self.peers
                .values_mut()
                .for_each(|peer| peer.offered.clear());
        }
    }

    /// Offers all that is new since the last tick, in one message per peer.
    fn offer_votes(&mut self) {
        let new = std::mem::take(&mut self.new_votes);
        for (id, peer) in &mut self.peers {
            if !peer.votes || !peer.offers {
                continue;
            }
            let lacking = new.iter().filter(|key| !peer.known.contains(*key));
            let lacking: Vec<Hash> = lacking.copied().collect();
            if !lacking.is_empty() {
                remember(&mut peer.known, lacking.iter().copied());
                peer.offered.extend(&lacking);
                let offer = Message::HaveVotes(lacking);
                self.output.push(Output::Send(*id, offer));
            }
        }
    }

    fn ask_for_votes(&mut self, id: PeerId, keys: Vec<Hash>, now: u64) {
        remember(&mut self.peer(id).known, keys.iter().copied());
        let mut missing = Vec::new();
        for key in keys {
            if self.seen.contains(&key) {
                continue;
            }
            let has_room = self.wanted.len() < MAX_WANTED;
            match self.wanted.get_mut(&key) {
                Some(wanted) if wanted.others.contains(&id) => {}
                Some(wanted) => wanted.others.push(id),
                None if has_room => {
                    let wanted = Wanted {
                        others: Vec::new(),
                        deadline: now + VOTE_TIMEOUT_MS,
                    };
                    self.wanted.insert(key, wanted);
                    missing.push(key);
                }
                None => {}
            }
        }
        if !missing.is_empty() {
            self.send(id, Message::GetVotes(missing));
        }
    }

    /// Asks the next one if somebody has not sent what it offered.
    fn ask_again_for_votes(&mut self, now: u64) {
        let mut requests: BTreeMap<PeerId, Vec<Hash>> = BTreeMap::new();
        let peers = &self.peers;
        self.wanted.retain(|key, wanted| {
            if now <= wanted.deadline {
                return true;
            }
            wanted.deadline = now + VOTE_TIMEOUT_MS;
            while let Some(other) = wanted.others.pop() {
                if peers.contains_key(&other) {
                    requests.entry(other).or_default().push(*key);
                    return true;
                }
            }
            false
        });
        for (id, keys) in requests {
            self.send(id, Message::GetVotes(keys));
        }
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
        while !self.early.is_empty() && chain.tip().height > self.early_height {
            // Before any votes on the next block
            self.announce(chain, now)?;
            for (id, message) in std::mem::take(&mut self.early) {
                if self.peers.contains_key(&id) {
                    self.try_to_handle(id, message, chain, now)?;
                }
            }
        }
        self.announce(chain, now)?;
        for message in chain.take_outbox() {
            self.publish(message, chain);
        }
        self.catch_up(chain, now);
        Ok(std::mem::take(&mut self.output))
    }

    fn announce(&mut self, chain: &mut impl Chain, now: u64) -> anyhow::Result<()> {
        // Until then, blocks are old news and transactions cannot be judged
        if self.is_surely_behind(chain) {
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
            if let Some(certificate) = chain.certificate(height)?
                && let Some(block) = chain.block(height)?
            {
                let message = Message::NewBlock(NewBlock::new(&block, certificate));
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

    /// Whether this node has asked the peer for exactly this. Does not wait for it anymore
    /// afterwards.
    fn expects(&mut self, id: PeerId, piece: Piece, block: &Hash, chain: &impl Chain) -> bool {
        let expected = chain.wanted_snapshot().as_ref() == Some(block)
            && self
                .pieces
                .get(&id)
                .is_some_and(|(other, _)| *other == piece);
        if expected {
            self.pieces.remove(&id);
        }
        expected
    }

    /// Requests one piece from everybody who has nothing else to send.
    fn ask_for_snapshot(&mut self, block: Hash, chain: &mut impl Chain, now: u64) {
        let peers = self.peers.iter();
        let idle = peers.filter(|(id, peer)| peer.snapshots && !self.pieces.contains_key(id));
        let idle: Vec<PeerId> = idle.map(|(id, _)| *id).collect();
        let mut requested: BTreeSet<Piece> = self.pieces.values().map(|(p, _)| *p).collect();
        for id in idle {
            let Some(piece) = chain.next_piece(&requested) else {
                break;
            };
            requested.insert(piece);
            self.pieces.insert(id, (piece, now + PIECE_TIMEOUT_MS));
            let request = match piece {
                Piece::Outline => Message::GetSnapshot(block),
                Piece::Part(number) => Message::GetSnapshotPart { block, number },
            };
            self.send(id, request);
        }
        if !self.pieces.is_empty() || self.peer_count() == 0 {
            self.in_vain_since = None;
            return;
        }
        let since = *self.in_vain_since.get_or_insert(now);
        if now.saturating_sub(since) > GIVE_UP_AFTER_MS {
            self.in_vain_since = None;
            chain.give_up_snapshot();
        }
    }

    /// Requests the next blocks if some peer has more than this node.
    fn catch_up(&mut self, chain: &mut impl Chain, now: u64) {
        if let Some(block) = chain.wanted_snapshot() {
            return self.ask_for_snapshot(block, chain, now);
        }
        if self.download.is_some() || self.new_block.is_some() {
            return;
        }
        let height = chain.tip().height;
        let best = |peer: &Peer| peer.height.max(peer.claim);
        let useful = |peer: &Peer| best(peer) > height && peer.first_block <= height + 1;
        let useful = self.peers.iter().filter(|(_, peer)| useful(peer));
        // Proven blocks before mere claims
        let Some((&id, _)) = useful.max_by_key(|(_, peer)| (peer.height, peer.claim)) else {
            return;
        };
        self.download = Some(Download {
            peer: id,
            proven: None,
            deadline: now + ANSWER_TIMEOUT_MS,
        });
        self.send(id, Message::GetBlocks { from: height + 1 });
    }
}

/// Tells proposals and votes apart, in the same list as transaction ids.
fn key(message: &Message) -> Hash {
    sha3_256(&[&message.encode()])
}

fn remember(known: &mut BTreeSet<Hash>, ids: impl IntoIterator<Item = Hash>) {
    if known.len() > MAX_KNOWN {
        known.clear();
    }
    known.extend(ids);
}
