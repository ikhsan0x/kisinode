use wasm_bindgen::prelude::*;

use crate::scenario;

/// State root of every block in the fixed history, separated by commas.
#[wasm_bindgen(js_name = stateRoots)]
pub fn state_roots() -> Result<String, JsError> {
    scenario::roots()
        .map(|roots| roots.join(","))
        .map_err(|error| JsError::new(&format!("{error:?}")))
}

/// Load test for one kind of block: 0 for compute, 1 for storage.
#[wasm_bindgen]
pub struct BlockLoad(scenario::LoadTest);

#[wasm_bindgen]
impl BlockLoad {
    #[wasm_bindgen(constructor)]
    pub fn new(kind: u8) -> Result<BlockLoad, JsError> {
        let load = match kind {
            0 => scenario::Load::Compute,
            1 => scenario::Load::Storage,
            _ => return Err(JsError::new("unknown load")),
        };
        scenario::LoadTest::new(load)
            .map(Self)
            .map_err(|error| JsError::new(&format!("{error:?}")))
    }

    /// Runs one block and returns the gas it used.
    #[wasm_bindgen(js_name = runBlock)]
    pub fn run_block(&mut self) -> Result<f64, JsError> {
        self.0
            .run_block()
            .map(|gas| gas as f64)
            .map_err(|error| JsError::new(&format!("{error:?}")))
    }
}
