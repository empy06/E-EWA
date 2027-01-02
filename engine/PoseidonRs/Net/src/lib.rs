//! Networking: messages, connections and services around them. See `engine/PoseidonRs/STEP4.md`.
//!
//! Sockets, time and threads belong to C++. [`channel`] reaches them through traits.

pub mod channel;
pub mod message;
pub mod rules;
pub mod service;
pub mod session;
pub mod world;
