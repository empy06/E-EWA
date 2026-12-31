//! The three groups of the 32 flags that materials, faces and draws carry ("special").

use std::ops::{BitAnd, BitOr};

/// A group of flags; those of different groups cannot be mixed up.
macro_rules! flags {
    ($(#[$doc:meta])* $group:ident { $($name:ident = $bits:literal,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $group(u32);

        impl $group {
            $(pub const $name: Self = Self($bits);)*
            /// All flags of the group.
            pub const ALL: Self = Self($($bits)|*);

            /// Flags of other groups are dropped.
            pub const fn from_bits(bits: u32) -> Self {
                Self(bits & Self::ALL.0)
            }

            pub const fn bits(self) -> u32 {
                self.0
            }

            /// Whether at least one of `flags` is set.
            pub const fn has(self, flags: Self) -> bool {
                self.0 & flags.0 != 0
            }
        }

        impl BitOr for $group {
            type Output = Self;

            fn bitor(self, other: Self) -> Self {
                Self(self.0 | other.0)
            }
        }

        impl BitAnd for $group {
            type Output = Self;

            fn bitand(self, other: Self) -> Self {
                Self(self.0 & other.0)
            }
        }
    };
}

flags! {
    /// Order and visibility of draws in a scene.
    Routing {
        ON_SURFACE = 0x0000_0002,
        IS_ON_SURFACE = 0x0000_0004,
        NO_SHADOW = 0x0000_0020,
        SHADOW_DISABLED = 0x0000_0080,
        IS_ALPHA_ORDERED = 0x0002_0000,
        NO_DROPDOWN = 0x0004_0000,
        FOG_DISABLED = 0x0010_0000,
        IS_COLORED = 0x0020_0000,
        IS_HIDDEN = 0x0040_0000,
        IS_HIDDEN_PROXY = 0x1000_0000,
        NO_TEX_MERGER = 0x2000_0000,
    }
}

flags! {
    /// Material and light of a mesh.
    Material {
        IS_ANIMATED = 0x0001_0000,
        BEST_MIPMAP = 0x0080_0000,
        DISABLE_SUN = 0x8000_0000,
    }
}

flags! {
    /// State of the graphics card.
    Backend {
        GRASS_TEXTURE = 0x0000_0001,
        NO_Z_BUF = 0x0000_0008,
        NO_Z_WRITE = 0x0000_0010,
        IS_SHADOW = 0x0000_0040,
        IS_ALPHA = 0x0000_0100,
        IS_TRANSPARENT = 0x0000_0200,
        IS_WATER = 0x0000_0400,
        IS_LIGHT = 0x0000_0800,
        POINT_SAMPLING = 0x0000_1000,
        NO_CLAMP = 0x0000_2000,
        CLAMP_U = 0x0000_4000,
        CLAMP_V = 0x0000_8000,
        IS_ALPHA_FOG = 0x0008_0000,
        DETAIL_TEXTURE = 0x0100_0000,
        SPECULAR_TEXTURE = 0x0200_0000,
        Z_BIAS_STEP = 0x0400_0000,
        Z_BIAS_MASK_HI = 0x0800_0000,
        SPEC_LIGHTING = 0x4000_0000,
    }
}

// Every flag belongs to one group.
const _: () = {
    let (a, b, c) = (Routing::ALL.0, Material::ALL.0, Backend::ALL.0);
    assert!(a & b == 0 && a & c == 0 && b & c == 0 && a | b | c == u32::MAX);
};

impl Routing {
    /// Roads, tracks and craters, which are drawn onto the terrain.
    pub const fn is_on_surface(self) -> bool {
        self.has(Self::ON_SURFACE) || self.has(Self::IS_ON_SURFACE)
    }
}

/// The flags, by group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LegacySpec {
    pub routing: Routing,
    pub material: Material,
    pub backend: Backend,
}

impl LegacySpec {
    pub const fn split(spec: u32) -> Self {
        Self {
            routing: Routing::from_bits(spec),
            material: Material::from_bits(spec),
            backend: Backend::from_bits(spec),
        }
    }

    pub const fn merge(self) -> u32 {
        self.routing.0 | self.material.0 | self.backend.0
    }
}
