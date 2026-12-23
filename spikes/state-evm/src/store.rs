use std::collections::BTreeMap;

use anyhow::Result;
use jmt::{
    KeyHash, OwnedValue, Version,
    storage::{LeafNode, Node, NodeKey, StaleNodeIndex, TreeReader, TreeUpdateBatch},
};

/// In-memory storage for the state tree that can drop old versions.
#[derive(Default)]
pub struct MemoryStore {
    nodes: BTreeMap<NodeKey, Node>,
    values: BTreeMap<(KeyHash, Version), Option<OwnedValue>>,
    stale: BTreeMap<Version, Vec<StaleNodeIndex>>,
}

impl MemoryStore {
    pub fn write(&mut self, batch: TreeUpdateBatch) {
        for (key, node) in batch.node_batch.nodes() {
            self.nodes.insert(key.clone(), node.clone());
        }
        for ((version, key), value) in batch.node_batch.values() {
            self.values.insert((*key, *version), value.clone());
        }
        for index in batch.stale_node_index_batch {
            self.stale
                .entry(index.stale_since_version)
                .or_default()
                .push(index);
        }
    }

    /// Drops everything that is only needed to read versions before `oldest`.
    pub fn prune(&mut self, oldest: Version) {
        let kept = self.stale.split_off(&(oldest + 1));
        for index in std::mem::replace(&mut self.stale, kept)
            .into_values()
            .flatten()
        {
            self.nodes.remove(&index.node_key);
        }
        // Keep the newest value at or before `oldest` for every key, unless it
        // is a deletion
        let mut superseded = Vec::new();
        let mut newest: Option<&(KeyHash, Version)> = None;
        for (id, value) in self.values.iter().filter(|((_, v), _)| *v <= oldest) {
            if let Some(previous) = newest.filter(|previous| previous.0 == id.0) {
                superseded.push(*previous);
            }
            newest = Some(id);
            if value.is_none() {
                superseded.push(*id);
            }
        }
        for id in superseded {
            self.values.remove(&id);
        }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn value_count(&self) -> usize {
        self.values.len()
    }
}

impl TreeReader for MemoryStore {
    fn get_node_option(&self, key: &NodeKey) -> Result<Option<Node>> {
        Ok(self.nodes.get(key).cloned())
    }

    fn get_value_option(&self, max_version: Version, key: KeyHash) -> Result<Option<OwnedValue>> {
        Ok(self
            .values
            .range((key, 0)..=(key, max_version))
            .next_back()
            .and_then(|(_, value)| value.clone()))
    }

    fn get_rightmost_leaf(&self) -> Result<Option<(NodeKey, LeafNode)>> {
        // Only used to resume an interrupted snapshot restore
        anyhow::bail!("not needed for this check")
    }
}
