//! C interface of `poseidon-render`; declared in `include/PoseidonRs/Render.h`.
//!
//! Structures that consist only of numbers have the same layout on both sides and are passed by
//! value.

mod pass;
mod shadow;

pub use pass::*;
pub use shadow::*;
