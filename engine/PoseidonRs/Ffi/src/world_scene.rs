//! C interface to `poseidon_world::scene` and `poseidon_world::detection`.

use poseidon_core::math::Vector3;
use poseidon_world::detection::{self, DetectorArea};
use poseidon_world::scene::{self, Object2DQuadCorners, SurfaceDrawKey, WatchAngles};

#[no_mangle]
pub extern "C" fn prs_alpha_object_depth(centre_z: f32, radius: f32) -> f32 {
    scene::alpha_object_depth(centre_z, radius)
}

#[no_mangle]
pub extern "C" fn prs_compare_alpha_depth(z_coord_a: f32, z_coord_b: f32) -> i32 {
    scene::compare_alpha_depth(z_coord_a, z_coord_b)
}

#[no_mangle]
pub extern "C" fn prs_surface_pass_order(is_transient_decal: bool) -> i32 {
    scene::surface_pass_order(is_transient_decal)
}

/// # Safety
/// `a` and `b` must be valid, properly aligned pointers (or null, in which case `0` is returned).
#[no_mangle]
pub unsafe extern "C" fn prs_compare_surface_draw(
    a: *const SurfaceDrawKey,
    b: *const SurfaceDrawKey,
) -> i32 {
    if a.is_null() || b.is_null() {
        return 0;
    }
    // SAFETY: caller promises both pointers are valid and properly aligned.
    unsafe { scene::compare_surface_draw(&*a, &*b) }
}

/// # Safety
/// `positions` must point to `positions_len` readable `Vector3` values; `vertices` must point to
/// 4 readable `i32` values; `out` must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_select_object_2d_quad_corners(
    positions: *const Vector3,
    positions_len: usize,
    vertices: *const i32,
    out: *mut Object2DQuadCorners,
) {
    if out.is_null() {
        return;
    }
    if positions.is_null() || vertices.is_null() || positions_len == 0 {
        // SAFETY: `out` is non-null and caller promises it is writable.
        unsafe { out.write(Object2DQuadCorners::default()) };
        return;
    }
    // SAFETY: caller promises `positions` has `positions_len` readable elements.
    let pos_slice = unsafe { std::slice::from_raw_parts(positions, positions_len) };
    // SAFETY: caller promises `vertices` has 4 readable elements.
    let vert_slice = unsafe { std::slice::from_raw_parts(vertices, 4) };
    let verts: [i32; 4] = [vert_slice[0], vert_slice[1], vert_slice[2], vert_slice[3]];
    let corners = scene::select_object_2d_quad_corners(pos_slice, &verts);
    // SAFETY: `out` is non-null and caller promises it is writable.
    unsafe { out.write(corners) };
}

#[no_mangle]
pub extern "C" fn prs_indicator_angle(
    value: f32,
    min_value: f32,
    inv_values_range: f32,
    full_angle: f32,
) -> f32 {
    scene::indicator_angle(value, min_value, inv_values_range, full_angle)
}

/// # Safety
/// `out` must be valid and writable (or null, in which case nothing is written).
#[no_mangle]
pub unsafe extern "C" fn prs_indicator_watch_angles(
    time_of_day: f32,
    reversed: bool,
    out: *mut WatchAngles,
) {
    if out.is_null() {
        return;
    }
    let angles = scene::indicator_watch_angles(time_of_day, reversed);
    // SAFETY: `out` is non-null and caller promises it is writable.
    unsafe { out.write(angles) };
}

/// # Safety
/// `out` must be valid and writable (or null, in which case nothing is written).
#[no_mangle]
pub unsafe extern "C" fn prs_detector_set_area(
    a: f32,
    b: f32,
    angle: f32,
    rectangular: bool,
    out: *mut DetectorArea,
) {
    if out.is_null() {
        return;
    }
    let area = detection::detector_set_area(a, b, angle, rectangular);
    // SAFETY: `out` is non-null and caller promises it is writable.
    unsafe { out.write(area) };
}

/// # Safety
/// All non-null vector pointers must be valid and properly aligned.
#[no_mangle]
pub unsafe extern "C" fn prs_detector_is_inside(
    origin: *const Vector3,
    a: f32,
    rectangular: bool,
    pos: *const Vector3,
    f1: *const Vector3,
    f2: *const Vector3,
) -> bool {
    if origin.is_null() || pos.is_null() || f1.is_null() || f2.is_null() {
        return false;
    }
    // SAFETY: caller promises all pointers are valid and properly aligned.
    let (origin, pos, f1, f2) = unsafe { (*origin, *pos, *f1, *f2) };
    detection::detector_is_inside(origin, a, rectangular, pos, f1, f2)
}

#[no_mangle]
pub extern "C" fn prs_target_fading_spotability(
    now_ms: i32,
    spotability_time_ms: i32,
    spotability: f32,
) -> f32 {
    detection::target_fading_spotability(now_ms, spotability_time_ms, spotability)
}

#[no_mangle]
pub extern "C" fn prs_target_fading_accuracy(
    now_ms: i32,
    accuracy_time_ms: i32,
    accuracy: f32,
) -> f32 {
    detection::target_fading_accuracy(now_ms, accuracy_time_ms, accuracy)
}

/// # Safety
/// `pos_error` and `out` must be valid and properly aligned (if either is null, returns early).
#[no_mangle]
pub unsafe extern "C" fn prs_target_limit_error(
    pos_error: *const Vector3,
    error: f32,
    out: *mut Vector3,
) {
    if pos_error.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `pos_error` is valid and `out` is writable.
    let limited = detection::target_limit_error(unsafe { *pos_error }, error);
    // SAFETY: `out` is non-null and caller promises it is writable.
    unsafe { out.write(limited) };
}

/// # Safety
/// `pos`, `random_table` (1024 floats), and `out` must be valid and properly aligned.
#[no_mangle]
pub unsafe extern "C" fn prs_make_destroyed_vertex(
    pos: *const [f32; 3],
    y_offset: f32,
    seed: i32,
    coef: f32,
    random_table: *const f32,
    out: *mut [f32; 3],
) {
    if pos.is_null() || random_table.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `random_table` holds 1024 readable `f32` elements.
    let table: &[f32; 1024] = unsafe { &*random_table.cast::<[f32; 1024]>() };
    // SAFETY: caller promises `pos` is valid and `out` is writable.
    let res = scene::make_destroyed_vertex(unsafe { *pos }, y_offset, seed, coef, table);
    // SAFETY: `out` is non-null (checked above) and caller guarantees it is writable and aligned.
    unsafe { out.write(res) };
}

/// # Safety
/// `pos`, `random_table` (1024 floats), and `out` must be valid and properly aligned.
#[no_mangle]
pub unsafe extern "C" fn prs_make_tree_destroyed_vertex(
    pos: *const [f32; 3],
    y_offset: f32,
    seed: i32,
    coef: f32,
    random_table: *const f32,
    out: *mut [f32; 3],
) {
    if pos.is_null() || random_table.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `random_table` holds 1024 readable `f32` elements.
    let table: &[f32; 1024] = unsafe { &*random_table.cast::<[f32; 1024]>() };
    // SAFETY: caller promises `pos` is valid and `out` is writable.
    let res = scene::make_tree_destroyed_vertex(unsafe { *pos }, y_offset, seed, coef, table);
    // SAFETY: `out` is non-null (checked above) and caller guarantees it is writable and aligned.
    unsafe { out.write(res) };
}

#[no_mangle]
pub extern "C" fn prs_clip_land_keep_flags(clip: u32, land_mask: u32, land_keep: u32) -> u32 {
    scene::clip_land_keep_flags(clip, land_mask, land_keep)
}

/// # Safety
/// `position`, `speed`, and `out` must be valid and properly aligned.
#[no_mangle]
pub unsafe extern "C" fn prs_target_extrapolated_aiming_pos(
    position: *const [f32; 3],
    speed: *const [f32; 3],
    time_from_seen: f32,
    out: *mut [f32; 3],
) {
    if position.is_null() || speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `position` and `speed` are valid and `out` is writable.
    let res = detection::target_extrapolated_aiming_pos(
        unsafe { *position },
        unsafe { *speed },
        time_from_seen,
    );
    // SAFETY: `out` is non-null (checked above) and caller guarantees it is writable and aligned.
    unsafe { out.write(res) };
}
