use std::collections::BTreeMap;

use super::{StateStore, StateUpdate};
use crate::crypto::Hash;

/// Keeps the state in memory. For tests and for nodes in a browser.
#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    nodes: BTreeMap<Vec<u8>, Vec<u8>>,
    values: BTreeMap<(Hash, u64), Option<Vec<u8>>>,
}

impl MemoryStore {
    pub fn write(&mut self, update: StateUpdate) {
        self.nodes.extend(update.nodes);
        let version = update.version;
        let values = update.values.into_iter();
        self.values
            .extend(values.map(|(key, value)| ((key, version), value)));
    }
}

impl StateStore for MemoryStore {
    fn node(&self, key: &[u8]) -> anyhow::Result<Option<Vec<u8>>> {
        Ok(self.nodes.get(key).cloned())
    }

    fn value(&self, key: &Hash, version: u64) -> anyhow::Result<Option<Vec<u8>>> {
        let newest = self.values.range((*key, 0)..=(*key, version)).next_back();
        Ok(newest.and_then(|(_, value)| value.clone()))
    }
}
