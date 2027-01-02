//! The chain of one node: blocks, state and the transactions that wait.
//!
//! Servers, browsers and phones all run this code. They differ only in where
//! they keep the data, see [`Storage`]. Like `kisi-core` and `kisi-net`, this
//! crate reads no clock and no random numbers, and opens no files.

mod address;
mod claim;
mod device;
mod duties;
pub mod explorer;
pub mod genesis_file;
mod journal;
mod mempool;
mod node;
mod recent;
mod round;
mod snapshot;
mod stakes;
mod token;
mod transfer;
mod view;

use anyhow::Result;
use kisi_core::{
    Address, ValidatorSet,
    block::{Block, Header},
    consensus::Certificate,
    crypto::Hash,
    evm::Outcome,
    ledger::{Automatic, BlockResult},
    state::{Entry, StateStore, StateUpdate},
};

pub use address::{hex_address, parse_address};
pub use claim::Duty;
pub use device::Device;
pub use journal::{Writes, record_key};
pub use mempool::{Pending, PoolError, Private};
pub use node::{MAX_PRIVATE_SECONDS, Node, SubmitError};
pub use recent::{MAX_LOGS, OwnCalls, OwnTransaction, RecentStore, in_turns, mentions};
pub use round::Fault;
pub use snapshot::{Checkpoint, trusted_slots};
pub use stakes::{OwnStakes, OwnUnbonding, StakedValidator, Stakes};
pub use token::{TOKEN_GAS, TRANSFER_TOPIC, Token, TokenTransfer, printable};
pub use transfer::{
    Fee, Position, Witness, revert_reason, sign, suggested_fee, transaction_len, transfer,
    transfer_gas,
};
pub use view::ChainView;

/// Where a node keeps its blocks and state.
///
/// Errors mean that the storage itself failed, after which the node must stop.
pub trait Storage: StateStore {
    /// Blocks whose state stays available, for example to look up old balances.
    const KEPT_STATES: u64;
    /// Snapshots that stay available for new nodes, see [`Storage::keep_snapshot`].
    const KEPT_SNAPSHOTS: usize;

    fn header(&self, height: u64) -> Result<Option<Header>>;
    /// Header of the newest block, or `None` if there is not even block 0.
    fn tip(&self) -> Result<Option<Header>>;
    /// A complete block, or `None` if it is not available.
    fn block(&self, height: u64) -> Result<Option<Block>>;
    /// Every block from this height up to the tip is available. Not the one whose state
    /// this node has started from, of which there is only the header.
    fn first_block(&self) -> Result<u64>;
    /// Proof that this block and all before it are final. Only kept where
    /// [`keeps_certificate`] says so, and for the newest block.
    fn certificate(&self, height: u64) -> Result<Option<Certificate>>;
    /// Numbers of the validators in the certificate with which this block arrived.
    /// Stays available, unlike the certificate itself.
    fn signers(&self, height: u64) -> Result<Option<Vec<u16>>>;
    /// Addresses and weights of the elected validators with this fingerprint, if they
    /// have decided on any of the blocks here.
    fn electorate(&self, root: &Hash) -> Result<Option<Vec<(Address, u64)>>>;

    /// What each transaction of a block did, or `None` if that was not stored. See
    /// [`Node::outcomes`].
    fn outcomes(&self, height: u64) -> Result<Option<Vec<Outcome>>>;

    /// The calls that a block has made by itself, if it has made any.
    fn automatic(&self, height: u64) -> Result<Option<Automatic>>;

    /// Writes block 0.
    fn append_genesis(&mut self, header: &Header, update: StateUpdate) -> Result<()>;
    /// Writes a block and its result in one step, so that a crash at any moment
    /// leaves either both or neither. Also drops the certificate of the block
    /// before, unless it has to be kept.
    fn append(
        &mut self,
        block: &Block,
        certificate: Option<&Certificate>,
        result: BlockResult,
    ) -> Result<()>;
    /// Drops state that only versions before `oldest` need, except for snapshots.
    fn prune_state(&mut self, oldest: u64) -> Result<()>;
    /// [`Storage::append`] and, if `oldest` is given, [`Storage::prune_state`]. A
    /// storage with transactions should do both in one, which waits for the disk only
    /// once.
    fn append_and_prune(
        &mut self,
        block: &Block,
        certificate: Option<&Certificate>,
        result: BlockResult,
        oldest: Option<u64>,
    ) -> Result<()> {
        self.append(block, certificate, result)?;
        oldest.map_or(Ok(()), |oldest| self.prune_state(oldest))
    }

    /// Blocks whose whole state is kept for new nodes, oldest first.
    fn snapshots(&self) -> Result<Vec<u64>>;
    /// Keeps all entries of the state after this block, until there are
    /// [`Storage::KEPT_SNAPSHOTS`] newer ones. The state must still be available.
    fn keep_snapshot(&mut self, height: u64) -> Result<()>;
    /// Entries of the state after a block with keys from `first` to `last`, sorted.
    /// Only right for snapshots, and for states that were not pruned.
    fn entries(&self, height: u64, first: &Hash, last: &Hash) -> Result<Vec<Entry>>;
    /// Replaces the whole chain by the state after one block, in one step. `electorate`
    /// decides from the next block on. Votes and claims from before are worthless, and
    /// have to be forgotten.
    fn restore(
        &mut self,
        genesis: &Header,
        base: &Header,
        electorate: &ValidatorSet,
        state: StateUpdate,
    ) -> Result<()>;

    /// What this validator must not forget about its votes, see [`Node::vote_with`].
    fn ballot(&self) -> Result<Option<Vec<u8>>>;
    /// Must not return before the data is safe from a crash.
    fn save_ballot(&mut self, ballot: &[u8]) -> Result<()>;

    /// What [`Node::vote_carefully`] remembers. A storage that forgets it is safe, but
    /// makes its validator wait for the next election after every start.
    fn claim(&self) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
    /// Has to be stored together with the block that was written before.
    fn save_claim(&mut self, _claim: &[u8]) -> Result<()> {
        Ok(())
    }
}

/// Whether the certificate of `block` is kept forever. The others are only needed
/// until the next block, since that one confirms all before it. But only to those
/// who know its validators, and they are elected in the blocks before.
pub fn keeps_certificate(block: &Header, next: &Header) -> bool {
    block.height.is_multiple_of(kisi_net::BATCH) || block.validators_root != next.validators_root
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
