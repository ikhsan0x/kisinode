//! Measures how long this computer needs for full blocks, with a chain of its own in
//! a temporary folder.

use std::{path::PathBuf, time::Instant};

use anyhow::{Context, Result, ensure};
use kisi_bench::{BLOCK_GAS, Blocks, Work};
use kisinode::{Store, random};

/// A validator has to check a block and vote for it before the slot is over, and the
/// others have to do the same afterwards.
const LIMIT_MS: f64 = 2_000.0;

#[derive(clap::Args)]
pub struct Options {
    /// Gas of the blocks, in millions. Results are always given for full blocks.
    #[arg(long, default_value_t = 60)]
    gas: u64,
    /// Milliseconds for every kind of block. There are always at least 3 rounds.
    #[arg(long, default_value_t = 500.0)]
    time: f64,
    /// Only these kinds of blocks, separated by commas, for example `change_slot`.
    #[arg(long, value_delimiter = ',')]
    only: Vec<String>,
    /// Blocks whose old versions exist before they are deleted.
    #[arg(long, default_value_t = 3)]
    history: u64,
    /// Count the time of the processor instead of the clock, which other programs on
    /// the same computer do not disturb. Waiting for the disk is then left out. Only on
    /// Linux.
    #[arg(long)]
    cpu: bool,
    /// Folder for the data. It is removed at the end.
    #[arg(long)]
    dir: Option<PathBuf>,
    /// Print JSON for other programs.
    #[arg(long)]
    json: bool,
}

pub fn run(options: &Options) -> Result<()> {
    ensure!(
        (1..=1_000).contains(&options.gas),
        "--gas must be from 1 to 1000"
    );
    let name = format!("kisinode-speed-{:08x}", u32::from_le_bytes(random()));
    let parent = options.dir.clone().unwrap_or_else(std::env::temp_dir);
    let dir = parent.join(name);
    std::fs::create_dir_all(&dir)?;
    let result = measure(options, Store::open(&dir.join("chain.sqlite"))?);
    // The folder was just made here, under a random name
    std::fs::remove_dir_all(&dir)?;
    result
}

fn measure(options: &Options, store: Store) -> Result<()> {
    let start = Instant::now();
    if options.cpu {
        ensure!(processor_ms().is_some(), "--cpu only works on Linux");
    }
    let now = || match processor_ms() {
        Some(time) if options.cpu => time,
        _ => start.elapsed().as_secs_f64() * 1_000.0,
    };
    let works = chosen(&options.only)?;
    let mut blocks = Blocks::new(store)?;
    blocks.keep_history(options.history);
    let mut slowest = 0.0_f64;
    if !options.json {
        println!(
            "Milliseconds for a block with {} million gas:\n",
            BLOCK_GAS / 1_000_000
        );
        println!(
            "{:18} {:>7} {:>7} {:>7} {:>10} {:>10} {:>10}",
            "", "check", "store", "votes", "written", "growth", "results"
        );
    }
    for work in works {
        let times = blocks.measure(work, options.gas * 1_000_000, options.time, &now)?;
        if options.json {
            println!("{}", serde_json::to_string(&times)?);
            continue;
        }
        let scale = if work.is_large() {
            1.0
        } else {
            BLOCK_GAS as f64 / times.gas as f64
        };
        let kilobytes = |bytes: i64| bytes as f64 * scale / 1_000.0;
        println!(
            "{:18} {:>7.0} {:>7.0} {:>7.0} {:>7.0} KB {:>7.0} KB {:>7.0} KB",
            format!("{work:?}"),
            times.check_ms * scale,
            times.store_ms * scale,
            times.votes_ms * scale,
            kilobytes(times.state_bytes as i64),
            kilobytes(times.growth_bytes),
            kilobytes(times.result_bytes as i64),
        );
        slowest = slowest.max((times.check_ms + times.store_ms + times.votes_ms) * scale);
    }
    if !options.json {
        let verdict = if slowest <= LIMIT_MS {
            "fast enough for a validator"
        } else {
            "too slow for a validator"
        };
        println!("\nThe slowest block takes {slowest:.0} ms. This computer is {verdict}.");
    }
    Ok(())
}

fn chosen(names: &[String]) -> Result<Vec<Work>> {
    if names.is_empty() {
        return Ok(Work::ALL.to_vec());
    }
    let find = |name: &String| {
        let named =
            |work: &&Work| serde_json::to_value(work).is_ok_and(|value| value == name.as_str());
        let work = Work::ALL.iter().find(named);
        work.copied()
            .with_context(|| format!("there is no kind of block named {name}"))
    };
    names.iter().map(find).collect()
}

/// Time that the processor has spent on this thread.
fn processor_ms() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
    let nanoseconds: f64 = text.split(' ').next()?.parse().ok()?;
    Some(nanoseconds / 1_000_000.0)
}
