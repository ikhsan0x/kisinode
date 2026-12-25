//! Accounts and the versioned state tree that commits to them.
//!
//! The rest of the crate sees only the types exported here. `jmt` stays an
//! implementation detail, so storage backends deal with plain bytes.

mod memory;
mod snapshot;
mod tree;

pub use memory::MemoryStore;
pub use snapshot::{Entry, Outline, Subtree, rebuild};
pub(crate) use tree::{State, StateKey, commit_genesis};

use borsh::{BorshDeserialize, BorshSerialize};

use crate::{Amount, crypto::Hash};

/// Balance and nonce of one address. The public key is stored separately, since
/// it is a hundred times larger and rarely changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Account {
    /// Number of transactions sent, and thus the nonce of the next one.
    pub nonce: u64,
    pub balance: Amount,
}

/// Where a node keeps the state tree. Versions are block heights.
///
/// Errors mean that the storage itself failed. The node must then stop, because
/// it can no longer tell valid blocks from invalid ones.
pub trait StateStore {
    /// A tree node written under exactly this key.
    fn node(&self, key: &[u8]) -> anyhow::Result<Option<Vec<u8>>>;

    /// The newest value of `key` at or before `version`. `None` if there is none
    /// or if it was deleted.
    fn value(&self, key: &Hash, version: u64) -> anyhow::Result<Option<Vec<u8>>>;
}

/// Everything one block adds to the state. Must be written atomically together
/// with the block, or a crash leaves the node with a state it cannot explain.
#[derive(Clone, Debug)]
pub struct StateUpdate {
    /// Height of the block.
    pub version: u64,
    pub root: Hash,
    pub nodes: Vec<(Vec<u8>, Vec<u8>)>,
    /// New values. `None` deletes the key.
    pub values: Vec<(Hash, Option<Vec<u8>>)>,
    /// Keys of nodes that only earlier versions still need.
    pub stale_nodes: Vec<Vec<u8>>,
}
