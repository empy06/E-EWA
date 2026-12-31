//! C interface of `poseidon-render`; declared in `include/PoseidonRs/Render.h`.
//!
//! Structures that consist only of numbers have the same layout on both sides and are passed by
//! value.

mod frame;
mod image;
mod light;
mod matrix;
mod mesh;
mod pass;
mod shadow;
mod shape;
mod text;
mod texture;
mod window;

pub use frame::*;
pub use image::*;
pub use light::*;
pub use matrix::*;
pub use mesh::*;
pub use pass::*;
pub(crate) use shadow::elements;
pub use shadow::*;
pub use shape::*;
pub use text::*;
pub use texture::*;
pub use window::*;
