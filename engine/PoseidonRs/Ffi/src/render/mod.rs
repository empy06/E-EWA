//! C interface of `poseidon-render`; declared in `include/PoseidonRs/Render.h`.
//!
//! Structures that consist only of numbers have the same layout on both sides and are passed by
//! value.

mod frame;
mod matrix;
mod pass;
mod shadow;
mod window;

pub use frame::*;
pub use matrix::*;
pub use pass::*;
pub use shadow::*;
pub use window::*;

mod light;
mod mesh;
mod shape;
pub use light::*;
pub use mesh::*;
pub use shape::*;
