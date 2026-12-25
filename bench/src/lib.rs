//! Benchmark cases shared by the native binary and the browser page.
//!
//! The clock is injected because `std::time::Instant` panics on wasm32, and
//! because browsers round `performance.now()`. To stay accurate with a coarse
//! clock, fast operations are timed in batches instead of one by one.

mod blocks;

pub use blocks::{BLOCK_GAS, BlockTimes, Blocks, Work};

use std::hint::black_box;

use kisi_core::crypto::{Domain, MlDsa44, SignatureScheme, sha3_256};
use serde::Serialize;

/// Size of a simple transfer without its signature, as assumed in docs/PLAN.md.
const TX_BODY_LEN: usize = 120;
/// Transactions that fit in one 100 KB block.
const TXS_PER_BLOCK: usize = 39;
/// Votes needed to finalize with 32 equally weighted validators.
const VOTES_PER_CERTIFICATE: usize = 22;

/// A batch must last at least this long for a 1 ms clock to be good enough.
const MIN_BATCH_MS: f64 = 10.0;
const MIN_BATCHES: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Case {
    Keygen,
    Sign,
    /// Public key seen for the first time: it has to be parsed and expanded.
    VerifyNewKey,
    /// Public key already expanded and cached.
    VerifyCachedKey,
    /// One full block, every transaction from a different sender.
    VerifyBlock,
    /// One finality certificate with cached validator keys (light node work).
    VerifyCertificate,
}

impl Case {
    pub const ALL: [Self; 6] = [
        Self::Keygen,
        Self::Sign,
        Self::VerifyNewKey,
        Self::VerifyCachedKey,
        Self::VerifyBlock,
        Self::VerifyCertificate,
    ];
}

/// Timings in milliseconds per operation.
#[derive(Clone, Debug, Serialize)]
pub struct Measurement {
    pub case: Case,
    pub median_ms: f64,
    /// 95th percentile across batches, not across single operations.
    pub p95_ms: f64,
    pub batches: usize,
    pub ops_per_batch: usize,
}

struct Signed {
    message: Vec<u8>,
    public_key: Vec<u8>,
    signature: Vec<u8>,
}

fn bytes32(label: &str, index: usize) -> [u8; 32] {
    sha3_256(&[label.as_bytes(), &(index as u64).to_le_bytes()])
}

fn fixtures(count: usize, domain: Domain) -> Vec<Signed> {
    (0..count)
        .map(|i| {
            let secret_key = MlDsa44::secret_key_from_seed(&bytes32("seed", i));
            let message = bytes32("message", i).repeat(4)[..TX_BODY_LEN].to_vec();
            Signed {
                signature: MlDsa44::sign(&secret_key, domain, &message, &bytes32("rnd", i)),
                public_key: MlDsa44::public_key_bytes(&secret_key),
                message,
            }
        })
        .collect()
}

fn verify_new_key(tx: &Signed, domain: Domain) {
    let key = MlDsa44::parse_public_key(black_box(&tx.public_key)).unwrap();
    MlDsa44::verify(&key, domain, &tx.message, black_box(&tx.signature)).unwrap();
}

/// Runs one case for roughly `budget_ms`, not counting setup and warm-up.
pub fn run(case: Case, budget_ms: f64, now_ms: &dyn Fn() -> f64) -> Measurement {
    let tx = Domain::Transaction;
    let vote = Domain::Precommit;
    match case {
        Case::Keygen => measure(case, budget_ms, now_ms, |i| {
            let secret_key = MlDsa44::secret_key_from_seed(&bytes32("keygen", i));
            black_box(MlDsa44::public_key_bytes(&secret_key));
        }),
        Case::Sign => {
            let secret_key = MlDsa44::secret_key_from_seed(&bytes32("seed", 0));
            // A new message every time: signing retries a message-dependent
            // number of times, so repeating one message would bias the result
            measure(case, budget_ms, now_ms, |i| {
                let message = bytes32("sign", i).repeat(4);
                black_box(MlDsa44::sign(
                    &secret_key,
                    tx,
                    &message[..TX_BODY_LEN],
                    &bytes32("rnd", i),
                ));
            })
        }
        Case::VerifyNewKey => {
            let txs = fixtures(TXS_PER_BLOCK, tx);
            measure(case, budget_ms, now_ms, |i| {
                verify_new_key(&txs[i % txs.len()], tx);
            })
        }
        Case::VerifyBlock => {
            let txs = fixtures(TXS_PER_BLOCK, tx);
            measure(case, budget_ms, now_ms, |_| {
                txs.iter().for_each(|signed| verify_new_key(signed, tx));
            })
        }
        Case::VerifyCachedKey | Case::VerifyCertificate => {
            let votes = fixtures(VOTES_PER_CERTIFICATE, vote);
            let keys: Vec<_> = votes
                .iter()
                .map(|v| MlDsa44::parse_public_key(&v.public_key).unwrap())
                .collect();
            let verify = |i: usize| {
                let v = &votes[i];
                MlDsa44::verify(&keys[i], vote, &v.message, black_box(&v.signature)).unwrap();
            };
            if case == Case::VerifyCachedKey {
                measure(case, budget_ms, now_ms, |i| verify(i % votes.len()))
            } else {
                measure(case, budget_ms, now_ms, |_| {
                    (0..votes.len()).for_each(verify)
                })
            }
        }
    }
}

fn measure(
    case: Case,
    budget_ms: f64,
    now_ms: &dyn Fn() -> f64,
    mut op: impl FnMut(usize),
) -> Measurement {
    let mut index = 0;
    let mut time_batch = |ops: usize| {
        let start = now_ms();
        for _ in 0..ops {
            op(index);
            index += 1;
        }
        now_ms() - start
    };

    // Grow the batch until it is long enough. This doubles as the warm-up
    let mut ops_per_batch = 1;
    while time_batch(ops_per_batch) < MIN_BATCH_MS {
        ops_per_batch *= 2;
    }

    let mut samples = Vec::new();
    let mut elapsed = 0.0;
    while elapsed < budget_ms || samples.len() < MIN_BATCHES {
        let batch = time_batch(ops_per_batch);
        elapsed += batch;
        samples.push(batch / ops_per_batch as f64);
    }
    samples.sort_by(f64::total_cmp);

    Measurement {
        case,
        median_ms: percentile(&samples, 0.50),
        p95_ms: percentile(&samples, 0.95),
        batches: samples.len(),
        ops_per_batch,
    }
}

/// Nearest-rank percentile of an ascending, non-empty slice.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    let rank = (p * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn percentile_uses_the_nearest_rank() {
        let sorted: Vec<f64> = (1..=20).map(f64::from).collect();
        assert_eq!(percentile(&sorted, 0.50), 10.0);
        assert_eq!(percentile(&sorted, 0.95), 19.0);
        assert_eq!(percentile(&[3.0], 0.95), 3.0);
    }

    #[test]
    fn time_is_reported_per_operation() {
        // A fake clock on which every operation takes exactly 2 ms
        let clock = Cell::new(0.0);
        let result = measure(Case::Sign, 100.0, &|| clock.get(), |_| {
            clock.set(clock.get() + 2.0);
        });
        assert_eq!(result.median_ms, 2.0);
        assert_eq!(result.p95_ms, 2.0);
        assert_eq!(result.ops_per_batch, 8);
        assert_eq!(result.batches, MIN_BATCHES);
    }

    #[test]
    fn every_case_runs() {
        let clock = Cell::new(0.0);
        // Each reading advances the clock, so every batch looks long enough
        let now = || {
            clock.set(clock.get() + MIN_BATCH_MS);
            clock.get()
        };
        for case in Case::ALL {
            assert_eq!(run(case, 0.0, &now).batches, MIN_BATCHES);
        }
    }
}
