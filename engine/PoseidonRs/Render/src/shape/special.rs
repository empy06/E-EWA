//! The flags of faces ("special") that shapes look at, as plain bits: here all groups are mixed.

use crate::pass::{Backend, Material, Routing};

pub const ON_SURFACE: u32 = Routing::ON_SURFACE.bits();
pub const ALPHA_ORDERED: u32 = Routing::IS_ALPHA_ORDERED.bits();
pub const NO_CLAMP: u32 = Backend::NO_CLAMP.bits();
pub const CLAMP_U: u32 = Backend::CLAMP_U.bits();
pub const CLAMP_V: u32 = Backend::CLAMP_V.bits();
pub const NO_SHADOW: u32 = Routing::NO_SHADOW.bits();
pub const SHADOW_DISABLED: u32 = Routing::SHADOW_DISABLED.bits();
pub const IS_ANIMATED: u32 = Material::IS_ANIMATED.bits();
pub const NO_Z_WRITE: u32 = Backend::NO_Z_WRITE.bits();
pub const IS_SHADOW: u32 = Backend::IS_SHADOW.bits();
pub const IS_ALPHA_FOG: u32 = Backend::IS_ALPHA_FOG.bits();
/// Textures with holes, which shadows have, too.
pub const SEE_THROUGH: u32 = Backend::IS_ALPHA.bits() | Backend::IS_TRANSPARENT.bits();
pub const HIDDEN: u32 = Routing::IS_HIDDEN.bits() | Routing::IS_HIDDEN_PROXY.bits();
