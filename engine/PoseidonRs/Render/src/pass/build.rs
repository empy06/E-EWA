use super::*;

/// What the flags of a draw do not say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildContext {
    pub is_in_3d_pass: bool,
    pub is_multitexturing: bool,
    /// Reference value of the alpha test for shadows.
    pub shadow_alpha_ref: u8,
    pub pass_kind_hint: PassKindHint,
}

impl Default for BuildContext {
    fn default() -> Self {
        Self {
            is_in_3d_pass: true,
            is_multitexturing: false,
            shadow_alpha_ref: 0,
            pass_kind_hint: PassKindHint::None,
        }
    }
}

/// The only place that knows what the flags mean for the state of a draw.
pub fn build_render_pass_descriptor(spec: LegacySpec, ctx: &BuildContext) -> RenderPassDescriptor {
    let LegacySpec { routing, material, backend } = spec;
    let common = RenderPassDescriptor {
        // An alpha channel alone (IS_ALPHA, IS_ALPHA_FOG) does not mean that something can be seen
        // through: fences and signs with one still have to write their depth.
        depth: if backend.has(Backend::IS_SHADOW) {
            DepthMode::Shadow
        } else if backend.has(Backend::NO_Z_BUF) {
            DepthMode::Disabled
        } else if backend.has(Backend::NO_Z_WRITE) {
            DepthMode::ReadOnly
        } else {
            DepthMode::Normal
        },
        lighting: if material.has(Material::DISABLE_SUN) {
            LightingMode::SunDisabled
        } else {
            LightingMode::Lit
        },
        surface: if routing.is_on_surface() {
            SurfaceMode::OnSurface
        } else {
            SurfaceMode::Default
        },
        sampler: SamplerMode {
            filter: if backend.has(Backend::POINT_SAMPLING) {
                SamplerFilter::Point
            } else {
                SamplerFilter::Linear
            },
            clamp_u: backend.has(Backend::CLAMP_U),
            clamp_v: backend.has(Backend::CLAMP_V),
        },
        ..Default::default()
    };
    if backend.has(Backend::IS_SHADOW) {
        // The only pass that a place on the surface does not change.
        return RenderPassDescriptor {
            pass: PassKind::WorldShadow,
            shader: ShaderFamily::Shadow,
            blend: BlendMode::Shadow,
            fog: FogMode::Disabled,
            alpha: AlphaMode::Test,
            alpha_ref: ctx.shadow_alpha_ref,
            stencil_exclusion: true,
            lighting: LightingMode::ShadowDarkPolygon,
            ..common
        };
    }
    let descriptor = if backend.has(Backend::IS_LIGHT) {
        RenderPassDescriptor {
            pass: PassKind::WorldLight,
            blend: BlendMode::Additive,
            fog: FogMode::Disabled,
            alpha: AlphaMode::Test,
            alpha_ref: 1,
            lighting: LightingMode::Unlit,
            ..common
        }
    } else if backend.has(Backend::IS_WATER) {
        RenderPassDescriptor {
            pass: PassKind::WorldWater,
            shader: ShaderFamily::Water,
            fog: fog_unless(routing.has(Routing::FOG_DISABLED)),
            tex_gen: if ctx.is_in_3d_pass { TexGenMode::Water } else { TexGenMode::None },
            ..common
        }
    } else if backend.has(Backend::IS_ALPHA_FOG) {
        RenderPassDescriptor {
            pass: PassKind::WorldTransparent,
            blend: BlendMode::AlphaBlend,
            fog: FogMode::AlphaFog,
            alpha: AlphaMode::Test,
            alpha_ref: 1,
            ..common
        }
    } else {
        generic(spec, ctx, common)
    };
    if descriptor.surface == SurfaceMode::OnSurface {
        RenderPassDescriptor { pass: PassKind::SurfaceOverlay, ..descriptor }
    } else {
        descriptor
    }
}

fn fog_unless(disabled: bool) -> FogMode {
    if disabled {
        FogMode::Disabled
    } else {
        FogMode::Enabled
    }
}

/// Opaque, with holes or transparent.
fn generic(
    LegacySpec { routing, backend, .. }: LegacySpec,
    ctx: &BuildContext,
    common: RenderPassDescriptor,
) -> RenderPassDescriptor {
    let (blend, alpha, alpha_ref, world, cockpit) = if backend.has(Backend::IS_ALPHA) {
        let (world, cockpit) = (PassKind::WorldTransparent, PassKind::CockpitTransparent);
        (BlendMode::AlphaBlend, AlphaMode::Test, 1, world, cockpit)
    } else if backend.has(Backend::IS_TRANSPARENT) {
        let (world, cockpit) = (PassKind::WorldCutout, PassKind::CockpitCutout);
        (BlendMode::Opaque, AlphaMode::Test, 0xc0, world, cockpit)
    } else {
        let (world, cockpit) = (PassKind::WorldOpaque, PassKind::CockpitOpaque);
        (BlendMode::Opaque, AlphaMode::Disabled, 0xc0, world, cockpit)
    };
    let pass = match ctx.pass_kind_hint {
        PassKindHint::None => world,
        PassKindHint::Cockpit => cockpit,
        PassKindHint::ScreenSpace3D => PassKind::ScreenSpace3D,
    };
    let second_texture =
        Backend::DETAIL_TEXTURE | Backend::SPECULAR_TEXTURE | Backend::GRASS_TEXTURE;
    let (shader, tex_gen) = if !ctx.is_multitexturing || !backend.has(second_texture) {
        (ShaderFamily::Normal, TexGenMode::None)
    } else if backend.has(Backend::GRASS_TEXTURE) {
        (ShaderFamily::Grass, TexGenMode::Grass)
    } else {
        (ShaderFamily::Detail, TexGenMode::Detail)
    };
    RenderPassDescriptor {
        pass,
        blend,
        fog: fog_unless(routing.has(Routing::NO_DROPDOWN | Routing::FOG_DISABLED)),
        alpha,
        alpha_ref,
        shader,
        tex_gen: if ctx.is_in_3d_pass { tex_gen } else { TexGenMode::None },
        ..common
    }
}
