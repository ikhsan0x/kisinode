//! A Kisinode node: storage, transaction pool, block production and local API.
//!
//! The rules of the blockchain live in `kisi-core`. This crate adds everything
//! that touches the outside world: disk, clock, randomness and network.

pub mod api;
pub mod genesis_file;
mod mempool;
mod messages;
pub mod network;
mod node;
mod shared;
mod store;

pub use mempool::PoolError;
pub use messages::Explain;
pub use network::ChainView;
pub use node::{Node, SubmitError};
pub use shared::SharedNode;
pub use store::Store;

/// Time since 1970. Everything in this crate that depends on the date uses this.
pub fn unix_time() -> std::time::Duration {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("the clock is set to a date after 1970")
}

/// Bytes from the operating system's random number generator.
pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the operating system provides randomness");
    bytes
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Reads exactly `N` bytes of hexadecimal text.
pub fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    unhex_vec(text)?.try_into().ok()
}

pub fn unhex_vec(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}
