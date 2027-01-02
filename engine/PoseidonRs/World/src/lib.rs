//! World terrain and simulation leaf math for the Rust port of the Poseidon engine.
//!
//! Everything here reproduces the observable behaviour of the C++ it replaces.
//! See `engine/PoseidonRs/STEP5.md`.

pub mod detection;
pub mod entities;
pub mod scene;
pub mod sim;
pub mod terrain;
pub mod weapons;
