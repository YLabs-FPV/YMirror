//! Everything of `docs/LINK_PROTOCOL.md`: the messages (`wire`) and a live
//! connection that speaks them to the Pi (`connection`).

pub mod connection;
pub mod wire;

pub use connection::{Link, PORT, is_stall};
pub use wire::{Level, State};
