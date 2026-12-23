//! Prints how long a block near the gas limit takes on this machine.

use std::time::Instant;

use kisi_spike_state_evm::scenario::{Load, LoadTest};

fn main() -> anyhow::Result<()> {
    for load in [Load::Compute, Load::Storage] {
        let mut test = LoadTest::new(load)?;
        let mut samples = Vec::new();
        let mut gas = 0;
        for _ in 0..25 {
            let start = Instant::now();
            gas = test.run_block()?;
            samples.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "{load:?}: {gas} gas, median {:.1} ms, max {:.1} ms",
            samples[12], samples[24]
        );
    }
    Ok(())
}
