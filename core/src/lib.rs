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
pub mod randomness;
pub mod session;
pub mod staking;
pub mod state;
pub mod wallet;

mod address;
mod amount;
mod genesis;
mod merkle;
mod system;
mod transaction;
mod validators;

pub use address::{Address, AddressError};
pub use amount::{Amount, AmountError};
pub use genesis::{
    ChainSpec, Genesis, GenesisError, REVISED_GAS_LIMIT, Rules, SERVICES_GAS_LIMIT, Upgrade,
    is_extended,
};
pub use merkle::merkle_root;
pub use system::{
    CREATE2_FACTORY, CREATEX, HISTORY, KISI_NAMES, KISI_RANDOM, KISI_RANDOM_HEIGHT, KISI_SCHEDULER,
    KISI_VRF, MULTI_SEND, MULTICALL, WRAPPED_KISI,
};
pub use transaction::{
    Action, Extended, MAX_STEPS, MAX_TRANSACTION_LEN, Step, Transaction, TransactionBody,
    TransactionError,
};
pub use validators::{ValidatorSet, Weights};
