//! Keys on the user's device: seed phrase, accounts and encrypted storage.
//!
//! Nodes never need this module.

mod account;
mod passkey;
mod phrase;
mod vault;

pub use account::Account;
pub use passkey::PasskeySecret;
pub use phrase::{PhraseError, SeedPhrase};
pub use vault::{MIN_PASSWORD_CHARS, Vault, VaultError, VaultRandomness};
