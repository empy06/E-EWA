//! From `tests/unit/engine/Poseidon/Graphics/test_shadowmap_math.cpp`.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_6};

use super::*;

const UP: Vec3 = v(0.0, 1.0, 0.0);
const DOWN: Vec3 = v(0.0, -1.0, 0.0);

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

#[track_caller]
fn assert_near(a: Vec3, b: Vec3, margin: f32) {
    let d = a - b;
    assert!([d.x, d.y, d.z].iter().all(|d| d.abs() < margin), "{a:?} is not {b:?}");
}

#[track_caller]
fn assert_same_matrix(a: &Mat4, b: &Mat4, margin: f32) {
    assert!(a.m.iter().zip(&b.m).all(|(a, b)| (a - b).abs() <= margin), "{a:?} is not {b:?}");
}

/// Inside the shadow map and between its near and far plane.
fn covers(light_vp: &Mat4, p: Vec3) -> bool {
    let p = light_vp.transform_point(p);
    p.x.abs() <= 1.0001 && p.y.abs() <= 1.0001 && (-0.0001..=1.0001).contains(&p.z)
}

#[test]
fn matrices() {
    let p = v(3.0, -2.0, 5.0);
    assert_eq!(Mat4::IDENTITY.transform_point(p), p);
    let view = Mat4::look_at(v(4.0, 9.0, -3.0), Vec3::ZERO, UP);
    assert_near(view.inverse().transform_point(view.transform_point(p)), p, 1e-3);
    assert_eq!(Mat4::default().inverse(), Mat4::IDENTITY);
}

fn splits<const N: usize>(near: f32, far: f32, lambda: f32) -> [f32; N] {
    let mut splits = [0.0; N];
    cascade_splits(near, far, lambda, &mut splits);
    splits
}

#[test]
fn split_distances() {
    let ends = splits::<4>(2.0, 200.0, 0.5);
    assert_eq!((ends[0], ends[3]), (2.0, 200.0));
    assert!(splits::<5>(1.0, 500.0, 0.7).windows(2).all(|pair| pair[0] < pair[1]));
    // Even, in equal ratios, and half of each.
    for (lambda, middle) in [(0.0, 50.5), (1.0, 10.0), (0.5, 30.25)] {
        assert!((splits::<3>(1.0, 100.0, lambda)[1] - middle).abs() < 1e-3);
    }
}

#[test]
fn frustum_corners() {
    let cube = frustum_corners_ws(&Mat4::IDENTITY);
    assert_eq!([cube[0], cube[2]], [v(-1.0, -1.0, 0.0), v(1.0, 1.0, 0.0)]);
    assert_eq!([cube[4], cube[6]], [v(-1.0, -1.0, 1.0), v(1.0, 1.0, 1.0)]);
    assert_eq!(slice_frustum(&cube, 0.0, 1.0), cube);
    assert_eq!(slice_frustum(&cube, 0.0, 0.5)[4], cube[0].lerp(cube[4], 0.5));

    let view = Mat4::look_at(Vec3::ZERO, v(0.0, 0.0, -1.0), UP);
    let proj = Mat4::perspective(FRAC_PI_3, 1.0, 1.0, 50.0);
    let corners = frustum_corners_ws(&(proj * view).inverse());
    let half_width = FRAC_PI_6.tan();
    assert_near(corners[0], v(-half_width, -half_width, -1.0), 0.01);
    assert!((corners[4].z + 50.0).abs() < 0.1);
}

#[test]
fn ortho_fit() {
    let view = light_view(v(0.3, -1.0, 0.2), UP);
    let points = [v(-8.0, 1.0, -6.0), v(7.0, -2.0, 9.0), v(1.0, 5.0, -3.0)];
    let fit = fit_ortho(&view, &points);
    assert!(points.iter().all(|&p| covers(&(fit.proj * view), p)));
    // The largest z is nearest to the light.
    assert_near(fit.proj.transform_point(fit.min), v(-1.0, -1.0, 1.0), 1e-3);
    assert_near(fit.proj.transform_point(fit.max), v(1.0, 1.0, 0.0), 1e-3);
    assert_eq!(fit_ortho(&view, &[]).proj, Mat4::IDENTITY);
}

#[test]
fn a_shift_by_less_than_a_texel_changes_nothing() {
    let snapped = |x: f32, y: f32| {
        let (min, max) = (v(x, y, -20.0), v(x + 8.0, y + 8.0, -10.0));
        snap_to_texel_grid(&OrthoFit { proj: Mat4::IDENTITY, min, max }, 8).proj
    };
    assert_same_matrix(&snapped(0.0, 0.0), &snapped(0.3, 0.4), 1e-5);
    assert!((snapped(0.0, 0.0).at(0, 3) - snapped(2.0, 0.0).at(0, 3)).abs() > 1e-4);
}

#[test]
fn bias_grows_towards_grazing_light() {
    let head_on = shadow_bias(UP, DOWN, 0.05);
    let grazing = shadow_bias(v(1.0, 0.15, 0.0), DOWN, 0.05);
    assert!(head_on.normal_offset.abs() < 1e-4);
    assert!(grazing.depth > head_on.depth && grazing.normal_offset > head_on.normal_offset);
    let depths = [0, 1, 2, 3, 4, 5, 6, 7, 8].map(|i| {
        let angle = FRAC_PI_2 * (i as f32 / 9.0);
        shadow_bias(v(angle.sin(), angle.cos(), 0.0), DOWN, 0.05).depth
    });
    assert!(depths.windows(2).all(|pair| pair[0] <= pair[1]) && depths[8] <= 0.01);
}

fn from_above() -> Mat4 {
    Mat4::look_at(v(0.0, 20.0, 0.0), Vec3::ZERO, v(0.0, 0.0, -1.0))
}

#[test]
fn places_in_the_map() {
    let light_vp = Mat4::ortho(-10.0, 10.0, -10.0, 10.0, 15.0, 25.0) * from_above();
    let p = v(3.0, 0.0, -2.0);
    let place = world_to_shadow_uv(&light_vp, p);
    assert!(place.in_map);
    let back = shadow_uv_to_world(&light_vp.inverse(), place.u, place.v, place.depth);
    assert_near(back, p, 1e-2);
    assert!(!world_to_shadow_uv(&light_vp, v(100.0, 0.0, 0.0)).in_map);
}

/// Two triangles for a square around the middle.
fn square(half: f32, y: f32) -> [Tri; 2] {
    let [a, b, c, d] =
        [(-half, -half), (half, -half), (half, half), (-half, half)].map(|(x, z)| v(x, y, z));
    [Tri { a, b, c }, Tri { a, b: c, c: d }]
}

#[test]
fn a_roof_casts_a_shadow() {
    // Over a floor, with the sun straight above.
    let tris = [square(10.0, 0.0), square(3.0, 5.0)].concat();
    let points: Vec<_> = tris.iter().flat_map(|tri| [tri.a, tri.b, tri.c]).collect();
    let light_vp = fit_ortho(&from_above(), &points).proj * from_above();
    let map = cpu_raster_depth(&tris, &light_vp, 128);
    assert!(map.depth[64 * 128 + 64] < 0.25);
    let light = |x, z, radius| sample_shadow(&map, &light_vp, v(x, 0.0, z), 0.002, radius);
    assert_eq!((light(0.0, 0.0, 0), light(8.0, 8.0, 0), light(-7.0, 6.0, 1)), (0.0, 1.0, 1.0));
    assert!((0.01..0.99).contains(&light(3.0, 0.0, 1)));

    // A radius that is far larger than the map ends, too.
    assert!(light(0.0, 0.0, i32::MAX) > 0.5);
    let short = DepthMap {
        depth: &map.depth[..10],
        ..DepthMap { width: 128, height: 128, depth: &[][..] }
    };
    assert_eq!(sample_shadow(&short, &light_vp, Vec3::ZERO, 0.002, 0), 1.0);
    assert_eq!(cpu_raster_depth(&tris, &light_vp, -1), DepthMap::default());
}

fn camera() -> Camera {
    Camera {
        position: v(5500.0, 30.0, -4700.0),
        forward: v(0.0, 0.0, -1.0),
        right: v(1.0, 0.0, 0.0),
        up: UP,
        tan_half_x: 0.6,
        tan_half_y: 0.45,
    }
}

fn light() -> LightFit {
    LightFit { sun_dir: v(0.4, -1.0, 0.3).normalize(), up: UP, resolution: 2048, z_pad: 50.0 }
}

#[test]
fn turning_the_camera_keeps_the_size_of_texels() {
    let scale = |turn: f32| {
        let forward = v(turn.sin(), 0.0, turn.cos());
        let camera = Camera { forward, right: forward.cross(UP), ..camera() };
        let corners = camera_frustum_corners_world(&camera, 1.0, 80.0);
        let sphere = frustum_bounding_sphere(&corners);
        let m = cascade_light_vp_world(&corners, 0.0, 1.0, &light());
        (sphere.radius, m.at(0, 0))
    };
    let (a, b) = (scale(0.0), scale(0.9));
    assert!((a.0 / b.0 - 1.0).abs() < 1e-4 && (a.1 / b.1 - 1.0).abs() < 1e-4);
}

#[test]
fn cascades_in_the_world_and_relative_to_the_camera() {
    let camera = Camera { position: v(1200.0, 40.0, -3400.0), ..camera() };
    let corners = camera_frustum_corners_world(&camera, 0.5, 120.0);
    let world = cascade_light_vp_world(&corners, 0.0, 0.3, &light());
    let slice = slice_frustum(&corners, 0.0, 0.3);
    assert!(slice.iter().all(|&corner| covers(&world, corner)));

    let relative = to_camera_relative(&world, camera.position);
    for p in slice {
        let relative_p = relative.transform_point(p - camera.position);
        assert_near(world.transform_point(p), relative_p, 1e-2);
    }
}

#[test]
fn selection() {
    let splits = [10.0, 30.0, 80.0, 150.0];
    let cascades =
        [5.0, 10.0, 25.0, 30.0, 120.0, 150.0].map(|depth| select_cascade(depth, &splits));
    assert_eq!(cascades, [0, 1, 1, 2, 3, 4]);

    let tier = |distance, depth| {
        select_shadow_tier(distance, depth, &[72.0, 180.0], &[72.0, 180.0, 450.0, 900.0])
    };
    assert_eq!([tier(50.0, 40.0), tier(120.0, 100.0), tier(300.0, 200.0)], [0, 1, 2]);
    assert_eq!([tier(800.0, 600.0), tier(800.0, 950.0), tier(200.0, 30.0)], [3, 4, 2]);

    let mode = |special| classify_shadow_caster(special, 0b11, 0b1100);
    assert_eq!([mode(0), mode(0b1_0000)], [CasterMode::Solid; 2]);
    assert_eq!([mode(0b100), mode(0b1_1000)], [CasterMode::AlphaTest; 2]);
    assert_eq!([mode(0b1), mode(0b110)], [CasterMode::Skip; 2]);
}

#[test]
fn fades() {
    let fade = [90.0, 100.0, 125.0, 150.0, 170.0].map(|depth| shadow_far_fade(depth, 150.0, 50.0));
    assert_eq!(fade, [1.0, 1.0, 0.5, 0.0, 0.0]);
    let blend = [20.0, 40.0, 45.0, 50.0, 60.0].map(|depth| cascade_blend_weight(depth, 50.0, 10.0));
    assert_eq!(blend, [0.0, 0.0, 0.5, 1.0, 1.0]);
    assert_eq!(cascade_blend_weight(45.0, 50.0, 0.0), 0.0);
}

fn params(far: f32) -> CascadeBuildParams {
    CascadeBuildParams {
        camera: camera(),
        near: 0.1,
        far,
        sun_dir: v(0.4, -0.8, 0.3),
        count: 4,
        distance_coef: 1.0,
        split_coef: 0.9,
        resolution: 2048,
        z_pad: 50.0,
        omni_count: 2,
        omni_coef: [0.08, 0.2, 0.0, 0.0],
    }
}

#[test]
fn a_set_of_slices() {
    let params = CascadeBuildParams { distance_coef: 0.12, ..params(900.0) };
    let set = build_shadow_cascades(&params);
    assert_eq!((set.count, set.omni_count), (4, 0));
    assert!(set.split_view_dist.windows(2).all(|pair| pair[0] < pair[1]));
    assert!((set.split_view_dist[3] - (0.1 + 0.12 * 899.9)).abs() < 0.1);
    assert!(covers(&set.cam_rel_vp[0], params.camera.forward * (0.5 * set.split_view_dist[0])));
    for (count, clamped) in [(9, 4), (0, 1), (i32::MIN, 1)] {
        let params = CascadeBuildParams { count, ..params };
        assert_eq!(build_shadow_cascades(&params).count, clamped);
    }
}

#[test]
fn a_small_step_keeps_shadows_in_place() {
    // Far from the origin, where a matrix of world coordinates would lose too much.
    let mut params = CascadeBuildParams { resolution: 1024, ..params(108.0) };
    let ground = params.camera.position + params.camera.forward * 2.0;
    let mut place = || {
        let set = build_shadow_cascades(&params);
        let place = set.cam_rel_vp[0].transform_point(ground - params.camera.position);
        params.camera.position = params.camera.position + v(0.002, 0.0, 0.0);
        place
    };
    let (before, after) = (place(), place());
    let texel = 2.0 / 1024.0;
    assert!((before.x - after.x).abs() < 1.5 * texel && (before.y - after.y).abs() < 1.5 * texel);
}

#[test]
fn spheres_reach_behind_the_camera() {
    let vp = omni_sphere_light_vp(camera().position, 100.0, &light());
    for axis in [v(50.0, 0.0, 0.0), v(0.0, 50.0, 0.0), v(0.0, 0.0, 50.0), Vec3::ZERO] {
        assert!(covers(&vp, axis) && covers(&vp, -axis));
    }
    assert!(!covers(&vp, v(500.0, 0.0, 0.0)));

    let set = build_shadow_cascades_tiered(&params(300.0));
    assert_eq!((set.count, set.omni_count), (4, 2));
    let ([r0, r1, none0, none1], splits) = (set.omni_radius, set.split_view_dist);
    assert!((r0 - 24.0).abs() < 0.5 && (r1 - 60.0).abs() < 0.5 && none0 == 0.0 && none1 == 0.0);
    assert!(r1 < splits[2] && splits[2] < splits[3] && (splits[3] - 300.0).abs() < 1.0);
    assert!(covers(&set.cam_rel_vp[0], v(0.5 * r0, 0.0, 0.5 * r0)));

    // The size of texels limits the radius when shadows reach far.
    let [r0, r1, ..] = build_shadow_cascades_tiered(&params(3000.0)).omni_radius;
    assert!(2.0 * r0 / 2048.0 < 0.04 && 2.0 * r1 / 2048.0 < 0.07 && r0 < r1);
}
