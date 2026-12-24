//! The rules that turn transactions into blocks and new balances.
//!
//! Nothing here writes to storage. Every function returns a [`StateUpdate`] that
//! the caller stores together with the block.

mod execution;
mod fees;

use std::collections::BTreeMap;

use anyhow::anyhow;

use crate::{
    Address, Genesis, Transaction,
    block::{Block, Header, transactions_root, witness_root},
    crypto::{CryptoError, Domain, Hash, SecretKey, Signature},
    state::{Account, StateKey, StateStore, StateUpdate, commit_genesis},
};
use execution::Execution;

pub use execution::{ApplyError, InvalidTransaction, Ledger};
pub use fees::{intrinsic_gas, next_base_fee, split_fees};

#[derive(Debug, thiserror::Error)]
pub enum BlockError {
    #[error("the block does not follow its parent")]
    WrongParent,
    #[error("the block is not in a later slot than its parent")]
    WrongSlot,
    #[error("it was not this validator's turn")]
    WrongProposer,
    #[error("the base fee is wrong")]
    WrongBaseFee,
    #[error("the header does not match the transactions")]
    WrongRoot,
    #[error("executing the transactions gives another result than the header")]
    WrongResult,
    #[error("the proposer's signature is invalid: {0}")]
    Signature(#[from] CryptoError),
    #[error("transaction {index} is invalid: {reason}")]
    Transaction {
        index: usize,
        reason: InvalidTransaction,
    },
    /// The storage failed. Says nothing about the block.
    #[error(transparent)]
    Storage(#[from] anyhow::Error),
}

/// Creates block 0, which holds the initial balances. It has no signature,
/// because its content follows from the genesis.
pub fn genesis_block(
    genesis: &Genesis,
    empty_store: &impl StateStore,
) -> anyhow::Result<(Header, StateUpdate)> {
    genesis.check()?;
    let changes: BTreeMap<_, _> = genesis
        .balances
        .iter()
        .map(|(address, balance)| {
            let account = Account {
                nonce: 0,
                balance: *balance,
            };
            (StateKey::Account(*address).hash(), encode_account(&account))
        })
        .collect();
    let update = commit_genesis(empty_store, changes)?;
    let header = Header {
        height: 0,
        slot: 0,
        parent: genesis.hash(),
        state_root: update.root,
        transactions_root: transactions_root(&[]),
        witness_root: witness_root(&[]),
        proposer: Address::from_first_key(genesis.proposer(0)),
        gas_used: 0,
        base_fee: genesis.rules.min_base_fee,
    };
    Ok((header, update))
}

/// Accounts that were never used are absent, so an empty one is deleted.
fn encode_account(account: &Account) -> Option<Vec<u8>> {
    (*account != Account::default())
        .then(|| borsh::to_vec(account).expect("writing to a Vec cannot fail"))
}

/// A block that still needs the signature of its proposer.
pub struct Proposal {
    pub header: Header,
    pub transactions: Vec<Transaction>,
    pub update: StateUpdate,
    /// Candidates that can never be included and why. Those that merely did not
    /// fit are not listed.
    pub rejected: Vec<(Hash, InvalidTransaction)>,
}

impl Proposal {
    pub fn sign(self, key: &SecretKey, randomness: &[u8; 32]) -> (Block, StateUpdate) {
        let signature = key.sign(Domain::BlockProposal, &self.header.id(), randomness);
        let block = Block {
            header: self.header,
            transactions: self.transactions,
            signature,
        };
        (block, self.update)
    }
}

/// Builds the block for `slot` from the candidates, in the given order.
pub fn propose_block<S: StateStore>(
    genesis: &Genesis,
    parent: &Header,
    store: &S,
    slot: u64,
    candidates: impl IntoIterator<Item = Transaction>,
) -> Result<Proposal, BlockError> {
    let mut execution = Execution::new(genesis, parent, store, slot)?;
    let mut transactions = Vec::new();
    let mut rejected = Vec::new();
    for tx in candidates {
        match execution.apply(&tx) {
            Ok(()) => transactions.push(tx),
            Err(ApplyError::BlockFull) => {}
            Err(ApplyError::Invalid(reason)) => rejected.push((tx.body.id(), reason)),
            Err(ApplyError::Storage(error)) => return Err(error.into()),
        }
    }
    let (header, update) = execution.finish(&transactions)?;
    Ok(Proposal {
        header,
        transactions,
        update,
        rejected,
    })
}

/// Checks that the validator whose turn it was has signed this header.
///
/// Proves that the chain has really reached this height, even if the blocks in
/// between are still unknown. Only a validator could lie about that.
pub fn verify_proposer(
    genesis: &Genesis,
    header: &Header,
    signature: &Signature,
) -> Result<(), BlockError> {
    let proposer = genesis.proposer(header.slot);
    if header.proposer != Address::from_first_key(proposer) {
        return Err(BlockError::WrongProposer);
    }
    proposer.verify(Domain::BlockProposal, &header.id(), signature)?;
    Ok(())
}

/// Checks everything about a header that needs neither the transactions nor the
/// state. Costs a single signature check, so a node can do this before it spends
/// more time or bandwidth on a block.
///
/// Whether the slot lies in the future depends on the clock, so the caller has
/// to check that.
pub fn verify_header(
    genesis: &Genesis,
    parent: &Header,
    header: &Header,
    signature: &Signature,
) -> Result<(), BlockError> {
    if header.parent != parent.id() || Some(header.height) != parent.height.checked_add(1) {
        return Err(BlockError::WrongParent);
    }
    if header.slot <= parent.slot {
        return Err(BlockError::WrongSlot);
    }
    if header.base_fee != next_base_fee(genesis, parent, header.slot) {
        return Err(BlockError::WrongBaseFee);
    }
    verify_proposer(genesis, header, signature)
}

/// Checks a block from another node by executing it again. See [`verify_header`]
/// about blocks from the future.
pub fn verify_block<S: StateStore>(
    genesis: &Genesis,
    parent: &Header,
    store: &S,
    block: &Block,
) -> Result<StateUpdate, BlockError> {
    let header = &block.header;
    verify_header(genesis, parent, header, &block.signature)?;
    if !header.commits_to(&block.transactions) {
        return Err(BlockError::WrongRoot);
    }
    let mut execution = Execution::new(genesis, parent, store, header.slot)?;
    for (index, tx) in block.transactions.iter().enumerate() {
        execution.apply(tx).map_err(|error| match error {
            ApplyError::Invalid(reason) => BlockError::Transaction { index, reason },
            ApplyError::BlockFull => BlockError::WrongResult,
            ApplyError::Storage(error) => BlockError::Storage(error),
        })?;
    }
    let (expected, update) = execution.finish(&block.transactions)?;
    if *header != expected {
        return Err(BlockError::WrongResult);
    }
    Ok(update)
}

fn overflow() -> anyhow::Error {
    anyhow!("balances exceed the total supply, so the stored state is corrupt")
}
