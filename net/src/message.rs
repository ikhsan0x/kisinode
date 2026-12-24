use borsh::{BorshDeserialize, BorshSerialize};
use kisi_core::{
    Transaction,
    block::{Block, Header},
    crypto::{Hash, Signature},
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

    /// Asks for blocks `from`, `from + 1` and so on. Answered with one
    /// [`Message::Block`] each.
    GetBlocks {
        from: u64,
        count: u8,
    },
    Block(Block),

    /// Announces a new block without its transactions. The receiver usually has
    /// them already, which makes a full block 25 times smaller.
    NewBlock(NewBlock),
    /// Asks for the transactions of a [`Message::NewBlock`] that are missing.
    GetBlockTransactions {
        height: u64,
        positions: Vec<u16>,
    },
    /// Answers in the same order.
    BlockTransactions {
        height: u64,
        transactions: Vec<Transaction>,
    },

    /// Asks for the ids of all waiting transactions.
    GetWaiting,
    /// Offers transactions by id, so that nobody receives one twice.
    HaveTransactions(Vec<Hash>),
    GetTransactions(Vec<Hash>),
    Transactions(Vec<Transaction>),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Hello {
    pub version: u16,
    /// Nodes of another network are disconnected.
    pub genesis: Hash,
    /// Random for every start of a node. Reveals connections to oneself and
    /// double connections.
    pub node: [u8; 16],
    /// Newest block, or `None` if there is only block 0. The signature proves the
    /// height. Otherwise anyone could claim a longer chain, and validators would
    /// stop proposing blocks to wait for it.
    pub tip: Option<(Header, Signature)>,
    /// Oldest block that can still be requested. Browsers and phones forget old
    /// ones, so a new node has to find somebody who kept them all.
    pub first_block: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct NewBlock {
    pub header: Header,
    pub signature: Signature,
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

impl From<&Block> for NewBlock {
    fn from(block: &Block) -> Self {
        Self {
            header: block.header.clone(),
            signature: block.signature.clone(),
            transactions: block.transactions.iter().map(|tx| tx.body.id()).collect(),
        }
    }
}
