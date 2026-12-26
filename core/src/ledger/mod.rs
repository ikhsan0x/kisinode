//! The rules that turn transactions into blocks and new balances.
//!
//! Nothing here writes to storage. Every function returns a [`StateUpdate`] that
//! the caller stores together with the block.

mod execution;
mod fees;
mod simulate;

use std::collections::{BTreeMap, BTreeSet};

use anyhow::anyhow;

use crate::{
    Address, ChainSpec, Transaction, ValidatorSet,
    block::{Block, Header, transactions_root, witness_root},
    crypto::{Hash, PublicKey},
    evm::Outcome,
    randomness::Random,
    staking::StakeAction,
    state::{Account, State, StateKey, StateStore, StateUpdate, commit_genesis},
};
use execution::{Execution, Reveal, is_due};
use fees::required_gas_for;

pub use execution::{
    ApplyError, Automatic, AutomaticCall, InvalidTransaction, Ledger, SYSTEM_SENDER, automatic_id,
};
pub use fees::{intrinsic_gas, next_base_fee, required_gas, split_fees};
pub use simulate::{BlockOverride, Override, Sandbox, Simulation, most_gas, trace_block};

/// [`Header::results_root`] as long as there are no contracts.
const NO_RESULTS: Hash = [0; 32];

#[derive(Debug, thiserror::Error)]
pub enum BlockError {
    #[error("the block does not follow its parent")]
    WrongParent,
    #[error("the block follows version {found} of the rules, but version {expected} applies")]
    WrongVersion { expected: u32, found: u32 },
    #[error("other validators decide on this block")]
    WrongValidators,
    #[error("the block is not in a later slot than its parent")]
    WrongSlot,
    #[error("it was not this validator's turn")]
    WrongProposer,
    #[error("the base fee is wrong")]
    WrongBaseFee,
    #[error("the builder has to show the next link of its secrets")]
    WrongLink,
    #[error("the header does not match the transactions")]
    WrongRoot,
    #[error("executing the transactions gives another result than the header")]
    WrongResult,
    #[error("transaction {index} is invalid: {reason}")]
    Transaction {
        index: usize,
        reason: InvalidTransaction,
    },
    /// The storage failed. Says nothing about the block.
    #[error(transparent)]
    Storage(#[from] anyhow::Error),
}

/// Creates block 0, which holds the initial balances. Nobody votes on it,
/// because its content follows from the genesis.
pub fn genesis_block(
    spec: &ChainSpec,
    empty_store: &impl StateStore,
) -> anyhow::Result<(Header, StateUpdate)> {
    let genesis = spec.genesis();
    let mut accounts: BTreeMap<Address, Account> = BTreeMap::new();
    for (address, balance) in &genesis.balances {
        accounts.entry(*address).or_default().balance = *balance;
    }
    for (address, nonce) in &genesis.nonces {
        accounts.entry(*address).or_default().nonce = *nonce;
    }
    let changes = accounts
        .iter()
        .map(|(address, account)| (StateKey::Account(*address).hash(), encode_account(account)))
        .collect();
    let update = commit_genesis(empty_store, changes)?;
    let validators = spec.appointed_after(0);
    let header = Header {
        version: spec.version_at(0),
        height: 0,
        slot: 0,
        parent: spec.hash(),
        state_root: update.root,
        transactions_root: transactions_root(&[]),
        witness_root: witness_root(&[]),
        results_root: NO_RESULTS,
        validators_root: validators.root(),
        proposer: validators.proposer_address(0),
        gas_used: 0,
        base_fee: genesis.rules.min_base_fee,
        random: Random::default(),
    };
    Ok((header, update))
}

/// Accounts that were never used are absent, so an empty one is deleted.
fn encode_account(account: &Account) -> Option<Vec<u8>> {
    (*account != Account::default())
        .then(|| borsh::to_vec(account).expect("writing to a Vec cannot fail"))
}

/// What a block changes, and what each of its transactions did.
#[derive(Clone, Debug)]
pub struct BlockResult {
    pub update: StateUpdate,
    /// In block order.
    pub outcomes: Vec<Outcome>,
    /// The calls that the block has made by itself. Their receipt comes after those of
    /// the transactions in the results root.
    pub automatic: Option<Automatic>,
    /// Validators that this block has elected, who decide from the next one on.
    pub elected: Option<ValidatorSet>,
    /// Every account that the block has touched, as it is afterwards. The state only
    /// knows hashes of their addresses.
    pub accounts: Vec<(Address, Account)>,
}

/// A new block together with its result.
pub struct NewBlock {
    pub block: Block,
    pub result: BlockResult,
    /// Candidates that can never be included and why. Those that merely did not
    /// fit are not listed.
    pub rejected: Vec<(Hash, InvalidTransaction)>,
}

/// Builds the block for `slot` from the candidates, in the given order. Fails if the
/// builder has to show a link of its secrets, see [`build_block_with`].
pub fn build_block<S: StateStore>(
    spec: &ChainSpec,
    parent: &Header,
    store: &S,
    slot: u64,
    candidates: impl IntoIterator<Item = Transaction>,
) -> Result<NewBlock, BlockError> {
    build_block_with(spec, parent, store, slot, None, candidates)
}

/// Like [`build_block`], for a builder that shows this link of its secrets. It has to
/// exactly if [`Ledger::links`] has some for it.
pub fn build_block_with<S: StateStore>(
    spec: &ChainSpec,
    parent: &Header,
    store: &S,
    slot: u64,
    link: Option<Hash>,
    candidates: impl IntoIterator<Item = Transaction>,
) -> Result<NewBlock, BlockError> {
    let validators = validators_after(spec, parent, store)?;
    let reveal = Reveal::Link(link.unwrap_or_default());
    let mut execution = Execution::new(spec, parent, store, slot, validators, reveal)?;
    let mut transactions = Vec::new();
    let mut rejected = Vec::new();
    // Senders with a transaction that did not fit. What they sent after it has to
    // wait as well, and is not wrong
    let mut waiting = BTreeSet::new();
    for tx in candidates {
        if waiting.contains(&tx.body.sender) {
            continue;
        }
        match execution.apply(&tx) {
            Ok(()) => transactions.push(tx),
            Err(ApplyError::BlockFull) => {
                waiting.insert(tx.body.sender);
            }
            Err(ApplyError::Invalid(reason)) => rejected.push((tx.body.id(), reason)),
            Err(ApplyError::Storage(error)) => return Err(error.into()),
        }
    }
    let (header, result) = execution.finish(&transactions)?;
    let block = Block {
        header,
        transactions,
    };
    Ok(NewBlock {
        block,
        result,
        rejected,
    })
}

/// The validators that decide on the block after `parent`, whose state `store` has.
pub fn validators_after<S: StateStore>(
    spec: &ChainSpec,
    parent: &Header,
    store: &S,
) -> anyhow::Result<ValidatorSet> {
    let elected = State::new(store, parent.height).elected()?;
    Ok(elected.unwrap_or_else(|| spec.appointed_after(parent.slot).clone()))
}

/// Checks everything about a header that needs neither the transactions nor the
/// state, so a node can do this before it spends more time or bandwidth.
/// `validators` are those from [`validators_after`].
///
/// Whether the slot lies in the future depends on the clock, and whether the
/// block is final on the votes. The caller has to check both.
pub fn verify_header(
    spec: &ChainSpec,
    parent: &Header,
    validators: &ValidatorSet,
    header: &Header,
) -> Result<(), BlockError> {
    if header.parent != parent.id() || Some(header.height) != parent.height.checked_add(1) {
        return Err(BlockError::WrongParent);
    }
    if header.slot <= parent.slot {
        return Err(BlockError::WrongSlot);
    }
    let expected = spec.version_at(header.slot);
    if header.version != expected {
        let found = header.version;
        return Err(BlockError::WrongVersion { expected, found });
    }
    if header.validators_root != validators.root() {
        return Err(BlockError::WrongValidators);
    }
    if header.proposer != validators.proposer_address(header.slot) {
        return Err(BlockError::WrongProposer);
    }
    if header.base_fee != next_base_fee(spec, parent, header.slot) {
        return Err(BlockError::WrongBaseFee);
    }
    Ok(())
}

/// Whether a block in `slot` on top of `parent` would make an automatic call, so that
/// it is worth building even without transactions. Cheap, since validators ask in every
/// slot.
pub fn has_due_calls<S: StateStore>(
    spec: &ChainSpec,
    parent: &Header,
    store: &S,
    slot: u64,
) -> anyhow::Result<bool> {
    if !spec.services_at(slot) {
        return Ok(false);
    }
    let state = State::new(store, parent.height);
    let time = spec.genesis().slot_time(slot);
    is_due(&|address| state.storage(address, [0; 32]), time)
}

/// Whether the sender could do this in a block after `parent`. Says nothing about
/// the balance, the nonce and the signature of the transaction.
pub fn check_stake<S: StateStore>(
    spec: &ChainSpec,
    parent: &Header,
    store: &S,
    slot: u64,
    (sender, key): (Address, Option<&PublicKey>),
    action: &StakeAction,
) -> Result<(), ApplyError> {
    let validators = validators_after(spec, parent, store)?;
    let execution = Execution::new(spec, parent, store, slot, validators, Reveal::Unknown)
        .map_err(|error| ApplyError::Storage(error.into()))?;
    execution.try_stake(sender, key, action).map(|_| ())
}

/// Checks a block from another node by executing it again. See [`verify_header`]
/// about what remains to be checked.
pub fn verify_block<S: StateStore>(
    spec: &ChainSpec,
    parent: &Header,
    store: &S,
    block: &Block,
) -> Result<BlockResult, BlockError> {
    let header = &block.header;
    let validators = validators_after(spec, parent, store)?;
    verify_header(spec, parent, &validators, header)?;
    if !header.commits_to(&block.transactions) {
        return Err(BlockError::WrongRoot);
    }
    let reveal = Reveal::Link(header.random.reveal);
    let mut execution = Execution::new(spec, parent, store, header.slot, validators, reveal)?;
    for (index, tx) in block.transactions.iter().enumerate() {
        execution.apply(tx).map_err(|error| match error {
            ApplyError::Invalid(reason) => BlockError::Transaction { index, reason },
            ApplyError::BlockFull => BlockError::WrongResult,
            ApplyError::Storage(error) => BlockError::Storage(error),
        })?;
    }
    let (expected, result) = execution.finish(&block.transactions)?;
    if *header != expected {
        return Err(BlockError::WrongResult);
    }
    Ok(result)
}

fn overflow() -> anyhow::Error {
    anyhow!("balances exceed the total supply, so the stored state is corrupt")
}
