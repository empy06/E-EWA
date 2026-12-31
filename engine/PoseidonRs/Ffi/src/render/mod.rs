//! C interface of `poseidon-render`; declared in `include/PoseidonRs/Render.h`.
//!
//! Structures that consist only of numbers have the same layout on both sides and are passed by
//! value.

mod frame;
mod matrix;
mod pass;
mod shadow;
mod window;

// Pictures and text (G4).
mod image;
mod text;
mod texture;

pub use frame::*;
pub use matrix::*;
pub use pass::*;
pub use shadow::*;
pub use window::*;

// Pictures and text (G4).
pub use image::*;
pub use text::*;
pub use texture::*;
