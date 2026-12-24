use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use crate::Node;

/// A node shared between the API, the network and the block producer.
#[derive(Clone)]
pub struct SharedNode(Arc<Shared>);

struct Shared {
    node: Mutex<Node>,
    peers: AtomicUsize,
    syncing: AtomicBool,
}

impl SharedNode {
    pub fn new(node: Node) -> Self {
        Self(Arc::new(Shared {
            node: Mutex::new(node),
            peers: AtomicUsize::new(0),
            syncing: AtomicBool::new(false),
        }))
    }

    /// Waits for exclusive access. Do not hold it across an `await`.
    pub fn lock(&self) -> MutexGuard<'_, Node> {
        // A panic while locked may have left the chain half updated in memory.
        // Going on could produce invalid blocks, so stop instead
        let node = self.0.node.lock();
        node.expect("the node crashed in another thread")
    }

    /// Number of connected nodes.
    pub fn peers(&self) -> usize {
        self.0.peers.load(Ordering::Relaxed)
    }

    /// Whether other nodes have blocks that this one lacks. No blocks may be
    /// produced then.
    pub fn is_syncing(&self) -> bool {
        self.0.syncing.load(Ordering::SeqCst)
    }

    pub(crate) fn set_network(&self, peers: usize, syncing: bool) {
        self.0.peers.store(peers, Ordering::Relaxed);
        self.0.syncing.store(syncing, Ordering::SeqCst);
    }
}
