/// An enumeration of one byte that has the same numbers as in C++. The first value is the default.
macro_rules! byte_enum {
    ($(#[$doc:meta])* $name:ident {
        $(#[$first_doc:meta])* $first:ident, $($(#[$value_doc:meta])* $value:ident,)*
    }) => {
        $(#[$doc])*
        #[repr(u8)]
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub enum $name {
            $(#[$first_doc])*
            #[default]
            $first,
            $($(#[$value_doc])* $value,)*
        }

        impl $name {
            pub const VALUES: &'static [Self] = &[Self::$first, $(Self::$value,)*];

            pub fn from_u8(value: u8) -> Option<Self> {
                Self::VALUES.get(usize::from(value)).copied()
            }
        }
    };
}
pub(crate) use byte_enum;

byte_enum! {
    PassKind {
        WorldOpaque,
        /// With holes, like leaves.
        WorldCutout,
        /// Blended, from back to front.
        WorldTransparent,
        WorldShadow,
        /// Volumes of light, which are added.
        WorldLight,
        WorldWater,
        /// Roads and marks on the terrain.
        SurfaceOverlay,
        /// The cockpit and what the player holds come after the world.
        CockpitOpaque,
        CockpitCutout,
        CockpitTransparent,
        /// Models that are part of the interface, like the notebook.
        ScreenSpace3D,
    }
}

byte_enum! {
    /// What the flags cannot say about a draw.
    PassKindHint { None, Cockpit, ScreenSpace3D, }
}

byte_enum! {
    DepthMode {
        Normal,
        /// Tested, but not written.
        ReadOnly,
        Disabled,
        /// Darkens each pixel once, with the help of the stencil buffer.
        Shadow,
    }
}

byte_enum! {
    BlendMode { Opaque, AlphaBlend, Additive, Shadow, }
}

byte_enum! {
    FogMode {
        Enabled,
        Disabled,
        /// Alpha fades out instead.
        AlphaFog,
    }
}

byte_enum! {
    CullMode { Back, Front, None, }
}

byte_enum! {
    FrontFaceMode { Cw, Ccw, }
}

byte_enum! {
    AlphaMode { Disabled, Test, Blend, TestAndBlend, }
}

byte_enum! {
    LightingMode { Lit, SunDisabled, Unlit, ShadowDarkPolygon, }
}

byte_enum! {
    /// Where texture coordinates come from, if not from the vertices.
    TexGenMode { None, Fixed, Water, Detail, Grass, }
}

byte_enum! {
    SurfaceMode {
        Default,
        /// Moved a little towards the camera, so that it does not flicker with the terrain.
        OnSurface,
    }
}

byte_enum! {
    SamplerFilter { Linear, Point, }
}

byte_enum! {
    ShaderFamily { Normal, Shadow, Water, Detail, Grass, Flat, }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SamplerMode {
    pub filter: SamplerFilter,
    pub clamp_u: bool,
    pub clamp_v: bool,
}

/// All state of one draw. It has the layout of the C++ structure of this name.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderPassDescriptor {
    pub pass: PassKind,
    pub depth: DepthMode,
    pub blend: BlendMode,
    pub fog: FogMode,
    pub cull: CullMode,
    pub front_face: FrontFaceMode,
    pub alpha: AlphaMode,
    pub lighting: LightingMode,
    pub tex_gen: TexGenMode,
    pub surface: SurfaceMode,
    pub sampler: SamplerMode,
    pub shader: ShaderFamily,
    /// For [`AlphaMode::Test`] and [`AlphaMode::TestAndBlend`].
    pub alpha_ref: u8,
    pub stencil_exclusion: bool,
}

impl RenderPassDescriptor {
    pub const SIZE: usize = 16;

    pub fn to_bytes(self) -> [u8; Self::SIZE] {
        [
            self.pass as u8,
            self.depth as u8,
            self.blend as u8,
            self.fog as u8,
            self.cull as u8,
            self.front_face as u8,
            self.alpha as u8,
            self.lighting as u8,
            self.tex_gen as u8,
            self.surface as u8,
            self.sampler.filter as u8,
            self.sampler.clamp_u.into(),
            self.sampler.clamp_v.into(),
            self.shader as u8,
            self.alpha_ref,
            self.stencil_exclusion.into(),
        ]
    }

    /// `None` if a byte is not a value of its field.
    pub fn from_bytes(bytes: [u8; Self::SIZE]) -> Option<Self> {
        let flag = |byte: u8| (byte < 2).then_some(byte == 1);
        Some(Self {
            pass: PassKind::from_u8(bytes[0])?,
            depth: DepthMode::from_u8(bytes[1])?,
            blend: BlendMode::from_u8(bytes[2])?,
            fog: FogMode::from_u8(bytes[3])?,
            cull: CullMode::from_u8(bytes[4])?,
            front_face: FrontFaceMode::from_u8(bytes[5])?,
            alpha: AlphaMode::from_u8(bytes[6])?,
            lighting: LightingMode::from_u8(bytes[7])?,
            tex_gen: TexGenMode::from_u8(bytes[8])?,
            surface: SurfaceMode::from_u8(bytes[9])?,
            sampler: SamplerMode {
                filter: SamplerFilter::from_u8(bytes[10])?,
                clamp_u: flag(bytes[11])?,
                clamp_v: flag(bytes[12])?,
            },
            shader: ShaderFamily::from_u8(bytes[13])?,
            alpha_ref: bytes[14],
            stencil_exclusion: flag(bytes[15])?,
        })
    }
}

const _: () = assert!(size_of::<RenderPassDescriptor>() == RenderPassDescriptor::SIZE);
