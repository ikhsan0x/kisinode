//! How Kisinode nodes talk to each other.
//!
//! This crate only decides what to send. It opens no connections, reads no clock
//! and starts no threads, so the same code serves WebSocket, WebRTC, and tests
//! that simulate a whole network in memory.

mod engine;
mod message;

pub use engine::{
    BATCH, Chain, DisconnectReason, Engine, ImportError, Output, PeerId, Piece, Relevance,
    TransactionVerdict,
};
pub use message::{Hello, MAX_MESSAGE_LEN, Message, NewBlock, NewProposal};
