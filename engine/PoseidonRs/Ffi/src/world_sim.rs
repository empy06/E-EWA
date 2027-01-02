//! C interface to `poseidon_world::sim`.

use poseidon_core::math::{Matrix3, Matrix4, Vector3};
use poseidon_world::sim::{
    self, ClothKnot, ClothParams, RemoteInterp, RemoteInterpParams, RemoteInterpResult,
    SurroundObstacle,
};

/// Advance `RemoteInterp::Step` for one frame.
///
/// # Safety
/// All non-null pointers must point to valid, properly aligned values of their respective types.
#[no_mangle]
pub unsafe extern "C" fn prs_remote_interp_step(
    has_target: *mut bool,
    target_pos: *mut Vector3,
    target_speed: *const Vector3,
    target_orient: *const Matrix3,
    delta_t: f32,
    cur_pos: *const Vector3,
    cur_speed: *const Vector3,
    cur_orient: *const Matrix3,
    params: *const RemoteInterpParams,
    out: *mut RemoteInterpResult,
) {
    // SAFETY: caller promises all pointers are valid and properly aligned.
    let (has_target, target_pos) = unsafe { (&mut *has_target, &mut *target_pos) };
    // SAFETY: caller promises all pointers are valid and properly aligned.
    let (target_speed, target_orient) = unsafe { (*target_speed, *target_orient) };
    // SAFETY: caller promises all pointers are valid and properly aligned.
    let (cur_pos, cur_speed, cur_orient) = unsafe { (*cur_pos, *cur_speed, *cur_orient) };
    // SAFETY: caller promises all pointers are valid and properly aligned.
    let params = unsafe { &*params };

    let mut interp = RemoteInterp::new();
    if *has_target {
        interp.set_target(*target_pos, target_speed, target_orient);
    }
    let result = interp.step(delta_t, cur_pos, cur_speed, cur_orient, params);
    *has_target = interp.has_target();
    *target_pos = interp.target_position();
    // SAFETY: caller promises `out` is valid and writable.
    unsafe { out.write(result) };
}

/// # Safety
/// `knots` must be writable for `w * h` elements; `pos` and `vel` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_cloth_init_pos(
    knots: *mut ClothKnot,
    w: i32,
    h: i32,
    x_min: f32,
    y_min: f32,
    x_size: f32,
    y_size: f32,
    pos: *const Matrix4,
    vel: *const Vector3,
) {
    if w <= 0 || h <= 0 || knots.is_null() {
        return;
    }
    let (w_u, h_u) = (w as usize, h as usize);
    // SAFETY: caller promises `knots` holds `w * h` writable elements.
    let knots = unsafe { std::slice::from_raw_parts_mut(knots, w_u * h_u) };
    // SAFETY: caller promises `pos` and `vel` are valid.
    let (pos, vel) = unsafe { (&*pos, *vel) };
    sim::cloth_init_pos(knots, w_u, h_u, x_min, y_min, x_size, y_size, pos, vel);
}

/// # Safety
/// `knots` must be writable for `w * h` elements; all pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_cloth_simulate(
    knots: *mut ClothKnot,
    w: i32,
    h: i32,
    params: *const ClothParams,
    pos: *const Matrix4,
    velocity: *const Vector3,
    time: f32,
    wind: *const Vector3,
    inertia: *const Vector3,
) {
    if w <= 0 || h <= 0 || knots.is_null() {
        return;
    }
    let (w_u, h_u) = (w as usize, h as usize);
    // SAFETY: caller promises `knots` holds `w * h` writable elements.
    let knots = unsafe { std::slice::from_raw_parts_mut(knots, w_u * h_u) };
    // SAFETY: caller promises all pointer arguments are valid.
    let (params, pos, velocity, wind, inertia) =
        unsafe { (&*params, &*pos, *velocity, *wind, *inertia) };
    sim::cloth_simulate(knots, w_u, h_u, params, pos, velocity, time, wind, inertia);
}

/// # Safety
/// `knots` must be writable for `w * h` elements; `pos`, `vel`, and `norm` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_cloth_set_knot(
    knots: *mut ClothKnot,
    w: i32,
    h: i32,
    x: f32,
    y: f32,
    pos: *const Vector3,
    vel: *const Vector3,
    norm: *const Vector3,
) {
    if w <= 0 || h <= 0 || knots.is_null() {
        return;
    }
    let (w_u, h_u) = (w as usize, h as usize);
    // SAFETY: caller promises `knots` holds `w * h` writable elements.
    let knots = unsafe { std::slice::from_raw_parts_mut(knots, w_u * h_u) };
    // SAFETY: caller promises `pos`, `vel`, and `norm` are valid.
    let (pos, vel, norm) = unsafe { (*pos, *vel, *norm) };
    sim::cloth_set_knot(knots, w_u, h_u, x, y, pos, vel, norm);
}

#[no_mangle]
pub extern "C" fn prs_cloth_is_constraint(x: i32, y: i32) -> bool {
    sim::cloth_is_constraint(x, y)
}

/// # Safety
/// `knots` must be readable for `w * h` elements; `out` must be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_cloth_get_position(
    knots: *const ClothKnot,
    w: i32,
    h: i32,
    x: f32,
    y: f32,
    out: *mut Vector3,
) {
    if w <= 0 || h <= 0 || knots.is_null() {
        // SAFETY: caller promises `out` is writable.
        unsafe { out.write(Vector3::ZERO) };
        return;
    }
    let (w_u, h_u) = (w as usize, h as usize);
    // SAFETY: caller promises `knots` holds `w * h` readable elements.
    let knots = unsafe { std::slice::from_raw_parts(knots, w_u * h_u) };
    let v = sim::cloth_get_position(knots, w_u, h_u, x, y);
    // SAFETY: caller promises `out` is writable.
    unsafe { out.write(v) };
}

/// # Safety
/// `knots` must be readable for `w * h` elements; `out` must be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_cloth_get_normal(
    knots: *const ClothKnot,
    w: i32,
    h: i32,
    x: f32,
    y: f32,
    out: *mut Vector3,
) {
    if w <= 0 || h <= 0 || knots.is_null() {
        // SAFETY: caller promises `out` is writable.
        unsafe { out.write(Vector3::ZERO) };
        return;
    }
    let (w_u, h_u) = (w as usize, h as usize);
    // SAFETY: caller promises `knots` holds `w * h` readable elements.
    let knots = unsafe { std::slice::from_raw_parts(knots, w_u * h_u) };
    let v = sim::cloth_get_normal(knots, w_u, h_u, x, y);
    // SAFETY: caller promises `out` is writable.
    unsafe { out.write(v) };
}

#[no_mangle]
pub extern "C" fn prs_surround_tracker_accumulate_step(
    total: f32,
    obj_radius: f32,
    dist2: f32,
    radius2: f32,
    min_obstacle: f32,
) -> f32 {
    sim::surround_tracker_accumulate_step(total, obj_radius, dist2, radius2, min_obstacle)
}

/// # Safety
/// If `count > 0`, `obstacles` must point to at least `count` readable `SurroundObstacle` items.
#[no_mangle]
pub unsafe extern "C" fn prs_surround_tracker_density(
    min_obstacle: f32,
    radius: f32,
    obstacles: *const SurroundObstacle,
    count: usize,
) -> f32 {
    let slice = if count == 0 || obstacles.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `obstacles` holds `count` readable elements.
        unsafe { std::slice::from_raw_parts(obstacles, count) }
    };
    sim::surround_tracker_density(min_obstacle, radius, slice)
}

#[no_mangle]
pub extern "C" fn prs_surround_tracker_should_update(dist2: f32, radius: f32) -> bool {
    sim::surround_tracker_should_update(dist2, radius)
}

/// # Safety
/// `accel`, `friction`, and `out` must point to valid, properly aligned `Vector3` values.
#[no_mangle]
pub unsafe extern "C" fn prs_add_friction(
    accel: *const Vector3,
    friction: *const Vector3,
    out: *mut Vector3,
) {
    // SAFETY: caller promises all pointers are valid and properly aligned.
    let (a, f) = unsafe { (*accel, *friction) };
    let r = sim::add_friction([a.x, a.y, a.z], [f.x, f.y, f.z]);
    // SAFETY: caller promises `out` is valid and writable.
    unsafe { out.write(Vector3::new(r[0], r[1], r[2])) };
}

#[no_mangle]
pub extern "C" fn prs_advance_anim_texture_phase(phase: f32, delta_t: f32, anim_speed: f32) -> f32 {
    sim::advance_anim_texture_phase(phase, delta_t, anim_speed)
}

#[no_mangle]
pub extern "C" fn prs_obj_radius_rectangle_moving(
    o_pos_x: f32,
    o_pos_z: f32,
    n_pos_x: f32,
    n_pos_z: f32,
    radius: f32,
    inv_obj_grid: f32,
    obj_range: i32,
) -> sim::ObjGridRect {
    sim::obj_radius_rectangle_moving(
        o_pos_x,
        o_pos_z,
        n_pos_x,
        n_pos_z,
        radius,
        inv_obj_grid,
        obj_range,
    )
}

#[no_mangle]
pub extern "C" fn prs_obj_radius_rectangle(
    o_pos_x: f32,
    o_pos_z: f32,
    radius: f32,
    inv_obj_grid: f32,
    obj_range: i32,
) -> sim::ObjGridRect {
    sim::obj_radius_rectangle(o_pos_x, o_pos_z, radius, inv_obj_grid, obj_range)
}
