//! Measures the device, see docs/BENCHMARK.md.

use kisi_bench::{Blocks, Case, Work, run};
use kisi_chain::RecentStore;
use kisi_core::Address;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = performance, js_name = now)]
    fn performance_now() -> f64;
}

/// Number of benchmark cases, numbered from zero.
#[wasm_bindgen(js_name = benchCaseCount)]
pub fn bench_case_count() -> usize {
    Case::ALL.len()
}

/// Runs one case and returns its measurement as JSON.
///
/// Cases run one per call so that the page can show progress in between.
#[wasm_bindgen(js_name = runBenchCase)]
pub fn run_bench_case(index: usize, budget_ms: f64) -> Result<String, JsError> {
    let case = *Case::ALL
        .get(index)
        .ok_or_else(|| JsError::new("unknown benchmark case"))?;
    Ok(serde_json::to_string(&run(
        case,
        budget_ms,
        &performance_now,
    ))?)
}

/// Measures whole blocks, with the same storage in memory as the node of this browser.
#[wasm_bindgen]
pub struct BlockBench(Blocks<RecentStore>);

#[wasm_bindgen]
impl BlockBench {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Self, JsError> {
        let store = RecentStore::new(Address::from_bytes([0; Address::LEN]), 10);
        Blocks::new(store).map(Self).map_err(error)
    }

    /// Kinds of blocks, numbered from zero.
    #[wasm_bindgen(js_name = count)]
    pub fn count() -> usize {
        Work::ALL.len()
    }

    /// Runs one kind of block with this much gas, and returns its times as JSON.
    pub fn run(&mut self, index: usize, gas: u32, budget_ms: f64) -> Result<String, JsError> {
        let work = *Work::ALL
            .get(index)
            .ok_or_else(|| JsError::new("unknown kind of block"))?;
        let times = self
            .0
            .measure(work, u64::from(gas), budget_ms, &performance_now)
            .map_err(error)?;
        Ok(serde_json::to_string(&times)?)
    }
}

fn error(error: anyhow::Error) -> JsError {
    JsError::new(&format!("{error:#}"))
}
