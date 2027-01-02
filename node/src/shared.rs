use std::{
    cell::Cell,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use tokio::sync::watch;

use crate::Node;

thread_local! {
    static WAITED: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

/// How long this thread has waited for others until now, who had the node or the turn of
/// [`SharedNode::one_at_a_time`].
pub(crate) fn waited() -> Duration {
    WAITED.get()
}

fn wait_for<T>(lock: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let locked = lock();
    WAITED.set(WAITED.get() + started.elapsed());
    locked
}

/// A node shared between the API and the network.
#[derive(Clone)]
pub struct SharedNode(Arc<Shared>);

struct Shared {
    node: Mutex<Node>,
    /// See [`SharedNode::one_at_a_time`].
    slow: Mutex<()>,
    peers: AtomicUsize,
    private_peers: AtomicUsize,
    syncing: AtomicBool,
    /// Height of the newest block, and how many transactions wait.
    changes: watch::Sender<(u64, usize)>,
}

impl SharedNode {
    pub fn new(node: Node) -> Self {
        Self(Arc::new(Shared {
            node: Mutex::new(node),
            slow: Mutex::new(()),
            peers: AtomicUsize::new(0),
            private_peers: AtomicUsize::new(0),
            syncing: AtomicBool::new(false),
            changes: watch::Sender::default(),
        }))
    }

    /// Waits for exclusive access. Do not hold it across an `await`.
    pub fn lock(&self) -> MutexGuard<'_, Node> {
        // A panic while locked may have left the chain half updated in memory.
        // Going on could produce invalid blocks, so stop instead
        let node = wait_for(|| self.0.node.lock());
        node.expect("the node crashed in another thread")
    }

    /// Held while a request runs contracts without the lock of the node. Only one
    /// does at a time, so that such requests leave the other processors to the blocks.
    pub(crate) fn one_at_a_time(&self) -> MutexGuard<'_, ()> {
        // Nothing is behind it that a panic could leave half done
        let slow = wait_for(|| self.0.slow.lock());
        slow.unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Whether nobody has the turn of [`SharedNode::one_at_a_time`] right now.
    #[cfg(test)]
    pub(crate) fn try_turn(&self) -> bool {
        self.0.slow.try_lock().is_ok()
    }

    /// Number of connected nodes.
    pub fn peers(&self) -> usize {
        self.0.peers.load(Ordering::Relaxed)
    }

    /// How many of them get private transactions from this node.
    pub fn private_peers(&self) -> usize {
        self.0.private_peers.load(Ordering::Relaxed)
    }

    /// Whether other nodes have blocks that this one lacks.
    pub fn is_syncing(&self) -> bool {
        self.0.syncing.load(Ordering::SeqCst)
    }

    /// Tells whenever there is a new block, or a transaction that waits for one.
    pub fn changes(&self) -> watch::Receiver<(u64, usize)> {
        self.0.changes.subscribe()
    }

    /// Has to be called after everything that may have changed the node.
    pub(crate) fn announce(&self, node: &Node) {
        let new = (node.tip().height, node.waiting());
        self.0.changes.send_if_modified(|old| {
            let changed = *old != new;
            *old = new;
            changed
        });
    }

    pub(crate) fn set_network(&self, peers: usize, private_peers: usize, syncing: bool) {
        self.0.peers.store(peers, Ordering::Relaxed);
        let private = &self.0.private_peers;
        private.store(private_peers, Ordering::Relaxed);
        self.0.syncing.store(syncing, Ordering::SeqCst);
    }
}
