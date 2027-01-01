//! A Kisinode node: storage, transaction pool, block production and local API.
//!
//! The rules of the blockchain live in `kisi-core`, and what every kind of node
//! has in common in `kisi-chain`. This crate adds what touches the outside world:
//! disk, clock, randomness and network.

pub mod api;
pub mod dashboard;
mod load;
mod messages;
pub mod network;
pub mod rpc;
mod shared;
mod store;

pub use messages::Explain;
pub use shared::SharedNode;
pub use store::Store;

/// The chain of a server, stored in SQLite.
pub type Node = kisi_chain::Node<Store>;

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
