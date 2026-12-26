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

use wasm_bindgen::JsError;

/// An error code, with a detail such as a position after a colon.
fn fail(code: impl Display) -> JsError {
    JsError::new(&code.to_string())
}

/// Random bytes come from the caller, which gets them from the browser.
fn exactly<const N: usize>(bytes: &[u8]) -> Result<[u8; N], JsError> {
    bytes.try_into().map_err(|_| fail("wrong_length"))
}
