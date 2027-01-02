use borsh::{BorshDeserialize, BorshSerialize};
use kisi_core::{
    Transaction,
    block::{Block, Header},
    consensus::{Certificate, Proposal, Vote},
    crypto::Hash,
    state::{Entry, Outline},
};

/// Largest encoded message. WebRTC data channels carry no more than this.
pub const MAX_MESSAGE_LEN: usize = 256 * 1024;

/// Everything one node can say to another. The order is part of the protocol.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Message {
    /// First message in both directions.
    Hello(Hello),
    Ping,
    Pong,

    /// Asks for the next blocks from this height on. Answered with
    /// [`Message::Headers`], followed by one [`Message::Block`] for each of them.
    GetBlocks {
        from: u64,
    },
    /// Proves that the blocks which follow are final, before the receiver spends
    /// any time on them. The certificate belongs to the last one, and thus
    /// confirms the others too.
    Headers {
        headers: Vec<Header>,
        certificate: Certificate,
    },
    Block(Block),

    /// Announces a new block without its transactions. The receiver usually has
    /// them already, which makes a full block 25 times smaller.
    NewBlock(NewBlock),
    /// Asks for transactions of a [`Message::NewBlock`] or [`Message::Proposal`]
    /// that are missing.
    GetBlockTransactions {
        block: Hash,
        positions: Vec<u16>,
    },
    /// Answers in the same order.
    BlockTransactions {
        block: Hash,
        transactions: Vec<Transaction>,
    },

    /// Asks for the ids of all waiting transactions.
    GetWaiting,
    /// Offers transactions by id, so that nobody receives one twice.
    HaveTransactions(Vec<Hash>),
    GetTransactions(Vec<Hash>),
    Transactions(Vec<Transaction>),

    /// Suggests the next block. Like votes, only sent to nodes that want them.
    Proposal(NewProposal),
    Vote(Vote),
    /// Offers proposals and votes of others by the hash of the whole message. Only
    /// sent to nodes that speak version 4, see [`Hello::node`].
    HaveVotes(Vec<Hash>),
    GetVotes(Vec<Hash>),

    /// Asks for the state after this block. Like the next three, only sent to nodes that
    /// speak version 5, see [`Hello::node`].
    GetSnapshot(Hash),
    /// The header of the block and the hashes of all parts of its state. `None` if this
    /// node does not have the snapshot.
    Snapshot {
        block: Hash,
        content: Option<(Header, Outline)>,
    },
    GetSnapshotPart {
        block: Hash,
        number: u32,
    },
    SnapshotPart {
        block: Hash,
        number: u32,
        entries: Option<Vec<Entry>>,
    },

    /// Transactions that only validators may see before they are in a block, and the Unix
    /// time at which each one is dropped. Nobody passes them on. Only sent to nodes that
    /// speak version 6, see [`Hello::node`], and never to one that has called.
    Private(Vec<(Transaction, u64)>),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Hello {
    pub version: u16,
    /// Nodes of another network are disconnected.
    pub genesis: Hash,
    /// Fingerprint of the rules that apply now. Nodes with others cannot follow
    /// each other's blocks.
    pub rules: Hash,
    /// Random for every start of a node. Reveals connections to oneself and
    /// double connections.
    ///
    /// The last four bytes are `kv0` and the newest version that this node speaks.
    /// `version` stays at 3 until nobody is left who refuses everything else.
    pub node: [u8; 16],
    /// Whether to send this node proposals and votes. Only validators and the
    /// servers between them need those.
    pub votes: bool,
    /// Newest block that comes with a certificate, or `None` if there is only
    /// block 0. The certificate proves the height. Otherwise anyone could claim a
    /// longer chain, and validators would stop proposing to wait for it.
    pub tip: Option<(Header, Certificate)>,
    /// Oldest block that can still be requested. Browsers and phones forget old
    /// ones, so a new node has to find somebody who kept them all.
    pub first_block: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct NewBlock {
    pub header: Header,
    pub certificate: Certificate,
    /// Ids in block order.
    pub transactions: Vec<Hash>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct NewProposal {
    pub header: Header,
    pub proposal: Proposal,
    /// Ids in block order.
    pub transactions: Vec<Hash>,
}

impl Message {
    pub fn encode(&self) -> Vec<u8> {
        borsh::to_vec(self).expect("writing to a Vec cannot fail")
    }

    /// Decodes untrusted bytes.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_MESSAGE_LEN {
            return None;
        }
        borsh::from_slice(bytes).ok()
    }
}

fn ids(block: &Block) -> Vec<Hash> {
    block.transactions.iter().map(|tx| tx.body.id()).collect()
}

impl NewBlock {
    pub fn new(block: &Block, certificate: Certificate) -> Self {
        Self {
            header: block.header.clone(),
            certificate,
            transactions: ids(block),
        }
    }
}

impl NewProposal {
    pub fn new(proposal: Proposal, block: &Block) -> Self {
        Self {
            header: block.header.clone(),
            proposal,
            transactions: ids(block),
        }
    }
}
