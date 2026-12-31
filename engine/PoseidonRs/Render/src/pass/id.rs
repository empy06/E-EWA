use super::descriptor::byte_enum;
use super::{Backend, LegacySpec};

byte_enum! {
    /// The list a draw is recorded in.
    PassId {
        Opaque,
        Cutout,
        Transparent,
        Shadow,
        Light,
        OnSurface,
        Cockpit,
        Sky,
        Water,
        ScreenSpace,
    }
}

impl PassId {
    /// Also shown by graphics debuggers.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Opaque => "Opaque",
            Self::Cutout => "Cutout",
            Self::Transparent => "Transparent",
            Self::Shadow => "Shadow",
            Self::Light => "Light",
            Self::OnSurface => "OnSurface",
            Self::Cockpit => "Cockpit",
            Self::Sky => "Sky",
            Self::Water => "Water",
            Self::ScreenSpace => "ScreenSpace",
        }
    }
}

impl From<LegacySpec> for PassId {
    /// `SpecToPassId`. Never gives `OnSurface`, `Cockpit` or `ScreenSpace`.
    fn from(spec: LegacySpec) -> Self {
        // The first that is set decides.
        let rules = [
            (Backend::IS_SHADOW, Self::Shadow),
            (Backend::IS_LIGHT, Self::Light),
            (Backend::IS_WATER, Self::Water),
            (Backend::IS_ALPHA_FOG, Self::Transparent),
            (Backend::IS_ALPHA, Self::Transparent),
            (Backend::IS_TRANSPARENT, Self::Cutout),
            (Backend::NO_Z_BUF, Self::Sky),
            (Backend::NO_Z_WRITE, Self::Transparent),
        ];
        rules.iter().find(|(flag, _)| spec.backend.has(*flag)).map_or(Self::Opaque, |&(_, id)| id)
    }
}
