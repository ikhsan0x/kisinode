use std::collections::BTreeMap;

use anyhow::Result;
use jmt::{JellyfishMerkleTree, KeyHash, RootHash, SimpleHasher, proof::SparseMerkleProof};
use kisi_core::crypto::sha3_256;
use revm::{
    primitives::{Address, U256},
    state::EvmState,
};

use crate::MemoryStore;

/// SHA3-256 for `jmt`, which only accepts `digest` 0.10 hashers by itself.
#[derive(Default)]
pub struct Sha3Hasher(Vec<u8>);

impl SimpleHasher for Sha3Hasher {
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

/// The first byte separates accounts from storage, so keys cannot collide.
pub fn account_key(address: Address) -> KeyHash {
    KeyHash(sha3_256(&[&[0], address.as_slice()]))
}

pub fn storage_key(address: Address, slot: U256) -> KeyHash {
    KeyHash(sha3_256(&[
        &[1],
        address.as_slice(),
        &slot.to_be_bytes::<32>(),
    ]))
}

/// Pending writes of one block. Ordered, because `revm` reports changes in a
/// hash map whose iteration order must never influence the state root.
#[derive(Default)]
pub struct Changes(BTreeMap<KeyHash, Option<Vec<u8>>>);

impl Changes {
    pub fn record(&mut self, state: &EvmState) {
        for (address, account) in state.iter().filter(|(_, account)| account.is_touched()) {
            let info = &account.info;
            let value = (!info.is_empty()).then(|| {
                let mut bytes = info.nonce.to_be_bytes().to_vec();
                bytes.extend(info.balance.to_be_bytes::<32>());
                bytes.extend(info.code_hash);
                bytes
            });
            self.0.insert(account_key(*address), value);

            for (slot, value) in account.storage.iter().filter(|(_, v)| v.is_changed()) {
                let value = value.present_value();
                // An empty slot is absent from the tree instead of stored as zero
                let value = (!value.is_zero()).then(|| value.to_be_bytes::<32>().to_vec());
                self.0.insert(storage_key(*address, *slot), value);
            }
        }
    }
}

/// Versioned state tree. The version is the block height.
#[derive(Default)]
pub struct StateTree {
    pub store: MemoryStore,
    next_version: u64,
}

impl StateTree {
    fn tree(&self) -> JellyfishMerkleTree<'_, MemoryStore, Sha3Hasher> {
        JellyfishMerkleTree::new(&self.store)
    }

    pub fn commit(&mut self, changes: Changes) -> Result<RootHash> {
        let (root, batch) = self.tree().put_value_set(changes.0, self.next_version)?;
        self.store.write(batch);
        self.next_version += 1;
        Ok(root)
    }

    /// Height of the last committed block.
    pub fn height(&self) -> u64 {
        self.next_version - 1
    }

    /// Value and proof, which is what a light node downloads and checks.
    pub fn prove(
        &self,
        key: KeyHash,
        height: u64,
    ) -> Result<(Option<Vec<u8>>, SparseMerkleProof<Sha3Hasher>)> {
        self.tree().get_with_proof(key, height)
    }

    pub fn root(&self, height: u64) -> Result<RootHash> {
        self.tree().get_root_hash(height)
    }
}
