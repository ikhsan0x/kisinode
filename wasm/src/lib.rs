//! Browser bindings. Meant to run inside a Web Worker: every call blocks.

use kisi_bench::{Case, run};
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
