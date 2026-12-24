//! The chain of one node: blocks, state and the transactions that wait.
//!
//! Servers, browsers and phones all run this code. They differ only in where
//! they keep the data, see [`Storage`]. Like `kisi-core` and `kisi-net`, this
//! crate reads no clock and no random numbers, and opens no files.

pub mod explorer;
pub mod genesis_file;
mod mempool;
mod node;
mod recent;
mod transfer;
mod view;

use anyhow::Result;
use kisi_core::{
    block::{Block, Header},
    crypto::Signature,
    state::{StateStore, StateUpdate},
};

pub use mempool::{Pending, PoolError};
pub use node::{Node, SubmitError};
pub use recent::{Changes, OwnTransaction, RecentStore};
pub use transfer::{Fee, Position, suggested_fee, transfer, transfer_gas};
pub use view::ChainView;

/// Where a node keeps its blocks and state.
///
/// Errors mean that the storage itself failed, after which the node must stop.
pub trait Storage: StateStore {
    /// Blocks whose state stays available. Phase 4 needs it to switch between
    /// branches that are not final yet.
    const KEPT_STATES: u64;

    fn header(&self, height: u64) -> Result<Option<Header>>;
    /// Header of the newest block, or `None` if there is not even block 0.
    fn tip(&self) -> Result<Option<Header>>;
    /// Signature of the proposer. `None` for block 0 and unknown blocks.
    fn signature(&self, height: u64) -> Result<Option<Signature>>;
    /// A complete block as it was signed, or `None` if it is not available.
    fn block(&self, height: u64) -> Result<Option<Block>>;
    /// Every block from this height up to the tip is available.
    fn first_block(&self) -> Result<u64>;

    /// Writes block 0.
    fn append_genesis(&mut self, header: &Header, update: StateUpdate) -> Result<()>;
    /// Writes a block and its state in one step, so that a crash at any moment
    /// leaves either both or neither.
    fn append(&mut self, block: &Block, update: StateUpdate) -> Result<()>;
    /// Drops state that only versions before `oldest` need.
    fn prune_state(&mut self, oldest: u64) -> Result<()>;
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Reads exactly `N` bytes of hexadecimal text.
pub fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    unhex_vec(text)?.try_into().ok()
}

pub fn unhex_vec(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}
