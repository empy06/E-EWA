//! `ClipFlags` of a vertex: outside of which planes it is, how it is transformed and lit, and its
//! material.

pub const FRONT: u32 = 1;
pub const BACK: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const BOTTOM: u32 = 0x10;
pub const TOP: u32 = 0x20;
/// The six planes of the view.
pub const VIEW: u32 = 0x3f;
/// One more plane.
pub const USER_PLANE: u32 = 0x40;

pub const LAND_MASK: u32 = 0xf00;
pub const LAND_ON: u32 = 0x100;
pub const LAND_UNDER: u32 = 0x200;
pub const LAND_ABOVE: u32 = 0x400;

/// How the vertex is moved: like the others, facing the camera, or facing it but upright.
pub const DECAL_MASK: u32 = 0x3000;
pub const DECAL: u32 = 0x1000;
pub const DECAL_VERTICAL: u32 = 0x2000;

pub const FOG_MASK: u32 = 0xc000;
pub const FOG_DISABLE: u32 = 0x4000;
pub const FOG_SKY: u32 = 0x8000;

pub const LIGHT_MASK: u32 = 0xf_0000;
pub const LIGHT_SKY: u32 = 0x1_0000;
pub const LIGHT_CLOUD: u32 = 0x2_0000;
pub const LIGHT_SUN: u32 = 0x3_0000;
pub const LIGHT_SUN_HALO: u32 = 0x4_0000;
pub const LIGHT_MOON: u32 = 0x5_0000;
pub const LIGHT_MOON_HALO: u32 = 0x6_0000;
pub const LIGHT_STARS: u32 = 0x7_0000;
pub const LIGHT_LINE: u32 = 0x8_0000;

/// The material, or the brightness of a star.
pub const USER_MASK: u32 = 0xff0_0000;
pub const USER_STEP: u32 = 0x10_0000;

/// Everything but the planes.
pub const HINTS: u32 = 0xfff_ff00;
