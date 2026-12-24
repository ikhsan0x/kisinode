//! Shared core of the Kisinode blockchain.
//!
//! Everything here must be deterministic: the same input has to produce the
//! same output on native, Android and WASM. That is why this crate never reads
//! the clock or a random number generator. Callers pass such values in.

pub mod crypto;
pub mod wallet;

mod address;
mod amount;
mod transaction;

pub use address::{Address, AddressError};
pub use amount::{Amount, AmountError};
pub use transaction::{
    Action, MAX_TRANSACTION_LEN, Transaction, TransactionBody, TransactionError,
};
