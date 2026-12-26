//! Measures the device, see docs/BENCHMARK.md.

use std::{cell::RefCell, collections::VecDeque, rc::Rc};

use js_sys::Array;
use kisi_bench::{Blocks, Case, Work, run};
use kisi_chain::{RecentStore, Writes};
use kisi_core::Address;
use wasm_bindgen::prelude::*;

use crate::writes_to_js;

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
pub struct BlockBench {
    blocks: Blocks<RecentStore>,
    written: Written,
}

/// What the node would have written after each block, and the milliseconds that
/// packing it took.
type Written = Rc<RefCell<VecDeque<(Writes, f64)>>>;

fn keep(store: &mut RecentStore, written: &Written) {
    let before = performance_now();
    if let Some(writes) = store.take_writes() {
        let ms = performance_now() - before;
        written.borrow_mut().push_back((writes, ms));
    }
}

#[wasm_bindgen]
impl BlockBench {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Self, JsError> {
        let store = RecentStore::new(Address::from_bytes([0; Address::LEN]), 10);
        let mut blocks = Blocks::new(store).map_err(error)?;
        let written = Written::default();
        let queue = written.clone();
        blocks.after_round = Box::new(move |store| keep(store, &queue));
        Ok(Self { blocks, written })
    }

    /// The oldest writes that are not on the disk yet, as
    /// `[records, forgetBefore, packingMs]`. First those of the setup, then those
    /// of each block that was run.
    #[wasm_bindgen(js_name = takeWrites)]
    pub fn take_writes(&mut self) -> Option<Array> {
        if self.written.borrow().is_empty() {
            keep(self.blocks.store_mut(), &self.written);
        }
        let (writes, ms) = self.written.borrow_mut().pop_front()?;
        let writes = writes_to_js(writes);
        writes.push(&ms.into());
        Some(writes)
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
            .blocks
            .measure(work, u64::from(gas), budget_ms, &performance_now)
            .map_err(error)?;
        Ok(serde_json::to_string(&times)?)
    }
}

fn error(error: anyhow::Error) -> JsError {
    JsError::new(&format!("{error:#}"))
}
