use std::error::Error;
use std::ffi::CStr;
use std::fmt;

use super::*;

/// A combination of state that no draw should have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescriptorError {
    ShadowShaderInOtherPass,
    WaterShaderInOtherPass,
    ShadowWithoutBlend,
    ShadowWithoutDepth,
    ShadowWithoutStencil,
    ShadowWithoutShader,
    CockpitWithFog,
    ScreenSpaceWithFog,
    OverlayNotOnSurface,
    OnSurfaceInOtherPass,
    BlendWithoutAlpha,
    AlphaFogWithoutBlend,
    LightNotAdditive,
    DarkPolygonInOtherPass,
}

impl DescriptorError {
    /// Ends with a null, because C++ keeps the pointer.
    pub const fn message(self) -> &'static CStr {
        match self {
            Self::ShadowShaderInOtherPass => c"ShaderFamily::Shadow with non-WorldShadow PassKind",
            Self::WaterShaderInOtherPass => c"ShaderFamily::Water with non-WorldWater PassKind",
            Self::ShadowWithoutBlend => c"WorldShadow pass without BlendMode::Shadow",
            Self::ShadowWithoutDepth => c"WorldShadow pass without Shadow DepthMode",
            Self::ShadowWithoutStencil => c"WorldShadow pass without stencilExclusion",
            Self::ShadowWithoutShader => c"WorldShadow pass without ShaderFamily::Shadow",
            Self::CockpitWithFog => {
                c"Cockpit pass with FogMode::Enabled (cockpit/first-person should have fog disabled)"
            }
            Self::ScreenSpaceWithFog => {
                c"ScreenSpace3D pass with FogMode::Enabled (3D UI should have fog disabled)"
            }
            Self::OverlayNotOnSurface => c"SurfaceOverlay pass without SurfaceMode::OnSurface",
            Self::OnSurfaceInOtherPass => {
                c"SurfaceMode::OnSurface outside SurfaceOverlay/WorldShadow pass"
            }
            Self::BlendWithoutAlpha => {
                c"BlendMode::AlphaBlend with AlphaMode::Disabled (transparent draw with no alpha info)"
            }
            Self::AlphaFogWithoutBlend => c"FogMode::AlphaFog without BlendMode::AlphaBlend",
            Self::LightNotAdditive => c"WorldLight pass without BlendMode::Additive",
            Self::DarkPolygonInOtherPass => {
                c"LightingMode::ShadowDarkPolygon outside WorldShadow pass"
            }
        }
    }
}

impl fmt::Display for DescriptorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message().to_string_lossy())
    }
}

impl Error for DescriptorError {}

/// Finds the first contradiction.
pub fn validate_render_pass_descriptor(d: &RenderPassDescriptor) -> Result<(), DescriptorError> {
    use DescriptorError::*;

    let is_shadow = d.pass == PassKind::WorldShadow;
    let is_cockpit = matches!(
        d.pass,
        PassKind::CockpitOpaque | PassKind::CockpitCutout | PassKind::CockpitTransparent
    );
    let is_on_surface = d.surface == SurfaceMode::OnSurface;
    let is_overlay = d.pass == PassKind::SurfaceOverlay;
    let has_fog = d.fog == FogMode::Enabled;
    let blends = d.blend == BlendMode::AlphaBlend;
    let rules = [
        (d.shader == ShaderFamily::Shadow && !is_shadow, ShadowShaderInOtherPass),
        (d.shader == ShaderFamily::Water && d.pass != PassKind::WorldWater, WaterShaderInOtherPass),
        (is_shadow && d.blend != BlendMode::Shadow, ShadowWithoutBlend),
        (is_shadow && d.depth != DepthMode::Shadow, ShadowWithoutDepth),
        (is_shadow && !d.stencil_exclusion, ShadowWithoutStencil),
        (is_shadow && d.shader != ShaderFamily::Shadow, ShadowWithoutShader),
        (is_cockpit && has_fog, CockpitWithFog),
        (d.pass == PassKind::ScreenSpace3D && has_fog, ScreenSpaceWithFog),
        (is_overlay && !is_on_surface, OverlayNotOnSurface),
        (is_on_surface && !is_overlay && !is_shadow, OnSurfaceInOtherPass),
        (blends && d.alpha == AlphaMode::Disabled, BlendWithoutAlpha),
        (d.fog == FogMode::AlphaFog && !blends, AlphaFogWithoutBlend),
        (d.pass == PassKind::WorldLight && d.blend != BlendMode::Additive, LightNotAdditive),
        (d.lighting == LightingMode::ShadowDarkPolygon && !is_shadow, DarkPolygonInOtherPass),
    ];
    match rules.iter().find(|(broken, _)| *broken) {
        Some(&(_, error)) => Err(error),
        None => Ok(()),
    }
}
