//! What state a draw needs: `RenderFlags.hpp`, `RenderPassDescriptor.hpp`,
//! `BuildRenderPassDescriptor.hpp` and `ValidateRenderPassDescriptor.hpp` in
//! `engine/Poseidon/Graphics/Rendering`, and `PassId` from `Graphics/Core/RenderState.hpp`.
//!
//! Left out: the other structures of `RenderState.hpp`, which only hold state of the OpenGL
//! backend.

mod build;
mod descriptor;
mod flags;
mod id;
mod validate;

pub(crate) use descriptor::byte_enum;

pub use build::{build_render_pass_descriptor, BuildContext};
pub use descriptor::{
    AlphaMode, BlendMode, CullMode, DepthMode, FogMode, FrontFaceMode, LightingMode, PassKind,
    PassKindHint, RenderPassDescriptor, SamplerFilter, SamplerMode, ShaderFamily, SurfaceMode,
    TexGenMode,
};
pub use flags::{Backend, LegacySpec, Material, Routing};
pub use id::PassId;
pub use validate::{validate_render_pass_descriptor, DescriptorError};

#[cfg(test)]
mod tests;
