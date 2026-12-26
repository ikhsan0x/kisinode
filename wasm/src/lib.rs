//! Browser bindings. Meant to run inside a Web Worker: every call blocks.
//!
//! Errors reach JavaScript as short codes such as `wrong_password`, which the
//! page translates. Amounts are strings in KISI, because JavaScript numbers
//! would lose digits.

mod bench;
mod node;
mod signer;
mod wallet;

use std::fmt::Display;

use js_sys::{Array, Uint8Array};
use kisi_chain::{Writes, record_key};
use wasm_bindgen::{JsError, JsValue};

/// An error code, with a detail such as a position after a colon.
fn fail(code: impl Display) -> JsError {
    JsError::new(&code.to_string())
}

/// What to write to the disk, as `[records, forgetBefore]`. A record is
/// `[key, value]`, and everything before the second key is useless now.
fn writes_to_js(writes: Writes) -> Array {
    let bytes = |bytes: &[u8]| JsValue::from(Uint8Array::from(bytes));
    let records = writes
        .records
        .into_iter()
        .map(|(number, record)| Array::of2(&bytes(&record_key(number)), &bytes(&record)));
    let forget_before = writes
        .forget_before
        .map_or(JsValue::UNDEFINED, |number| bytes(&record_key(number)));
    Array::of2(&records.collect::<Array>(), &forget_before)
}

/// Random bytes come from the caller, which gets them from the browser.
fn exactly<const N: usize>(bytes: &[u8]) -> Result<[u8; N], JsError> {
    bytes.try_into().map_err(|_| fail("wrong_length"))
}
