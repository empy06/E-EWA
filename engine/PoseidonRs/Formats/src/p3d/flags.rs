//! Bit values of the flag fields (`ModelFlags.hpp`). The fields themselves are plain `u32`:
//! files contain combinations, and unknown bits, that must survive.

/// [`Vertex::flags`](super::Vertex::flags).
///
/// `USER_MASK` and `USER_STEP` are kept from `ModelFlags.hpp`, but the MLOD loader and the
/// renderer use the `ClipFlags` of `Core/Types.hpp`, where the user bits are `0xFF0_0000`.
pub mod vertex {
    pub const CLIP_FRONT: u32 = 0x0001;
    pub const CLIP_BACK: u32 = 0x0002;
    pub const CLIP_LEFT: u32 = 0x0004;
    pub const CLIP_RIGHT: u32 = 0x0008;
    pub const CLIP_BOTTOM: u32 = 0x0010;
    pub const CLIP_TOP: u32 = 0x0020;
    pub const CLIP_USER: u32 = 0x0040;
    pub const CLIP_ALL: u32 =
        CLIP_FRONT | CLIP_BACK | CLIP_LEFT | CLIP_RIGHT | CLIP_BOTTOM | CLIP_TOP;
    /// Vertex on terrain surface.
    pub const LAND_ON: u32 = 0x0100;
    /// Vertex below terrain.
    pub const LAND_UNDER: u32 = 0x0200;
    /// Vertex above terrain.
    pub const LAND_ABOVE: u32 = 0x0400;
    /// Keep land position.
    pub const LAND_KEEP: u32 = 0x0800;
    pub const LAND_MASK: u32 = 0x0F00;
    /// Normal decal projection.
    pub const DECAL_NORMAL: u32 = 0x1000;
    /// Vertical decal projection.
    pub const DECAL_VERTICAL: u32 = 0x2000;
    pub const DECAL_MASK: u32 = 0x3000;
    /// No fog applied.
    pub const FOG_DISABLE: u32 = 0x4000;
    /// Sky fog.
    pub const FOG_SKY: u32 = 0x8000;
    /// Shadow fog.
    pub const FOG_SHADOW: u32 = 0xC000;
    pub const FOG_MASK: u32 = 0xC000;
    /// Sky lighting (ambient + sky color).
    pub const LIGHT_SKY: u32 = 0x0001_0000;
    /// Cloud lighting (overcast).
    pub const LIGHT_CLOUD: u32 = 0x0002_0000;
    /// Sun lighting (direct).
    pub const LIGHT_SUN: u32 = 0x0003_0000;
    /// Half lighting (POINT_HALFLIGHT).
    pub const LIGHT_HALF: u32 = 0x0008_0000;
    pub const LIGHT_MASK: u32 = 0x000F_0000;
    /// Hidden vertex (not rendered).
    pub const SPECIAL_HIDDEN: u32 = 0x0100_0000;
    pub const SPECIAL_MASK: u32 = 0x0F00_0000;
    pub const USER_MASK: u32 = 0x00FF_0000;
    pub const USER_STEP: u32 = 0x0001_0000;
}

/// [`Polygon::flags`](super::Polygon::flags): the `FACE_*` values of `Data3D.h`.
pub mod face {
    /// No lighting applied (self-illuminated).
    pub const NO_LIGHT: u32 = 0x0001;
    /// Only ambient lighting.
    pub const AMBIENT: u32 = 0x0002;
    /// Full dynamic lighting.
    pub const FULL_LIGHT: u32 = 0x0004;
    /// Light both sides of face.
    pub const BOTH_SIDES_LIGHT: u32 = 0x0020;
    /// Sky lighting.
    pub const SKY_LIGHT: u32 = 0x0080;
    /// Reverse normal for lighting.
    pub const REVERSE_LIGHT: u32 = 0x0010_0000;
    /// Flat shading (no smooth interpolation).
    pub const FLAT_LIGHT: u32 = 0x0020_0000;
    pub const LIGHT_MASK: u32 = 0x0030_00A7;
    /// This face casts shadows.
    pub const IS_SHADOW: u32 = 0x0008;
    /// This face doesn't cast shadows.
    pub const NO_SHADOW: u32 = 0x0010;
    pub const SHADOW_MASK: u32 = 0x0018;
    pub const ZBIAS_MASK: u32 = 0x0300;
    pub const ZBIAS_STEP: u32 = 0x0100;
    /// Start of triangle fan.
    pub const BEGIN_FAN: u32 = 0x0001_0000;
    /// Start of triangle strip.
    pub const BEGIN_STRIP: u32 = 0x0002_0000;
    /// Continue triangle fan.
    pub const CONTINUE_FAN: u32 = 0x0004_0000;
    /// Continue triangle strip.
    pub const CONTINUE_STRIP: u32 = 0x0008_0000;
    pub const FAN_STRIP_MASK: u32 = 0x000F_0000;
    /// Disable texture merging optimization.
    pub const DISABLE_TEX_MERGE: u32 = 0x0100_0000;
    pub const USER_MASK: u32 = 0xFE00_0000;
    pub const USER_STEP: u32 = 0x0200_0000;
    pub const USER_SHIFT: u32 = 25;
}

/// `or_hints` and `and_hints` of meshes and models, and `hints` of sections.
pub mod hints {
    /// Shadow geometry.
    pub const IS_SHADOW: u32 = 0x0001;
    /// Light/flare geometry.
    pub const IS_LIGHT: u32 = 0x0002;
    /// Disable shadow casting.
    pub const NO_SHADOWS: u32 = 0x0004;
    /// Rendered on terrain surface.
    pub const ON_SURFACE: u32 = 0x0008;
    /// Alpha transparency.
    pub const IS_TRANSPARENT: u32 = 0x0010;
    /// Alpha channel present.
    pub const IS_ALPHA: u32 = 0x0020;
    /// Disable Z-buffer writes.
    pub const NO_ZWRITE: u32 = 0x0040;
    /// Glass material (special transparency).
    pub const IS_GLASS: u32 = 0x0080;
    /// Texture tiling enabled.
    pub const NO_CLAMP: u32 = 0x2000;
    /// Clamp U texture coordinate.
    pub const CLAMP_U: u32 = 0x4000;
    /// Clamp V texture coordinate.
    pub const CLAMP_V: u32 = 0x8000;
    /// Has animated texture.
    pub const IS_ANIMATED: u32 = 0x0001_0000;
    /// Alpha order important - cannot reorder.
    pub const IS_ALPHA_ORDERED: u32 = 0x0002_0000;
    /// Disable speed dropdown.
    pub const NO_DROPDOWN: u32 = 0x0004_0000;
    /// Use alpha blending instead of fog.
    pub const IS_ALPHA_FOG: u32 = 0x0008_0000;
    /// Fog disabled for entire object.
    pub const FOG_DISABLED: u32 = 0x0010_0000;
    /// Object constant color is set.
    pub const IS_COLORED: u32 = 0x0020_0000;
    /// Face hidden.
    pub const IS_HIDDEN: u32 = 0x0040_0000;
    /// Face hard-hidden (proxy).
    pub const IS_HIDDEN_PROXY: u32 = 0x1000_0000;
    /// Best mipmap forced.
    pub const BEST_MIPMAP: u32 = 0x0080_0000;
    /// Use default detail texture.
    pub const DETAIL_TEXTURE: u32 = 0x0100_0000;
    /// Use default specular texture.
    pub const SPECULAR_TEXTURE: u32 = 0x0200_0000;
    pub const ZBIAS_MASK: u32 = 0x0C00_0000;
    pub const ZBIAS_STEP: u32 = 0x0400_0000;
    /// Disable texture merging.
    pub const NO_TEX_MERGER: u32 = 0x2000_0000;
    /// Lighting unsuitable for D3D.
    pub const SPEC_LIGHTING: u32 = 0x4000_0000;
    /// Disable sun lighting.
    pub const DISABLE_SUN: u32 = 0x8000_0000;
}

/// [`Mesh::special`](super::Mesh::special): the bits of [`hints`](super::flags::hints) and two more.
pub mod special {
    pub use super::hints::*;

    /// Confirmed on surface (OnSurface = should be placed on surface).
    pub const IS_ON_SURFACE: u32 = 0x0100;
    /// Shadow rendering disabled for this geometry.
    pub const SHADOW_DISABLED: u32 = 0x0200;
}
