//! Graphics: the arithmetic of a frame, geometry and lighting, and the OpenGL backend.
//! See `engine/PoseidonRs/STEP3.md`.

mod number;

pub mod clip_2d;
pub mod color;
pub mod frame;
pub mod matrix;
pub mod mipmap;
pub mod pass;
pub mod shadow;
pub mod window;

pub mod detail;
pub mod light;
pub mod mesh;
pub mod shape;
pub mod transform;

// Pictures and text (G4).
pub mod image;
pub mod text;
pub mod texture;

// The OpenGL backend (G5).
pub mod gl;
