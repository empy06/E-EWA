//! From the `test_render_frame_*.cpp` in `tests/unit/engine/Poseidon/Graphics/Rendering`.

use super::*;
use crate::pass::{
    build_render_pass_descriptor, BuildContext, CullMode, LegacySpec, PassKind, PassKindHint,
    Routing, SurfaceMode,
};

fn draw(routing: Routing, pass_kind_hint: PassKindHint) -> Draw {
    let spec = LegacySpec { routing, ..Default::default() };
    let ctx = BuildContext { pass_kind_hint, ..Default::default() };
    let descriptor = build_render_pass_descriptor(spec, &ctx);
    Draw { descriptor, index_count: 3, ..Default::default() }
}

fn camera() -> CameraView {
    let viewport = Viewport { x: 0, y: 0, width: 1920, height: 1080 };
    CameraView { viewport, ..Default::default() }
}

fn rules(frame: &Frame) -> Vec<&'static str> {
    let text = |violation: &Violation| violation.rule.to_str().unwrap();
    validate_frame(frame).iter().map(text).collect()
}

fn details(frame: &Frame) -> Vec<String> {
    let text = |violation: Violation| String::from_utf8(violation.detail).unwrap();
    validate_frame(frame).into_iter().map(text).collect()
}

fn kinds(scene: &SceneInputs) -> Vec<(FramePassKind, bool, usize)> {
    let passes = build_frame(scene).passes;
    passes.iter().map(|pass| (pass.kind, pass.clear, pass.draws.len())).collect()
}

#[test]
fn passes_in_order() {
    use FramePassKind::*;

    let world = [draw(Routing::default(), PassKindHint::None); 2];
    let cockpit = [draw(Routing::FOG_DISABLED, PassKindHint::Cockpit)];
    let road = [draw(Routing::ON_SURFACE, PassKindHint::None)];
    let mut scene = SceneInputs {
        camera: camera(),
        shadow_draws: &world,
        sky_draws: &world,
        world_opaque_draws: &world,
        surface_overlay_draws: &road,
        cockpit_draws: &cockpit,
        hud_draws: &world,
        ..Default::default()
    };
    let common = [
        (Sky, true, 2),
        (WorldOpaque, false, 2),
        (SurfaceOverlay, false, 1),
        (ScreenSpace, false, 2),
    ];
    assert_eq!(kinds(&scene), common);
    assert_eq!(rules(&build_frame(&scene)), [""; 0]);

    scene.flags =
        SceneFlags { shadows_enabled: true, in_first_person_view: true, hud_enabled: false };
    let all = [
        (ShadowAccum, true, 2),
        (Sky, false, 2),
        (WorldOpaque, false, 2),
        (SurfaceOverlay, false, 1),
        (Cockpit, false, 1),
    ];
    assert_eq!(kinds(&scene), all);
    let stats = build_frame(&scene).stats();
    assert_eq!((stats.pass_count, stats.draw_count, stats.max_draws_in_pass), (5, 8, 2));

    // Something always clears the screen.
    let flags = SceneFlags { hud_enabled: false, ..Default::default() };
    let empty = SceneInputs { hud_draws: &world, flags, ..Default::default() };
    assert_eq!(kinds(&empty), [(ScreenSpace, true, 0)]);
}

#[test]
fn errors_of_the_driver() {
    let scene = SceneInputs {
        camera: camera(),
        current_debug_error_count: 5,
        last_observed_debug_error_count: 3,
        last_debug_message: b"text",
        ..Default::default()
    };
    let expected = "2 new HIGH-severity GL error(s) this frame; last: text";
    assert_eq!(details(&build_frame(&scene)), [expected]);
    let fewer = SceneInputs { last_observed_debug_error_count: 9, ..scene };
    assert_eq!(build_frame(&fewer).new_debug_errors, 0);
}

#[test]
fn draws_in_the_wrong_place() {
    let world = [draw(Routing::default(), PassKindHint::None)];
    let pass = |kind| Pass { kind, clear: false, draws: &world };
    let frame = Frame {
        camera: camera(),
        passes: vec![pass(FramePassKind::Cockpit), pass(FramePassKind::WorldOpaque)],
        ..Default::default()
    };
    let expected = [
        "pass[0] is Cockpit but draw[0] descriptor.pass=0",
        "pass[1] kind=3 out of canonical order (rank=3 after 8)",
    ];
    assert_eq!(details(&frame), expected);
}

#[test]
fn draws_on_a_surface() {
    let mut on_surface = draw(Routing::ON_SURFACE, PassKindHint::None);
    let check = |draw: Draw| {
        let draws = [draw];
        let pass = Pass { kind: FramePassKind::WorldOpaque, clear: true, draws: &draws };
        rules(&Frame { camera: camera(), passes: vec![pass], ..Default::default() })
    };
    on_surface.descriptor.cull = CullMode::None;
    assert_eq!(check(on_surface), [""; 0]);
    on_surface.descriptor.pass = PassKind::WorldOpaque;
    assert_eq!(on_surface.descriptor.surface, SurfaceMode::OnSurface);
    assert_eq!(check(on_surface), ["I-06", "I-09"]);
    on_surface.descriptor.cull = CullMode::Back;
    assert_eq!(check(on_surface), ["I-06"]);
}

#[test]
fn part_of_the_viewport() {
    let check = |left, right, aspect| {
        let mut camera = CameraView { world_left: left, world_right: right, ..camera() };
        camera.projection[0][0] = 1.0;
        camera.projection[1][1] = aspect;
        details(&Frame { camera, ..Default::default() })
    };
    let none: [&str; 0] = [];
    assert_eq!(check(0.25, 0.75, 960.0 / 1080.0), none);
    assert_eq!(check(0.0, 1.0, 21.0 / 9.0), none);
    let expected =
        "world rect aspect 0.888889 vs FOV aspect 1.77778 (cropped world must not stretch)";
    assert_eq!(check(0.25, 0.75, 1920.0 / 1080.0), [expected]);
    assert_eq!(details(&Frame::default()), ["viewport is 0x0"]);
}

#[test]
fn state_of_the_graphics_card() {
    let detail = |violation: Option<Violation>| {
        violation.map(|violation| String::from_utf8(violation.detail).unwrap())
    };
    assert_eq!(detect_black_frame(true, [8, 9, 8], 8), None);
    assert_eq!(detect_black_frame(false, [0; 3], 8), None);
    let expected = "scene had 3D draws but center pixel RGB=(8,0,1) <= 8";
    assert_eq!(detail(detect_black_frame(true, [8, 0, 1], 8)).as_deref(), Some(expected));

    let viewport = camera().viewport;
    let moved = Viewport { x: 2, ..viewport };
    assert_eq!(detect_viewport_mismatch(viewport, moved, 2), None);
    let expected = "GL viewport (2,0,1920,1080) != SceneInputs (0,0,1920,1080)";
    assert_eq!(detail(detect_viewport_mismatch(viewport, moved, 1)).as_deref(), Some(expected));

    assert_eq!(detect_missing_mesh_handles(5, 0), None);
    assert_eq!(detect_missing_mesh_handles(5, 1).unwrap().rule, c"I-22");
    assert_eq!(detect_bind_cache_divergence(0, 7, 7), None);
    assert_eq!(detect_bind_cache_divergence(0, 7, 0).unwrap().rule, c"B-007");
}

#[test]
fn textures() {
    use PixelFormat::*;

    assert_eq!(
        [(1, 1), (64, 16), (32, 128), (0, -5)].map(|(w, h)| max_mip_count(w, h)),
        [1, 7, 8, 1]
    );
    assert_eq!([0, 1, 6, 7, 99, -1].map(|level| mip_dim(64, level)), [64, 32, 1, 1, 1, 64]);
    assert_eq!([64, 4, 5, 1, 0].map(|width| Dxt1.row_stride(width)), [128, 8, 16, 8, 0]);
    assert_eq!([Rgb8, Bgra8, Dxt5].map(|format| format.row_stride(64)), [192, 256, 256]);

    let desc =
        TextureDesc { width: 64, height: 32, mip_count: 7, format: Dxt1, source_has_alpha: false };
    assert_eq!(desc.validate(), Ok(()));
    let cases = [
        (TextureDesc { width: 0, ..desc }, TextureDescError::Width),
        (TextureDesc { height: -1, ..desc }, TextureDescError::Height),
        (TextureDesc { mip_count: 0, ..desc }, TextureDescError::NoMips),
        (TextureDesc { mip_count: 8, ..desc }, TextureDescError::TooManyMips),
        (TextureDesc { width: 65, ..desc }, TextureDescError::WidthNotInBlocks),
        (TextureDesc { height: 30, ..desc }, TextureDescError::HeightNotInBlocks),
        (TextureDesc { source_has_alpha: true, ..desc }, TextureDescError::LosesAlpha),
    ];
    for (desc, error) in cases {
        assert_eq!(desc.validate(), Err(error));
    }
}

#[test]
fn conventions() {
    assert_eq!(winding_2d([[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]]), FRONT_FACE_WINDING);
    assert_eq!(winding_2d([[0.0, 0.0], [0.0, 10.0], [10.0, 0.0]]), WindingOrder::Ccw);
    assert_eq!((VIEW_SPACE_HANDEDNESS.view_forward_z_sign(), PIXEL_CENTRE.offset()), (-1.0, 0.0));

    let flags = MapFlags::WRITE | MapFlags::INVALIDATE_BUFFER;
    assert!(flags.valid_for(BufferUsage::Dynamic) && !flags.valid_for(BufferUsage::Static));
    assert!((MapFlags::WRITE | MapFlags::INVALIDATE_RANGE).valid_for(BufferUsage::Static));
    assert_eq!(Draw::index_byte_offset(3, 2), 6);
}

#[test]
fn fans() {
    let mut indices = vec![7];
    assert_eq!(append_fan_indices(&mut indices, 4, 100), 6);
    assert_eq!(indices, [7, 100, 101, 102, 100, 102, 103]);
    assert_eq!([-1, 2, 3, 8].map(fan_index_count), [0, 0, 3, 18]);
    assert_eq!(append_fan_indices(&mut indices, 2, 0), 0);
}
