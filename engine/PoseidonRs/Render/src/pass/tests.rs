//! From `test_render_flags.cpp`, `test_build_render_pass_descriptor.cpp` and
//! `test_validate_render_pass_descriptor.cpp` in `tests/unit/engine/Poseidon/Graphics/Rendering`.

use super::*;

const COCKPIT: BuildContext = BuildContext {
    is_in_3d_pass: true,
    is_multitexturing: false,
    shadow_alpha_ref: 0,
    pass_kind_hint: PassKindHint::Cockpit,
};

fn build_in(ctx: &BuildContext, backend: Backend, routing: Routing) -> RenderPassDescriptor {
    build_render_pass_descriptor(LegacySpec { routing, backend, ..Default::default() }, ctx)
}

fn build(backend: Backend) -> RenderPassDescriptor {
    build_in(&BuildContext::default(), backend, Routing::default())
}

#[test]
fn flags_survive_the_split() {
    for bit in 0..32 {
        let spec = LegacySpec::split(1 << bit);
        let groups = [spec.routing.bits(), spec.material.bits(), spec.backend.bits()];
        assert_eq!(groups.iter().filter(|&&bits| bits != 0).count(), 1);
        assert_eq!(spec.merge(), 1 << bit);
    }
    assert_eq!(LegacySpec::split(0xdead_beef).merge(), 0xdead_beef);
}

#[test]
fn world_passes() {
    let expected = RenderPassDescriptor { alpha_ref: 0xc0, ..Default::default() };
    assert_eq!(build(Backend::default()), expected);

    let alpha = build(Backend::IS_ALPHA);
    assert_eq!((alpha.pass, alpha.alpha_ref), (PassKind::WorldTransparent, 1));
    let cutout = build(Backend::IS_TRANSPARENT);
    assert_eq!((cutout.pass, cutout.alpha_ref), (PassKind::WorldCutout, 0xc0));
    let fog = build(Backend::IS_ALPHA_FOG);
    assert_eq!((fog.pass, fog.fog), (PassKind::WorldTransparent, FogMode::AlphaFog));
    let flare = build(Backend::NO_Z_BUF | Backend::IS_LIGHT | Backend::IS_ALPHA_FOG);
    assert_eq!((flare.pass, flare.depth), (PassKind::WorldLight, DepthMode::Disabled));

    // Without the hint, NO_DROPDOWN only stops the fog.
    let near = build_in(&BuildContext::default(), Backend::default(), Routing::NO_DROPDOWN);
    assert_eq!((near.pass, near.fog), (PassKind::WorldOpaque, FogMode::Disabled));
}

#[test]
fn shadows_win_over_everything() {
    let ctx = BuildContext { shadow_alpha_ref: 0x40, ..COCKPIT };
    let d = build_in(&ctx, Backend::IS_SHADOW | Backend::IS_WATER, Routing::ON_SURFACE);
    assert_eq!((d.pass, d.depth, d.alpha_ref), (PassKind::WorldShadow, DepthMode::Shadow, 0x40));
    assert!(d.stencil_exclusion && d.surface == SurfaceMode::OnSurface);
}

#[test]
fn water_and_second_textures() {
    let flat = BuildContext { is_in_3d_pass: false, ..Default::default() };
    assert_eq!(build(Backend::IS_WATER).tex_gen, TexGenMode::Water);
    let water = build_in(&flat, Backend::IS_WATER, Routing::FOG_DISABLED);
    assert_eq!((water.tex_gen, water.fog), (TexGenMode::None, FogMode::Disabled));

    let multi = BuildContext { is_multitexturing: true, ..Default::default() };
    let kind = |ctx: &BuildContext, backend| {
        let d = build_in(ctx, backend, Routing::default());
        (d.shader, d.tex_gen)
    };
    let (detail, grass) = (Backend::DETAIL_TEXTURE, Backend::GRASS_TEXTURE);
    assert_eq!(kind(&multi, detail), (ShaderFamily::Detail, TexGenMode::Detail));
    assert_eq!(kind(&multi, detail | grass), (ShaderFamily::Grass, TexGenMode::Grass));
    assert_eq!(kind(&Default::default(), detail), (ShaderFamily::Normal, TexGenMode::None));
}

#[test]
fn hints_choose_the_pass_of_ordinary_draws() {
    let pass = |ctx, backend| build_in(ctx, backend, Routing::default()).pass;
    let screen = BuildContext { pass_kind_hint: PassKindHint::ScreenSpace3D, ..COCKPIT };
    assert_eq!(pass(&COCKPIT, Backend::default()), PassKind::CockpitOpaque);
    assert_eq!(pass(&COCKPIT, Backend::IS_ALPHA), PassKind::CockpitTransparent);
    assert_eq!(pass(&COCKPIT, Backend::IS_TRANSPARENT), PassKind::CockpitCutout);
    assert_eq!(pass(&screen, Backend::IS_ALPHA), PassKind::ScreenSpace3D);
    assert_eq!(pass(&COCKPIT, Backend::IS_WATER), PassKind::WorldWater);
    for flag in [Routing::ON_SURFACE, Routing::IS_ON_SURFACE] {
        assert_eq!(build_in(&COCKPIT, Backend::default(), flag).pass, PassKind::SurfaceOverlay);
    }
}

#[test]
fn contradictions() {
    let valid = RenderPassDescriptor::default();
    let shadow = build(Backend::IS_SHADOW);
    let error = |d| validate_render_pass_descriptor(&d).err();
    assert_eq!((error(valid), error(shadow)), (None, None));

    use DescriptorError::*;
    let other = PassKind::WorldOpaque;
    let cases = [
        (RenderPassDescriptor { pass: other, ..shadow }, ShadowShaderInOtherPass),
        (RenderPassDescriptor { shader: ShaderFamily::Water, ..valid }, WaterShaderInOtherPass),
        (RenderPassDescriptor { blend: BlendMode::Opaque, ..shadow }, ShadowWithoutBlend),
        (RenderPassDescriptor { depth: DepthMode::Normal, ..shadow }, ShadowWithoutDepth),
        (RenderPassDescriptor { stencil_exclusion: false, ..shadow }, ShadowWithoutStencil),
        (RenderPassDescriptor { shader: ShaderFamily::Normal, ..shadow }, ShadowWithoutShader),
        (RenderPassDescriptor { pass: PassKind::CockpitOpaque, ..valid }, CockpitWithFog),
        (RenderPassDescriptor { pass: PassKind::ScreenSpace3D, ..valid }, ScreenSpaceWithFog),
        (RenderPassDescriptor { pass: PassKind::SurfaceOverlay, ..valid }, OverlayNotOnSurface),
        (RenderPassDescriptor { surface: SurfaceMode::OnSurface, ..valid }, OnSurfaceInOtherPass),
        (RenderPassDescriptor { blend: BlendMode::AlphaBlend, ..valid }, BlendWithoutAlpha),
        (RenderPassDescriptor { fog: FogMode::AlphaFog, ..valid }, AlphaFogWithoutBlend),
        (RenderPassDescriptor { pass: PassKind::WorldLight, ..valid }, LightNotAdditive),
        (
            RenderPassDescriptor { lighting: LightingMode::ShadowDarkPolygon, ..valid },
            DarkPolygonInOtherPass,
        ),
    ];
    for (descriptor, expected) in cases {
        assert_eq!(error(descriptor), Some(expected));
    }
}

#[test]
fn descriptors_as_bytes() {
    let d = build(Backend::IS_SHADOW | Backend::CLAMP_V | Backend::POINT_SAMPLING);
    assert_eq!(RenderPassDescriptor::from_bytes(d.to_bytes()), Some(d));
    for i in 0..RenderPassDescriptor::SIZE {
        let mut bytes = d.to_bytes();
        bytes[i] = 200;
        // Any number is a reference value for alpha.
        assert_eq!(RenderPassDescriptor::from_bytes(bytes).is_some(), i == 14);
    }
}

#[test]
fn lists_of_draws() {
    let id = |backend| PassId::from(LegacySpec { backend, ..Default::default() });
    assert_eq!(id(Backend::default()), PassId::Opaque);
    assert_eq!(id(Backend::NO_Z_BUF | Backend::NO_Z_WRITE), PassId::Sky);
    assert_eq!(id(Backend::NO_Z_WRITE), PassId::Transparent);
    assert_eq!(id(Backend::IS_SHADOW | Backend::IS_LIGHT), PassId::Shadow);
}
