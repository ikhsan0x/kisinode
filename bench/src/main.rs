//! Prints ML-DSA-44 timings for this machine as JSON.
//!
//! Usage: kisi-bench [milliseconds per case, default 2000]

use std::time::Instant;

use kisi_bench::{Case, run};

fn main() {
    let budget_ms = match std::env::args().nth(1).map(|arg| arg.parse::<f64>()) {
        None => 2000.0,
        Some(Ok(ms)) if ms.is_finite() && ms >= 0.0 => ms,
        Some(_) => {
            eprintln!("usage: kisi-bench [milliseconds per case]");
            std::process::exit(2);
        }
    };

    let start = Instant::now();
    let now_ms = || start.elapsed().as_secs_f64() * 1000.0;
    let results: Vec<_> = Case::ALL
        .into_iter()
        .map(|case| {
            eprintln!("running {case:?}...");
            run(case, budget_ms, &now_ms)
        })
        .collect();

    let report = serde_json::json!({
        "algorithm": "ML-DSA-44",
        "arch": std::env::consts::ARCH,
        "os": std::env::consts::OS,
        "results": results,
    });
    println!("{report:#}");
}
