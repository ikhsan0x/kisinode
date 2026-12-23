//! Phase 0b risk check, not production code.
//!
//! Runs a compiled Solidity contract in `revm`, writes the resulting state to a
//! `jmt` tree hashed with SHA3-256, and exposes the roots so that native and
//! browser builds can be compared.

mod evm;
mod store;
mod tree;
mod wasm;

pub mod scenario;

pub use evm::{Chain, ML_DSA_44_ADDRESS, ML_DSA_44_GAS, calls, precompile_input};
pub use store::MemoryStore;
pub use tree::{StateTree, account_key, storage_key};
