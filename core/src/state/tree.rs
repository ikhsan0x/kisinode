use std::{collections::BTreeMap, sync::Arc};

use anyhow::{Result, bail};
use borsh::BorshDeserialize;
use jmt::{
    JellyfishMerkleTree, KeyHash, OwnedValue, SimpleHasher, Version,
    storage::{LeafNode, Node, NodeKey, TreeReader},
};

use super::{Account, StateStore, StateUpdate};
use crate::{
    Address, ValidatorSet,
    crypto::{Hash, PublicKey, sha3_256, tagged_hash},
    evm::Code,
    randomness::Commitments,
    session::Sessions,
    staking::{Newcomer, Overview, Pot, Staker, Validator, Waiting},
};

/// Names one entry of the state.
#[derive(Clone, Copy, Debug)]
pub(crate) enum StateKey {
    Account(Address),
    PublicKey(Address),
    /// Code of a contract.
    Code(Address),
    /// One of the 2^256 slots of a contract.
    Storage(Address, Hash),
    /// The validators that decide on the next block, once they are elected.
    Validators,
    /// Period, rewards and candidates.
    Overview,
    Validator(Address),
    Staker(Address),
    /// Stake that was taken back from a validator in one period.
    Unbonding(Address, u64),
    /// What a validator has shown of its secrets.
    Commitments(Address),
    Sessions(Address),
    /// Stake of a validator that waits for the next election.
    Waiting(Address),
    /// What became of such stake, for those of its owners who have not looked since.
    Joined(Address, u64),
    /// Such stake of one account.
    Newcomers(Address),
}

impl StateKey {
    pub fn hash(self) -> Hash {
        // The first byte keeps the kinds apart
        let period = match self {
            Self::Unbonding(_, period) | Self::Joined(_, period) => period.to_le_bytes(),
            _ => [0; 8],
        };
        let (kind, address, slot): (u8, &[u8], &[u8]) = match &self {
            Self::Account(address) => (0, address.as_bytes(), &[]),
            Self::PublicKey(address) => (1, address.as_bytes(), &[]),
            Self::Code(address) => (2, address.as_bytes(), &[]),
            Self::Storage(address, slot) => (3, address.as_bytes(), slot),
            Self::Validators => (4, &[], &[]),
            Self::Overview => (5, &[], &[]),
            Self::Validator(address) => (6, address.as_bytes(), &[]),
            Self::Staker(address) => (7, address.as_bytes(), &[]),
            Self::Unbonding(address, _) => (8, address.as_bytes(), &period),
            Self::Commitments(address) => (9, address.as_bytes(), &[]),
            Self::Sessions(address) => (10, address.as_bytes(), &[]),
            Self::Waiting(address) => (11, address.as_bytes(), &[]),
            Self::Joined(address, _) => (12, address.as_bytes(), &period),
            Self::Newcomers(address) => (13, address.as_bytes(), &[]),
        };
        tagged_hash("KISI-v1/state-key", &[&[kind], address, slot])
    }
}

/// SHA3-256 for `jmt`, which by itself only accepts `digest` 0.10 hashers.
#[derive(Default)]
struct Hasher(Vec<u8>);

impl SimpleHasher for Hasher {
    fn new() -> Self {
        Self::default()
    }

    fn update(&mut self, data: &[u8]) {
        self.0.extend_from_slice(data);
    }

    fn finalize(self) -> [u8; 32] {
        sha3_256(&[&self.0])
    }
}

/// Lets `jmt` read from our storage trait.
struct Reader<'a, S>(&'a S);

impl<S: StateStore> TreeReader for Reader<'_, S> {
    fn get_node_option(&self, key: &NodeKey) -> Result<Option<Node>> {
        let bytes = self.0.node(&borsh::to_vec(key)?)?;
        Ok(bytes.map(|bytes| borsh::from_slice(&bytes)).transpose()?)
    }

    fn get_value_option(&self, version: Version, key: KeyHash) -> Result<Option<OwnedValue>> {
        self.0.value(&key.0, version)
    }

    fn get_rightmost_leaf(&self) -> Result<Option<(NodeKey, LeafNode)>> {
        bail!("only needed to resume a snapshot, which is not supported")
    }
}

/// The state as it was after one block.
pub(crate) struct State<'a, S> {
    store: &'a S,
    version: u64,
}

// Deriving these would demand a storage that can be copied
impl<S> Copy for State<'_, S> {}
impl<S> Clone for State<'_, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a, S: StateStore> State<'a, S> {
    pub fn new(store: &'a S, version: u64) -> Self {
        Self { store, version }
    }

    pub fn account(&self, address: Address) -> Result<Account> {
        Ok(self.get(StateKey::Account(address))?.unwrap_or_default())
    }

    pub fn public_key(&self, address: Address) -> Result<Option<PublicKey>> {
        self.get(StateKey::PublicKey(address))
    }

    pub fn code(&self, address: Address) -> Result<Option<Arc<Code>>> {
        Ok(self.get(StateKey::Code(address))?.map(Arc::new))
    }

    /// Zero if the slot is empty.
    pub fn storage(&self, address: Address, slot: Hash) -> Result<Hash> {
        let value = self.get(StateKey::Storage(address, slot))?;
        Ok(value.unwrap_or_default())
    }

    /// `None` as long as the validators are appointed.
    pub fn elected(&self) -> Result<Option<ValidatorSet>> {
        let bytes = self
            .store
            .value(&StateKey::Validators.hash(), self.version)?;
        bytes
            .map(|bytes| ValidatorSet::decode_elected(&bytes))
            .transpose()
    }

    /// `None` before the first block with stakes.
    pub fn overview(&self) -> Result<Option<Overview>> {
        self.get(StateKey::Overview)
    }

    pub fn validator(&self, address: Address) -> Result<Option<Validator>> {
        self.get(StateKey::Validator(address))
    }

    pub fn staker(&self, address: Address) -> Result<Staker> {
        Ok(self.get(StateKey::Staker(address))?.unwrap_or_default())
    }

    pub fn unbonding(&self, validator: Address, period: u64) -> Result<Pot> {
        let pot = self.get(StateKey::Unbonding(validator, period))?;
        Ok(pot.unwrap_or_default())
    }

    pub fn waiting(&self, validator: Address) -> Result<Option<Waiting>> {
        self.get(StateKey::Waiting(validator))
    }

    pub fn joined(&self, validator: Address, period: u64) -> Result<Pot> {
        let joined = self.get(StateKey::Joined(validator, period))?;
        Ok(joined.unwrap_or_default())
    }

    pub fn newcomers(&self, address: Address) -> Result<Vec<Newcomer>> {
        Ok(self.get(StateKey::Newcomers(address))?.unwrap_or_default())
    }

    pub fn commitments(&self, validator: Address) -> Result<Commitments> {
        Ok(self
            .get(StateKey::Commitments(validator))?
            .unwrap_or_default())
    }

    pub fn sessions(&self, address: Address) -> Result<Sessions> {
        Ok(self.get(StateKey::Sessions(address))?.unwrap_or_default())
    }

    pub fn root(&self) -> Result<Hash> {
        let reader = Reader(self.store);
        let tree = JellyfishMerkleTree::<_, Hasher>::new(&reader);
        Ok(tree.get_root_hash(self.version)?.0)
    }

    fn get<T: BorshDeserialize>(&self, key: StateKey) -> Result<Option<T>> {
        let bytes = self.store.value(&key.hash(), self.version)?;
        Ok(bytes.map(|bytes| borsh::from_slice(&bytes)).transpose()?)
    }

    /// Computes the next version of the tree. Nothing is written yet.
    pub fn commit(&self, changes: BTreeMap<Hash, Option<Vec<u8>>>) -> Result<StateUpdate> {
        commit(self.store, changes, self.version + 1)
    }
}

/// Computes version 0 of the tree, on top of an empty store.
pub(crate) fn commit_genesis(
    store: &impl StateStore,
    changes: BTreeMap<Hash, Option<Vec<u8>>>,
) -> Result<StateUpdate> {
    commit(store, changes, 0)
}

// Changes come in a BTreeMap, because a hash map would hand them over in a
// different order on every machine
pub(super) fn commit(
    store: &impl StateStore,
    changes: BTreeMap<Hash, Option<Vec<u8>>>,
    version: u64,
) -> Result<StateUpdate> {
    let reader = Reader(store);
    let tree = JellyfishMerkleTree::<_, Hasher>::new(&reader);
    let values = changes
        .iter()
        .map(|(key, value)| (KeyHash(*key), value.clone()));
    let (root, batch) = tree.put_value_set(values, version)?;
    let nodes = batch
        .node_batch
        .nodes()
        .iter()
        .map(|(key, node)| Ok((borsh::to_vec(key)?, borsh::to_vec(node)?)))
        .collect::<Result<_>>()?;
    let stale_nodes = batch
        .stale_node_index_batch
        .iter()
        .map(|index| Ok(borsh::to_vec(&index.node_key)?))
        .collect::<Result<_>>()?;
    Ok(StateUpdate {
        version,
        root: root.0,
        nodes,
        values: changes.into_iter().collect(),
        stale_nodes,
    })
}
