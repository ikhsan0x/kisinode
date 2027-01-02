use std::collections::{BTreeMap, BTreeSet, VecDeque};

use kisi_core::{
    Transaction,
    block::{Block, Header},
    consensus::{Certificate, Vote},
    crypto::{Hash, sha3_256},
    merkle_root,
    state::{Entry, Outline},
};

use crate::message::{Hello, Message, NewBlock, NewProposal};

const VERSION: u16 = 3;
/// The version with [`Message::HaveVotes`]. See [`Hello::node`].
const OFFERS_VOTES: u8 = 4;
/// The version with [`Message::GetSnapshot`].
const HAS_SNAPSHOTS: u8 = 5;
/// The version with [`Message::Private`].
const KEEPS_PRIVATE: u8 = 6;
const NEWEST: [u8; 4] = [b'k', b'v', b'0', KEEPS_PRIVATE];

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
/// slots with all votes of 32 validators. Nobody has checked them yet, so peers
/// share the room, see [`Engine::keep_for_later`].
const MAX_EARLY: usize = 256;
/// Parts of a snapshot that are asked for at the same time.
const PIECES_IN_FLIGHT: usize = 4;
/// Proposals and votes that one peer can make this node wait for. A limit for all of
/// them together would let one take the room of the others.
const MAX_WANTED_PER_PEER: usize = 256;
/// The same for transactions. About as many as a pool can hold.
const MAX_REQUESTED_PER_PEER: usize = 2_000;
/// Transactions that answer one request. Less than a connection may have waiting to be
/// sent. Whoever asked for more asks again later.
const MAX_REQUEST_BYTES: usize = 3_000_000;
/// Invalid transactions a peer may send. Some are normal, because two nodes can
/// be a block apart. Recovers by one per second.
const MAX_BAD_TRANSACTIONS: u32 = 100;

const HELLO_TIMEOUT_MS: u64 = 10_000;
/// Pause before asking again for transactions that arrived in the wrong order.
const RETRY_WAITING_MS: u64 = 1_000;
/// After this, a transaction may be requested from someone else.
const TRANSACTION_TIMEOUT_MS: u64 = 5_000;
/// Others to remember who have offered the same transaction.
const MAX_OFFERS: usize = 4;
/// The same for a proposal or vote, which is needed soon.
const VOTE_TIMEOUT_MS: u64 = 1_000;
/// Validators do not confirm private transactions, and can forget them or not accept them
/// yet. So they get them again after this, until they are in a block.
const REPEAT_PRIVATE_MS: u64 = 15_000;
/// How long a peer may take for a block it claims to have. A 100 KB block needs
/// up to 5 seconds on a very bad connection, see docs/PHASE-0B.md.
const ANSWER_TIMEOUT_MS: u64 = 10_000;
/// If the transactions of a proposal or new block take longer than this, somebody else who
/// has them is asked too, and a third one after twice as long. Votes are due soon.
const ASK_ANOTHER_AFTER_MS: u64 = 2_000;
/// A download has this much time for each of its blocks, on top of the time above.
const PER_BLOCK_MS: u64 = 5_000;
/// Whoever has sent all blocks of a download in this time is asked again before those who
/// only claim to have more.
const QUICK_DOWNLOAD_MS: u64 = 3_000;
/// The same for a part of a snapshot. The other node may have to read its whole state
/// first.
const PIECE_TIMEOUT_MS: u64 = 30_000;
/// One that is on its way gets more time whenever another one arrives, but not more than
/// this. It is enough for 4 pieces of 200 KB at 14 KB per second.
const SLOWEST_PIECE_MS: u64 = 60_000;
/// After this, another one gets a turn to send a snapshot. What has arrived is kept if both
/// cut it in the same way.
const SOURCE_TURN_MS: u64 = 600_000;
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
    /// No block can be higher at this time, since each one has a slot of its own.
    fn max_height(&self) -> u64;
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

    /// A transaction that waits for a block and that nobody may hear of.
    fn hidden(&self, id: &Hash) -> Option<&Transaction>;
    /// Private transactions that were given to this node, and when each one is dropped.
    /// Earlier ones of a sender come before later ones.
    fn own_private(&self) -> Vec<(Hash, u64)>;
    /// Takes up a private transaction that another node has sent.
    fn submit_private(&mut self, tx: Transaction, until: u64)
    -> anyhow::Result<TransactionVerdict>;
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
    /// Who the snapshot comes from.
    source: Option<Source>,
    /// Since when nobody has the snapshot that this node wants.
    in_vain_since: Option<u64>,
    /// A new block that still lacks some transactions.
    new_block: Option<Assembly<NewBlock>>,
    /// The same for proposals, by their slot. Those of the two newest slots, so that
    /// one that comes early does not push out the one before.
    proposals: BTreeMap<u64, Assembly<NewProposal>>,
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
    /// Counts connections and downloads, see [`Peer::turn`].
    turns: u64,
    /// Whom the last download was from, and whether it was quick.
    last_source: Option<(PeerId, bool)>,
    /// Transactions on their way, and when to give up on them. Keeps the node
    /// from requesting the same one from every peer that offers it.
    requested: BTreeMap<Hash, Offered>,
    /// Whether the last message has brought something that this node needs.
    useful: bool,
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
    /// who decided on it. Good enough to ask for the blocks before that one, and for
    /// nothing else.
    claim: u64,
    /// When it joined the queue for downloads. The one who has waited longest is next.
    turn: u64,
    /// Proposals, votes and transactions that it has offered and this node waits for.
    wanted: BTreeSet<Hash>,
    requested: BTreeSet<Hash>,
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
    /// Whether it may get private transactions, and when it got each one last.
    private: bool,
    told: BTreeMap<Hash, u64>,
}

impl Peer {
    /// Whether this is a second connection to a node, opened by the other side. News
    /// go over the own one, which surely leads there.
    fn repeats(&self, dialled: &BTreeSet<[u8; 16]>) -> bool {
        !self.outgoing && self.node.is_some_and(|node| dialled.contains(&node))
    }
}

/// A proposal or vote that was offered, but has not arrived yet.
struct Wanted {
    /// Who else has it.
    others: Vec<PeerId>,
    deadline: u64,
}

/// A transaction that was requested.
struct Offered {
    deadline: u64,
    /// Who has offered it too, in case that it does not arrive.
    others: VecDeque<PeerId>,
}

/// The peer whose outline of a snapshot this node follows. Only it is asked for the
/// parts, since others may cut the same state in another way.
struct Source {
    peer: PeerId,
    /// Whether its outline has arrived.
    outlined: bool,
    since: u64,
    /// What is on its way, when to give up on it, and the latest time for that.
    asked: BTreeMap<Piece, (u64, u64)>,
}

struct Download {
    peer: PeerId,
    started: u64,
    /// Headers of the blocks that still have to arrive, and the proof for them.
    /// `None` until that arrives.
    proven: Option<(VecDeque<Header>, Certificate)>,
    /// For the next answer.
    deadline: u64,
    /// For all of them together.
    until: u64,
}

/// A block whose transactions are being collected. `T` is the message that
/// announced it.
struct Assembly<T> {
    /// Who was asked for them, and when to give up on each.
    asked: BTreeMap<PeerId, u64>,
    /// Who else has announced the same block. Otherwise whoever is first could keep this
    /// node from getting it, by not answering.
    others: VecDeque<PeerId>,
    /// When to ask the next one of them, and how long to wait after that.
    next_at: u64,
    pause: u64,
    announced: T,
    id: Hash,
    transactions: Vec<Option<Transaction>>,
    /// Whether all of them were requested, instead of only the missing ones.
    everything: bool,
}

/// A message that names the transactions of a block.
trait Announcement {
    fn parts(&self) -> (&Header, &[Hash]);

    /// Whether the header commits to these ids. No signature covers the list itself, so
    /// whoever passes the message on could put in another one.
    fn is_whole(&self) -> bool {
        let (header, ids) = self.parts();
        header.transactions_root == merkle_root(ids)
    }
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
    fn new(announced: T, chain: &impl Chain, now: u64) -> Self {
        let (header, ids) = announced.parts();
        Self {
            asked: BTreeMap::new(),
            others: VecDeque::new(),
            next_at: now + ASK_ANOTHER_AFTER_MS,
            pause: ASK_ANOTHER_AFTER_MS,
            id: header.id(),
            transactions: ids
                .iter()
                .map(|id| chain.waiting(id).or_else(|| chain.hidden(id)).cloned())
                .collect(),
            everything: false,
            announced,
        }
    }

    /// Notes that this peer has the block too.
    fn add_source(&mut self, peer: PeerId) {
        if !self.asked.contains_key(&peer) && !self.others.contains(&peer) {
            self.others.push_back(peer);
        }
    }

    fn forget(&mut self, peer: PeerId) {
        self.asked.remove(&peer);
        self.others.retain(|other| *other != peer);
    }

    /// The request for what is missing.
    fn ask(&mut self, peer: PeerId, now: u64) -> Output {
        self.asked.insert(peer, now + ANSWER_TIMEOUT_MS);
        let missing = (0..).zip(&self.transactions);
        let missing = missing.filter(|(_, tx)| tx.is_none());
        let request = Message::GetBlockTransactions {
            block: self.id,
            positions: missing.map(|(position, _)| position).collect(),
        };
        Output::Send(peer, request)
    }

    /// Asks the next one if those before have gone or take too long.
    fn ask_another(&mut self, now: u64) -> Option<Output> {
        if !self.asked.is_empty() && now < self.next_at {
            return None;
        }
        let next = self.others.pop_front()?;
        self.pause *= 2;
        self.next_at = now + self.pause;
        Some(self.ask(next, now))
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

    /// The finished block, or `None` if `peer` has to be asked for what is missing.
    fn collect(&mut self, peer: PeerId) -> Result<Option<Block>, Failure> {
        let header = self.announced.parts().0;
        let transactions: Vec<_> = self.transactions.iter().flatten().cloned().collect();
        if transactions.len() == self.transactions.len() {
            if header.commits_to(&transactions) {
                return Ok(Some(Block {
                    header: header.clone(),
                    transactions,
                }));
            }
            // An id does not cover the signature. The sender may have signed the
            // same transaction twice, and this node may hold the other version
            self.transactions.fill(None);
            if self.everything {
                return Err(misbehaved("the block has other transactions"));
            }
            self.everything = true;
            // What they were asked for no longer fits
            let asked = std::mem::take(&mut self.asked).into_keys();
            self.others.extend(asked.filter(|other| *other != peer));
        }
        Ok(None)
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
            source: None,
            in_vain_since: None,
            new_block: None,
            proposals: BTreeMap::new(),
            passed_on: None,
            early: Vec::new(),
            early_height: 0,
            relayed: BTreeMap::new(),
            relayed_height: 0,
            new_votes: Vec::new(),
            seen: BTreeSet::new(),
            wanted: BTreeMap::new(),
            turns: 0,
            last_source: None,
            requested: BTreeMap::new(),
            useful: false,
            announced: chain.tip().id(),
            output: Vec::new(),
        }
    }

    /// Whether the last call of [`Engine::received`] has brought a new vote or a part of a
    /// block or snapshot that this node was waiting for. Handling those may take long.
    pub fn was_useful(&self) -> bool {
        self.useful
    }

    /// Number of nodes that have introduced themselves.
    pub fn peer_count(&self) -> usize {
        let nodes = self.peers.values().filter_map(|peer| peer.node);
        nodes.collect::<BTreeSet<_>>().len()
    }

    /// How many peers this node gives private transactions to: only those that it has called
    /// itself, since anybody can call it and pretend to be a validator.
    pub fn private_peers(&self) -> usize {
        self.peers.values().filter(|peer| peer.private).count()
    }

    /// Milliseconds that a message to each peer and its answer take together.
    /// Leaves out peers that were not measured yet.
    pub fn latencies(&self) -> impl Iterator<Item = (PeerId, u64)> {
        let dialled = self.dialled();
        let peers = self.peers.iter();
        let peers = peers.filter(move |(_, peer)| !peer.repeats(&dialled));
        peers.filter_map(|(id, peer)| Some((*id, peer.latency?)))
    }

    /// Whether some peer has blocks that this node lacks. Nothing it could propose
    /// or decide matters then. Only what was proven counts: a validator stops proposing
    /// because of this, so nobody may cause it without a reason.
    pub fn is_behind(&self, chain: &impl Chain) -> bool {
        let height = chain.tip().height;
        !chain.is_anchored() || self.peers.values().any(|peer| peer.height > height)
    }

    /// Highest block that any peer has proven to have. Tells how far a node that
    /// catches up still has to go.
    pub fn best_height(&self) -> u64 {
        let heights = self.peers.values().map(|peer| peer.height);
        heights.max().unwrap_or(0)
    }

    /// Highest block that there seems to be, if most peers are ahead of `height`. After a while without
    /// connections, this node does not know the newest validators yet, so nobody can prove
    /// anything to it. Only tells people to wait: some peers may lie, so nothing here may
    /// depend on it.
    pub fn claimed_height(&self, height: u64) -> Option<u64> {
        let peers = self.peers.values().filter(|peer| peer.node.is_some());
        let best: Vec<u64> = peers.map(|peer| peer.height.max(peer.claim)).collect();
        let ahead = || best.iter().filter(|best| **best > height);
        ahead()
            .max()
            .copied()
            .filter(|_| 2 * ahead().count() >= best.len())
    }

    /// Nodes that this one has a connection to which it opened itself.
    fn dialled(&self) -> BTreeSet<[u8; 16]> {
        let peers = self.peers.values().filter(|peer| peer.outgoing);
        peers.filter_map(|peer| peer.node).collect()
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
            turn: self.turns + 1,
            wanted: BTreeSet::new(),
            requested: BTreeSet::new(),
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
            private: false,
            told: BTreeMap::new(),
        };
        self.turns += 1;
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
        self.useful = false;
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
        self.ask_again_for_transactions(now);
        // Once there is a block at this height, honest peers forget the others, and
        // cannot answer anymore
        let height = chain.tip().height;
        self.new_block
            .take_if(|assembly| assembly.announced.header.height <= height);
        self.proposals
            .retain(|_, assembly| assembly.announced.header.height > height);
        let download = self.download.iter().map(|d| (d.peer, d.deadline));
        let new_block = self.new_block.iter().flat_map(|a| &a.asked);
        let proposals = self.proposals.values().flat_map(|a| &a.asked);
        let assemblies = new_block.chain(proposals).map(|(id, at)| (*id, *at));
        let pieces = self.source.iter().flat_map(|source| {
            let deadlines = source.asked.values();
            deadlines.map(|(deadline, _)| (source.peer, *deadline))
        });
        for (peer, deadline) in download.chain(assemblies).chain(pieces) {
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
        let behind = self.is_behind(chain);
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
        self.source.take_if(|source| source.peer == id);
        // `advance` asks somebody else
        self.new_block.iter_mut().for_each(|a| a.forget(id));
        self.proposals.values_mut().for_each(|a| a.forget(id));
        self.early.retain(|(peer, _)| *peer != id);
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
                    Relevance::New => {
                        self.useful = true;
                        self.relay(message, chain);
                    }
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
                if self.expects(id, Piece::Outline, &block, chain, now) {
                    match content {
                        Some((header, outline)) => {
                            let parts = outline.len();
                            chain.add_outline(header, outline)?;
                            self.useful = true;
                            if let Some(source) = &mut self.source {
                                source.outlined = true;
                                // Asked for with another outline in mind, and not
                                // in this one
                                source.asked.retain(
                                    |piece, _| !matches!(piece, Piece::Part(n) if *n >= parts),
                                );
                            }
                        }
                        None => self.give_up_source(id),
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
                if self.expects(id, Piece::Part(number), &block, chain, now) {
                    match entries {
                        Some(entries) => {
                            chain.add_part(number, entries)?;
                            self.useful = true;
                        }
                        None => self.give_up_source(id),
                    }
                }
            }
            Message::GetBlockTransactions { block, positions } => {
                let passed_on = || self.passed_on.clone().filter(|b| b.header.id() == block);
                if let Some(found) = chain.block_with_id(&block)?.or_else(passed_on) {
                    // In the order of the block, so the answer is never larger than it
                    let in_order = positions.windows(2).all(|two| two[0] < two[1]);
                    let transactions = in_order
                        .then(|| positions.iter())
                        .and_then(|positions| {
                            let found = &found.transactions;
                            let get = |at: &u16| found.get(usize::from(*at)).cloned();
                            positions.map(get).collect::<Option<Vec<_>>>()
                        })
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
            } => self.on_block_transactions(id, block, transactions, chain, now)?,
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
                    let wanted = self.choose_transactions(id, &ids, chain);
                    if !wanted.is_empty() {
                        let deadline = now + TRANSACTION_TIMEOUT_MS;
                        let request = |id: &Hash| {
                            let others = VecDeque::new();
                            (*id, Offered { deadline, others })
                        };
                        self.requested.extend(wanted.iter().map(request));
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
                self.check_bad(id)?;
            }
            Message::Private(transactions) => {
                for (tx, until) in transactions {
                    if chain.submit_private(tx, until)? == TransactionVerdict::Invalid {
                        self.peer(id).bad_transactions += 1;
                    }
                }
                self.check_bad(id)?;
            }
        }
        Ok(())
    }

    fn check_bad(&mut self, id: PeerId) -> Result<(), Failure> {
        if self.peer(id).bad_transactions > MAX_BAD_TRANSACTIONS {
            return Err(misbehaved("too many invalid transactions"));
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
        // The id proves nothing, because every node tells it to everybody. So it only
        // turns away a second connection that this node has opened itself. Nobody can
        // close one by calling, or keep another node away by using its id first. If both
        // have called each other, both connections stay, and news only go over the own one
        let outgoing = self.peer(id).outgoing;
        let others = self.peers.iter_mut();
        let others = others.filter(|(_, p)| p.node == Some(hello.node) && p.outgoing == outgoing);
        let mut is_second = false;
        for (other, old) in others {
            is_second = true;
            // It may be dead without anybody having noticed, so it has to answer now
            if old.doubted.is_none() {
                old.doubted = Some(now);
                self.output.push(Output::Send(*other, Message::Ping));
            }
        }
        // The other side closes one of them, if it is the same node
        if is_second && outgoing {
            return Err(Failure::Peer(DisconnectReason::Duplicate));
        }
        // Before the rules are compared, because this may prove that it is this
        // node that has to be updated
        let (mut height, mut claim) = (0, 0);
        if let Some((header, certificate)) = &hello.tip {
            if header.height > chain.max_height() {
                return Err(misbehaved("a block from the future"));
            }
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
        let repeats = !outgoing && self.dialled().contains(&hello.node);
        if hello.votes && !repeats {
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
        peer.private = outgoing && hello.votes && speaks(KEEPS_PRIVATE);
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
        // Votes may have brought these blocks in the meantime, and even an election. Then
        // those who have signed the proof are not known anymore, which is nobody's fault
        let known = chain.block(last.height)?;
        if !known.is_some_and(|known| known.header.id() == last.id()) {
            match chain.check_final(last, &certificate) {
                // Before the checkpoint, it may as well be this node that is wrong
                Err(ImportError::UnknownValidators) if !chain.is_anchored() => {
                    return Err(Failure::Peer(DisconnectReason::OtherBranch));
                }
                result => result?,
            }
        }
        // Every header names its parent, so the certificate confirms them all
        let linked = headers.windows(2).all(|two| {
            two[1].parent == two[0].id() && Some(two[1].height) == two[0].height.checked_add(1)
        });
        if !linked {
            return Err(misbehaved("the headers are not a chain"));
        }
        // Everybody who sends blocks stops where the validators change, because only
        // those of the last block have signed
        if (headers.iter()).any(|header| header.validators_root != last.validators_root) {
            return Err(misbehaved("one proof for several lists of validators"));
        }
        let proven = last.height;
        let peer = self.peer(id);
        peer.height = peer.height.max(proven);
        // Votes may have brought some of these blocks in the meantime
        let ours = chain.tip();
        match headers.iter().find(|header| header.height > ours.height) {
            None => {
                // Whatever it has claimed, this was all that it could show
                self.peer(id).claim = 0;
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
        let until = now + ANSWER_TIMEOUT_MS + headers.len() as u64 * PER_BLOCK_MS;
        let started = self.download.as_ref().map_or(now, |d| d.started);
        self.download = Some(Download {
            peer: id,
            started,
            proven: Some((headers.into(), certificate)),
            deadline: now + ANSWER_TIMEOUT_MS,
            until,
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
        let Some(Download {
            proven: Some((headers, certificate)),
            deadline,
            until,
            started,
            ..
        }) = download
        else {
            // Leftover of a download that another source has made obsolete
            return Ok(());
        };
        if headers.pop_front().as_ref() != Some(&block.header) {
            return Err(misbehaved("another block than promised"));
        }
        // Only what was expected buys time
        *deadline = (*until).min(now + ANSWER_TIMEOUT_MS);
        let certificate = headers.is_empty().then(|| certificate.clone());
        if certificate.is_some() {
            if now.saturating_sub(*started) <= QUICK_DOWNLOAD_MS {
                self.last_source = Some((id, true));
            }
            self.download = None;
        }
        if block.header.height > chain.tip().height {
            chain.import(block, certificate.as_ref())?;
            self.useful = true;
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
        if height > chain.max_height() {
            return Err(misbehaved("a block from the future"));
        }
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
        // A request that has no proof yet may come from a mere claim, and must not
        // keep this node from taking the block
        let downloading = self.download.as_ref().is_some_and(|d| d.proven.is_some());
        if let Some(assembly) = &mut self.new_block
            && assembly.id == new.header.id()
        {
            assembly.add_source(id);
        }
        if height != ours + 1 || self.new_block.is_some() || downloading {
            return Ok(());
        }
        // Validators have it since it was proposed
        if let Some(block) = chain.block_with_id(&new.header.id())? {
            self.useful = true;
            return Ok(chain.import(&block, Some(&new.certificate))?);
        }
        // Everybody writes this list for themselves
        if !new.is_whole() {
            return Err(misbehaved("a list of other transactions"));
        }
        self.new_block = Some(Assembly::new(new, chain, now));
        self.continue_new_block(id, chain, now)
    }

    fn on_proposal(
        &mut self,
        id: PeerId,
        new: NewProposal,
        chain: &mut impl Chain,
        now: u64,
    ) -> Result<(), Failure> {
        // The right one can still come from somebody else. Earlier versions pass on what
        // they have not compared, so this does not tell who has changed it
        if !new.is_whole() {
            return Ok(());
        }
        if let Some(block) = chain.block_with_id(&new.proposal.ballot.block)? {
            self.relay(Message::Proposal(new.clone()), chain);
            self.useful = true;
            return Ok(chain.consider(new, block)?);
        }
        let slot = new.proposal.ballot.slot;
        let older = self
            .proposals
            .keys()
            .next()
            .is_some_and(|oldest| slot < *oldest);
        if let Some(assembly) = self.proposals.get_mut(&slot) {
            if assembly.id == new.proposal.ballot.block {
                assembly.add_source(id);
            }
        } else if !(older && self.proposals.len() > 1) {
            let assembly = Assembly::new(new, chain, now);
            self.proposals.insert(slot, assembly);
            while self.proposals.len() > 2 {
                self.proposals.pop_first();
            }
            self.continue_proposal(id, slot, chain, now)?;
        }
        Ok(())
    }

    fn on_block_transactions(
        &mut self,
        id: PeerId,
        block: Hash,
        transactions: Vec<Transaction>,
        chain: &mut impl Chain,
        now: u64,
    ) -> Result<(), Failure> {
        let new_block = self.new_block.as_mut();
        if let Some(assembly) = new_block.filter(|a| a.asked.contains_key(&id) && a.id == block)
            && assembly.fill(transactions.clone())
        {
            return self.continue_new_block(id, chain, now);
        }
        let mut proposals = self.proposals.iter_mut();
        let found = proposals.find(|(_, a)| a.asked.contains_key(&id) && a.id == block);
        if let Some((&slot, assembly)) = found
            && assembly.fill(transactions)
        {
            return self.continue_proposal(id, slot, chain, now);
        }
        Ok(())
    }

    /// `id` is the peer that this node has just heard from.
    fn continue_new_block(
        &mut self,
        id: PeerId,
        chain: &mut impl Chain,
        now: u64,
    ) -> Result<(), Failure> {
        let Some(mut assembly) = self.new_block.take() else {
            return Ok(());
        };
        match assembly.collect(id) {
            Err(failure) => {
                // Somebody else may have the right ones
                self.new_block = Some(assembly);
                return Err(failure);
            }
            Ok(None) => {
                self.output.push(assembly.ask(id, now));
                self.new_block = Some(assembly);
            }
            Ok(Some(block)) => {
                // Votes may have made it final in the meantime
                if block.header.height > chain.tip().height {
                    self.useful = true;
                    chain.import(&block, Some(&assembly.announced.certificate))?;
                }
            }
        }
        Ok(())
    }

    fn continue_proposal(
        &mut self,
        id: PeerId,
        slot: u64,
        chain: &mut impl Chain,
        now: u64,
    ) -> Result<(), Failure> {
        let Some(mut assembly) = self.proposals.remove(&slot) else {
            return Ok(());
        };
        match assembly.collect(id) {
            Err(failure) => {
                self.proposals.insert(slot, assembly);
                return Err(failure);
            }
            Ok(None) => {
                self.output.push(assembly.ask(id, now));
                self.proposals.insert(slot, assembly);
            }
            Ok(Some(block)) => {
                let new = assembly.announced;
                // Time has passed since it arrived
                if chain.check_proposal(&new)? == Relevance::New {
                    self.passed_on = Some(block.clone());
                    self.relay(Message::Proposal(new.clone()), chain);
                    self.useful = true;
                    chain.consider(new, block)?;
                }
            }
        }
        Ok(())
    }

    /// Turns to others who have announced the same, and gives up where nobody is left.
    fn ask_others_for_transactions(&mut self, now: u64) {
        if let Some(assembly) = &mut self.new_block {
            self.output.extend(assembly.ask_another(now));
        }
        self.new_block.take_if(|assembly| assembly.asked.is_empty());
        for assembly in self.proposals.values_mut() {
            self.output.extend(assembly.ask_another(now));
        }
        self.proposals
            .retain(|_, assembly| !assembly.asked.is_empty());
    }

    fn keep_for_later(&mut self, id: PeerId, message: Message, chain: &impl Chain) {
        self.early_height = chain.tip().height;
        if self.early.len() >= MAX_EARLY {
            // Room is taken from whoever holds the most, as long as that is more
            // than this peer would then hold
            let mut held: BTreeMap<PeerId, usize> = BTreeMap::new();
            for (peer, _) in &self.early {
                *held.entry(*peer).or_default() += 1;
            }
            let own = held.get(&id).copied().unwrap_or(0);
            let most = held.into_iter().max_by_key(|(_, count)| *count);
            let Some((most, _)) = most.filter(|(_, count)| *count > own + 1) else {
                return;
            };
            if let Some(newest) = self.early.iter().rposition(|(peer, _)| *peer == most) {
                self.early.remove(newest);
            }
        }
        self.early.push((id, message));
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
        let dialled = self.dialled();
        for (id, peer) in &mut self.peers {
            if peer.votes && !peer.repeats(&dialled) && !peer.known.contains(&key) && to(peer) {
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
        let dialled = self.dialled();
        for (id, peer) in &mut self.peers {
            if !peer.votes || !peer.offers || peer.repeats(&dialled) {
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
        let Some(peer) = self.peers.get_mut(&id) else {
            return;
        };
        remember(&mut peer.known, keys.iter().copied());
        for assembly in self.proposals.values_mut() {
            // This node has the proposal, but not its transactions
            if keys.contains(&key(&Message::Proposal(assembly.announced.clone()))) {
                assembly.add_source(id);
            }
        }
        let mut missing = Vec::new();
        for key in keys {
            if self.seen.contains(&key) {
                continue;
            }
            if peer.wanted.len() >= MAX_WANTED_PER_PEER {
                peer.wanted.retain(|key| self.wanted.contains_key(key));
                if peer.wanted.len() >= MAX_WANTED_PER_PEER {
                    break;
                }
            }
            peer.wanted.insert(key);
            match self.wanted.get_mut(&key) {
                Some(wanted) if wanted.others.contains(&id) => {}
                Some(wanted) => wanted.others.push(id),
                None => {
                    let wanted = Wanted {
                        others: Vec::new(),
                        deadline: now + VOTE_TIMEOUT_MS,
                    };
                    self.wanted.insert(key, wanted);
                    missing.push(key);
                }
            }
        }
        if !missing.is_empty() {
            self.send(id, Message::GetVotes(missing));
        }
    }

    /// Those of the offered transactions to ask this peer for.
    fn choose_transactions(&mut self, id: PeerId, ids: &[Hash], chain: &impl Chain) -> Vec<Hash> {
        let Some(peer) = self.peers.get_mut(&id) else {
            return Vec::new();
        };
        let mut chosen = BTreeSet::new();
        peer.requested.retain(|id| self.requested.contains_key(id));
        let room = MAX_REQUESTED_PER_PEER.saturating_sub(peer.requested.len());
        let lacking = ids.iter().filter(|hash| {
            if let Some(offered) = self.requested.get_mut(*hash) {
                let others = &mut offered.others;
                let is_new = !peer.requested.contains(*hash) && !others.contains(&id);
                if is_new && others.len() < MAX_OFFERS {
                    others.push_back(id);
                }
                return false;
            }
            chain.waiting(hash).is_none() && chosen.insert(**hash)
        });
        // In the order of the offer, in which each one can be accepted
        let lacking: Vec<Hash> = lacking.take(room).copied().collect();
        peer.requested.extend(&lacking);
        lacking
    }

    /// Turns to whoever has offered the same, and not to the one who did not send it. Else
    /// that one could offer it again first, and keep it away from this node.
    fn ask_again_for_transactions(&mut self, now: u64) {
        let mut requests: BTreeMap<PeerId, Vec<Hash>> = BTreeMap::new();
        let peers = &self.peers;
        let mut is_lost = false;
        self.requested.retain(|hash, offered| {
            if now <= offered.deadline {
                return true;
            }
            offered.deadline = now + TRANSACTION_TIMEOUT_MS;
            while let Some(other) = offered.others.pop_front() {
                if peers.contains_key(&other) {
                    requests.entry(other).or_default().push(*hash);
                    return true;
                }
            }
            is_lost = true;
            false
        });
        for (id, hashes) in requests {
            self.peer(id).requested.extend(&hashes);
            for some in hashes.chunks(MAX_IDS) {
                self.send(id, Message::GetTransactions(some.to_vec()));
            }
        }
        if is_lost {
            // Someone else may still have it
            let peers = self.peers.values_mut();
            peers.for_each(|peer| peer.ask_waiting = Some(now));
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
        let (mut answer, mut bytes, mut total) = (Vec::new(), 0, 0);
        let mut sent = BTreeSet::new();
        // Each one once, however often it was asked for
        let once = ids.iter().filter(|id| sent.insert(**id));
        for tx in once.filter_map(|id| chain.waiting(id)) {
            let len = tx.encode().len();
            if total + len > MAX_REQUEST_BYTES {
                break;
            }
            (bytes, total) = (bytes + len, total + len);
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
        self.ask_others_for_transactions(now);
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
        let dialled = self.dialled();
        let tip = chain.tip().id();
        if tip != self.announced {
            self.announced = tip;
            let height = chain.tip().height;
            if let Some(certificate) = chain.certificate(height)?
                && let Some(block) = chain.block(height)?
            {
                let message = Message::NewBlock(NewBlock::new(&block, certificate));
                for (id, peer) in &mut self.peers {
                    if peer.node.is_some() && !peer.repeats(&dialled) && peer.height < height {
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
            if peer.node.is_some() && !peer.repeats(&dialled) && !news.is_empty() {
                for some in news.chunks(MAX_IDS) {
                    let message = Message::HaveTransactions(some.to_vec());
                    self.output.push(Output::Send(*id, message));
                }
                remember(&mut peer.known, news);
            }
        }
        self.send_private(chain, now);
        Ok(())
    }

    /// Brings private transactions to the validators, again and again until they are gone.
    fn send_private(&mut self, chain: &impl Chain, now: u64) {
        let own = chain.own_private();
        for (id, peer) in self.peers.iter_mut().filter(|(_, peer)| peer.private) {
            peer.told
                .retain(|tx, _| own.iter().any(|(own, _)| own == tx));
            let (mut some, mut bytes) = (Vec::new(), 0);
            for (hash, until) in &own {
                let last = peer.told.get(hash);
                if last.is_some_and(|last| now < last + REPEAT_PRIVATE_MS) {
                    continue;
                }
                let Some(tx) = chain.hidden(hash) else {
                    continue;
                };
                peer.told.insert(*hash, now);
                let len = tx.encode().len();
                if bytes + len > MAX_ANSWER_BYTES && !some.is_empty() {
                    let full = Message::Private(std::mem::take(&mut some));
                    self.output.push(Output::Send(*id, full));
                    bytes = 0;
                }
                bytes += len;
                some.push((tx.clone(), *until));
            }
            if !some.is_empty() {
                self.output.push(Output::Send(*id, Message::Private(some)));
            }
        }
    }

    /// Whether this node has asked the peer for exactly this. Does not wait for it anymore
    /// afterwards.
    fn expects(
        &mut self,
        id: PeerId,
        piece: Piece,
        block: &Hash,
        chain: &impl Chain,
        now: u64,
    ) -> bool {
        if chain.wanted_snapshot().as_ref() != Some(block) {
            return false;
        }
        let source = self.source.as_mut().filter(|source| source.peer == id);
        // Nothing tells what a part should look like before the outline is there
        let source = source.filter(|source| source.outlined || piece == Piece::Outline);
        let Some(source) = source else {
            return false;
        };
        let expected = source.asked.remove(&piece).is_some();
        if expected {
            // The others may only just have started on their way
            for (deadline, latest) in source.asked.values_mut() {
                *deadline = (now + PIECE_TIMEOUT_MS).min(*latest);
            }
        }
        expected
    }

    /// The source does not have what its outline promised. It is not asked again, but
    /// nothing is wrong with it.
    fn give_up_source(&mut self, id: PeerId) {
        self.peer(id).snapshots = false;
        self.source = None;
    }

    /// Asks one peer for its outline and for parts of it. If an outline is known from
    /// before, the parts are asked for right away, since most peers cut the state in the
    /// same way. The answers arrive after the outline of this peer, and are checked
    /// against that one.
    fn ask_for_snapshot(&mut self, block: Hash, chain: &mut impl Chain, now: u64) {
        let deadline = (now + PIECE_TIMEOUT_MS, now + SLOWEST_PIECE_MS);
        let mut last = None;
        let several = self.peers.values().filter(|peer| peer.snapshots).count() > 1;
        let is_long =
            |source: &mut Source| several && now.saturating_sub(source.since) > SOURCE_TURN_MS;
        if let Some(source) = self.source.take_if(is_long) {
            last = Some(source.peer);
        }
        if self.source.is_none() {
            let peers = self.peers.iter().filter(|(_, peer)| peer.snapshots);
            if let Some((&id, _)) = peers.min_by_key(|(id, _)| Some(**id) <= last) {
                self.source = Some(Source {
                    peer: id,
                    outlined: false,
                    since: now,
                    asked: BTreeMap::from([(Piece::Outline, deadline)]),
                });
                self.send(id, Message::GetSnapshot(block));
            }
        }
        if let Some(source) = &mut self.source {
            while source.asked.len() < PIECES_IN_FLIGHT {
                let requested = source.asked.keys().copied().collect();
                let Some(piece) = chain.next_piece(&requested) else {
                    break;
                };
                source.asked.insert(piece, deadline);
                let request = match piece {
                    Piece::Outline => Message::GetSnapshot(block),
                    Piece::Part(number) => Message::GetSnapshotPart { block, number },
                };
                self.output.push(Output::Send(source.peer, request));
            }
        }
        if self.source.is_some() || self.peer_count() == 0 {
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
        self.source = None;
        if self.download.is_some() || self.new_block.is_some() {
            return;
        }
        let height = chain.tip().height;
        let best = |peer: &Peer| peer.height.max(peer.claim);
        let useful = |peer: &Peer| best(peer) > height && peer.first_block <= height + 1;
        let useful = self.peers.iter_mut().filter(|(_, peer)| useful(peer));
        // Everybody gets a turn, so nobody can keep this node from asking the others.
        // Claims cost nothing, so whoever has proven to have more goes first. The last one
        // only comes again at once if there is nobody else, or if it was quick
        let last = self.last_source;
        let Some((&id, peer)) = useful.min_by_key(|(id, peer)| {
            let rank = match last.filter(|(last, _)| last == *id) {
                None if peer.height > height => 0,
                Some((_, true)) => 1,
                None => 2,
                Some((_, false)) => 3,
            };
            (rank, peer.turn)
        }) else {
            return;
        };
        self.turns += 1;
        peer.turn = self.turns;
        self.last_source = Some((id, false));
        self.download = Some(Download {
            peer: id,
            started: now,
            proven: None,
            deadline: now + ANSWER_TIMEOUT_MS,
            until: now + ANSWER_TIMEOUT_MS,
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
