//! What one address may demand from the connections to other nodes. All of them share one
//! thread, the one that also decides and votes.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Part of the time of that thread that one address can have in the long run, as one in
/// so many.
const SHARE: u32 = 4;
/// What it can have at once. Enough for many full answers to a node that catches up.
const SAVINGS: Duration = Duration::from_secs(1);
/// Nobody waits longer than this, since others also hear from a slow peer that it lives.
const MAX_DEBT: Duration = Duration::from_secs(3);
/// What a message costs at least.
const MINIMUM: Duration = Duration::from_micros(20);
/// Answers also use up the connection of this node. So many bytes count as one second.
const BYTES_PER_SECOND: usize = 20_000_000;
/// Messages of one address that may wait for the thread. A download brings 17 at once.
const MAX_WAITING: usize = 32;
/// Bytes that may wait to be sent to one address. A node asks for at most half of this at
/// the same time.
const MAX_QUEUED_BYTES: usize = 8_000_000;
/// The same for everybody together. Beyond it, whoever has a lot waiting has to leave.
const MAX_ALL_QUEUED_BYTES: usize = 128_000_000;
const A_LOT: usize = 1_000_000;

/// Of one address, or of one connection if it is not known who is behind that.
pub struct Load {
    /// When this address will have its full savings again.
    full_at: Mutex<Instant>,
    waiting: Arc<Semaphore>,
    queued: AtomicUsize,
}

impl Default for Load {
    fn default() -> Self {
        Self {
            full_at: Mutex::new(Instant::now()),
            waiting: Arc::new(Semaphore::new(MAX_WAITING)),
            queued: AtomicUsize::new(0),
        }
    }
}

impl Load {
    /// Waits until this address may be heard again. Then it holds a place for its message
    /// until what this returns is dropped. Meanwhile nothing is read from it, so the
    /// connection itself slows it down.
    pub async fn turn(&self) -> Option<OwnedSemaphorePermit> {
        let place = self.waiting.clone().acquire_owned().await.ok()?;
        loop {
            let pause = self.pause(Instant::now());
            if pause.is_zero() {
                return Some(place);
            }
            tokio::time::sleep(pause).await;
        }
    }

    fn pause(&self, now: Instant) -> Duration {
        let full_at = *self.full_at.lock().expect("no code panics with this lock");
        full_at
            .saturating_duration_since(now)
            .saturating_sub(SAVINGS * SHARE)
    }

    /// Has to be called after every message, with the time that it took and the length of
    /// the answers.
    pub fn charge(&self, spent: Duration, bytes: usize, now: Instant) {
        let answers = Duration::from_secs_f64(bytes as f64 / BYTES_PER_SECOND as f64);
        let cost = spent.max(MINIMUM) + answers;
        let mut full_at = self.full_at.lock().expect("no code panics with this lock");
        *full_at = ((*full_at).max(now) + cost * SHARE).min(now + (SAVINGS + MAX_DEBT) * SHARE);
    }

    /// Whether there is nothing to remember about it.
    pub fn is_forgettable(&self, now: Instant) -> bool {
        *self.full_at.lock().expect("no code panics with this lock") <= now
    }
}

/// Bytes that wait for all slow peers together.
#[derive(Clone, Default)]
pub struct Backlog(Arc<AtomicUsize>);

/// A message on its way out. Counts until it is dropped.
pub struct Outgoing {
    pub bytes: Vec<u8>,
    len: usize,
    load: Arc<Load>,
    all: Backlog,
}

impl Backlog {
    /// `None` if too much is waiting for this address already.
    pub fn add(&self, bytes: Vec<u8>, load: &Arc<Load>) -> Option<Outgoing> {
        let len = bytes.len();
        // Only one thread adds something, so nothing comes in between
        let own = load.queued.load(Ordering::Relaxed) + len;
        let all = self.0.load(Ordering::Relaxed) + len;
        if own > MAX_QUEUED_BYTES || (all > MAX_ALL_QUEUED_BYTES && own > A_LOT) {
            return None;
        }
        load.queued.fetch_add(len, Ordering::Relaxed);
        self.0.fetch_add(len, Ordering::Relaxed);
        Some(Outgoing {
            bytes,
            len,
            load: load.clone(),
            all: self.clone(),
        })
    }
}

impl Drop for Outgoing {
    fn drop(&mut self) {
        self.load.queued.fetch_sub(self.len, Ordering::Relaxed);
        self.all.0.fetch_sub(self.len, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_needs_much_time_has_to_wait() {
        let load = Load::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        for _ in 0..10 {
            assert_eq!(load.pause(after(0)), Duration::ZERO);
            load.charge(Duration::from_millis(101), 0, after(0));
        }
        assert!(load.pause(after(0)) > Duration::ZERO);
        // A quarter of the time comes back
        assert_eq!(load.pause(after(1)), Duration::ZERO);
        assert!(!load.is_forgettable(after(4)));
        assert!(load.is_forgettable(after(5)));

        // Answers count by their length, whatever they took
        load.charge(Duration::ZERO, BYTES_PER_SECOND * 2, after(10));
        assert!(load.pause(after(13)) > Duration::ZERO);
        assert_eq!(load.pause(after(15)), Duration::ZERO);

        // Nobody is away for so long that others take the connection for dead
        load.charge(Duration::from_secs(1_000), 0, after(20));
        assert_eq!(load.pause(after(20)), MAX_DEBT * SHARE);

        // Small messages are not free
        let load = Load::default();
        for _ in 0..60_000 {
            load.charge(Duration::ZERO, 0, after(0));
        }
        assert!(load.pause(after(0)) > Duration::ZERO);
    }

    #[test]
    fn slow_readers_cannot_fill_the_memory() {
        let backlog = Backlog::default();
        let fill = |load: &Arc<Load>| {
            let answers = std::iter::repeat_with(|| backlog.add(vec![0; 100_000], load));
            answers.map_while(|answer| answer).collect::<Vec<_>>()
        };
        let loads: Vec<_> = (0..30).map(|_| Arc::<Load>::default()).collect();
        let mut held: Vec<_> = loads.iter().map(fill).collect();
        assert_eq!(held[0].len(), MAX_QUEUED_BYTES / 100_000);
        let all = || backlog.0.load(Ordering::Relaxed);
        assert!(all() <= MAX_ALL_QUEUED_BYTES + loads.len() * A_LOT);
        // Others still get small answers
        let other = Arc::<Load>::default();
        assert!(backlog.add(vec![0; 1_000], &other).is_some());
        assert!(backlog.add(vec![0; 1_000], &loads[0]).is_none());
        held.clear();
        assert_eq!(all(), 0);
        assert!(backlog.add(vec![0; 1_000], &loads[0]).is_some());
    }

    #[tokio::test]
    async fn only_some_messages_wait_for_the_thread() {
        let load = Load::default();
        let mut held = Vec::new();
        for _ in 0..MAX_WAITING {
            held.push(load.turn().await.unwrap());
        }
        let pause = Duration::from_millis(50);
        assert!(tokio::time::timeout(pause, load.turn()).await.is_err());
        held.pop();
        assert!(tokio::time::timeout(pause, load.turn()).await.is_ok());
    }
}
