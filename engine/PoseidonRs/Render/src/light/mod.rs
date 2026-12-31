//! Light: the sun and the moon, lamps, materials, and what they make of the vertices of a mesh.
//! `engine/Poseidon/Graphics/Rendering/Lighting`.
//!
//! Left out are what reads configuration, creates or draws things (`Load`, `ToDraw`,
//! `TexMaterialBank`, the constructors), `ConvertSunAngle` and `DoMaterialLightingQ`, which nothing
//! uses, `LightPseudoReflector`, which has no code, and `DoLighting`, which only chooses which of
//! the functions in [`table`] to call.

mod lamp;
mod material;
mod sun;
pub mod table;

pub use lamp::*;
pub use material::*;
pub use sun::*;
