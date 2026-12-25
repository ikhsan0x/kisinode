//! Shared core of the Kisinode blockchain.
//!
//! Everything here must be deterministic: the same input has to produce the
//! same output on native, Android and WASM. That is why this crate never reads
//! the clock or a random number generator. Callers pass such values in.

pub mod block;
pub mod consensus;
pub mod crypto;
pub mod evm;
pub mod ledger;
pub mod staking;
pub mod state;
pub mod wallet;

mod address;
mod amount;
mod genesis;
mod merkle;
mod transaction;
mod validators;

pub use address::{Address, AddressError};
pub use amount::{Amount, AmountError};
pub use genesis::{ChainSpec, Genesis, GenesisError, Rules, Upgrade};
pub use merkle::merkle_root;
pub use transaction::{
    Action, MAX_TRANSACTION_LEN, Transaction, TransactionBody, TransactionError,
};
pub use validators::{ValidatorSet, Weights};
