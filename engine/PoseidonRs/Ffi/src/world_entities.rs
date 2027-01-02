//! C interface to `poseidon_world::entities`.

use poseidon_core::math::{Matrix3, Matrix4};
use poseidon_world::entities::{self, ManLipInfoItem, TankExhaustParams};

/// # Safety
/// `gear_wanted` and `gear_change_time_ms` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn prs_gearbox_change_gear_up(
    gear_wanted: *mut i32,
    gear_change_time_ms: *mut i32,
    glob_time_ms: i32,
    gear: i32,
    time: f32,
) {
    if gear_wanted.is_null() || gear_change_time_ms.is_null() {
        return;
    }
    // SAFETY: caller promises both pointers are valid and writable.
    let (wanted, ch_time) = unsafe { (&mut *gear_wanted, &mut *gear_change_time_ms) };
    entities::change_gear_up(wanted, ch_time, glob_time_ms, gear, time);
}

/// # Safety
/// `gear_wanted` and `gear_change_time_ms` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn prs_gearbox_change_gear_down(
    gear_wanted: *mut i32,
    gear_change_time_ms: *mut i32,
    glob_time_ms: i32,
    gear: i32,
    time: f32,
) {
    if gear_wanted.is_null() || gear_change_time_ms.is_null() {
        return;
    }
    // SAFETY: caller promises both pointers are valid and writable.
    let (wanted, ch_time) = unsafe { (&mut *gear_wanted, &mut *gear_change_time_ms) };
    entities::change_gear_down(wanted, ch_time, glob_time_ms, gear, time);
}

/// # Safety
/// `gears` must be readable for `gear_count` elements when `gear_count > 0`;
/// `gear`, `gear_wanted`, and `gear_change_time_ms` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn prs_gearbox_change(
    gears: *const f32,
    gear_count: i32,
    gear: *mut i32,
    gear_wanted: *mut i32,
    gear_change_time_ms: *mut i32,
    glob_time_ms: i32,
    speed_size: f32,
) -> bool {
    if gear_count <= 0
        || gears.is_null()
        || gear.is_null()
        || gear_wanted.is_null()
        || gear_change_time_ms.is_null()
    {
        return false;
    }
    // SAFETY: caller promises `gears` holds `gear_count` readable elements.
    let gears_slice = unsafe { std::slice::from_raw_parts(gears, gear_count as usize) };
    // SAFETY: caller promises output pointers are valid and writable.
    let (g, wanted, ch_time) =
        unsafe { (&mut *gear, &mut *gear_wanted, &mut *gear_change_time_ms) };
    entities::change(gears_slice, g, wanted, ch_time, glob_time_ms, speed_size)
}

/// Returns `1` (shifted), `0` (unchanged), or `-1` (no neutral gear found).
///
/// # Safety
/// `gears` must be readable for `gear_count` elements when `gear_count > 0`;
/// `gear` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn prs_gearbox_neutral(
    gears: *const f32,
    gear_count: i32,
    gear: *mut i32,
) -> i32 {
    if gear_count <= 0 || gears.is_null() || gear.is_null() {
        return 0;
    }
    // SAFETY: caller promises `gears` holds `gear_count` readable elements.
    let gears_slice = unsafe { std::slice::from_raw_parts(gears, gear_count as usize) };
    // SAFETY: caller promises `gear` is valid and writable.
    let g = unsafe { &mut *gear };
    entities::neutral(gears_slice, g) as i32
}

/// Returns `1` (shifted), `0` (unchanged), or `-1` (no reverse gear found).
///
/// # Safety
/// `gears` must be readable for `gear_count` elements when `gear_count > 0`;
/// `gear` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn prs_gearbox_reverse(
    gears: *const f32,
    gear_count: i32,
    gear: *mut i32,
) -> i32 {
    if gear_count <= 0 || gears.is_null() || gear.is_null() {
        return 0;
    }
    // SAFETY: caller promises `gears` holds `gear_count` readable elements.
    let gears_slice = unsafe { std::slice::from_raw_parts(gears, gear_count as usize) };
    // SAFETY: caller promises `gear` is valid and writable.
    let g = unsafe { &mut *gear };
    entities::reverse(gears_slice, g) as i32
}

/// Returns `1` (shifted), `0` (unchanged), or `-1` (no forward gear found).
///
/// # Safety
/// `gears` must be readable for `gear_count` elements when `gear_count > 0`;
/// `gear` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn prs_gearbox_forward(
    gears: *const f32,
    gear_count: i32,
    gear: *mut i32,
) -> i32 {
    if gear_count <= 0 || gears.is_null() || gear.is_null() {
        return 0;
    }
    // SAFETY: caller promises `gears` holds `gear_count` readable elements.
    let gears_slice = unsafe { std::slice::from_raw_parts(gears, gear_count as usize) };
    // SAFETY: caller promises `gear` is valid and writable.
    let g = unsafe { &mut *gear };
    entities::forward(gears_slice, g) as i32
}

/// # Safety
/// `items` must be readable for `item_count` elements when `item_count > 0`;
/// `current` and `phase` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn prs_lip_get_phase_int(
    items: *const ManLipInfoItem,
    item_count: i32,
    current: *mut i32,
    freq: f32,
    start_ms: i32,
    now_ms: i32,
    phase: *mut i32,
) -> bool {
    if current.is_null() || phase.is_null() || item_count < 0 {
        return false;
    }
    let slice = if item_count == 0 || items.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `items` holds `item_count` readable elements.
        unsafe { std::slice::from_raw_parts(items, item_count as usize) }
    };
    // SAFETY: caller promises `current` and `phase` are valid and writable.
    let (cur, ph) = unsafe { (&mut *current, &mut *phase) };
    entities::lip_get_phase_int(slice, cur, freq, start_ms, now_ms, ph)
}

/// # Safety
/// `items` must be readable for `item_count` elements when `item_count > 0`;
/// `current` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn prs_lip_get_phase_float(
    items: *const ManLipInfoItem,
    item_count: i32,
    current: *mut i32,
    freq: f32,
    start_ms: i32,
    now_ms: i32,
    frame: f32,
    inv_frame: f32,
) -> f32 {
    if current.is_null() || item_count < 0 {
        return -1.0_f32;
    }
    let slice = if item_count == 0 || items.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `items` holds `item_count` readable elements.
        unsafe { std::slice::from_raw_parts(items, item_count as usize) }
    };
    // SAFETY: caller promises `current` is valid and writable.
    let cur = unsafe { &mut *current };
    entities::lip_get_phase_float(slice, cur, freq, start_ms, now_ms, frame, inv_frame)
}

#[no_mangle]
pub extern "C" fn prs_should_transfer_network_tank_turret_state(
    sending: bool,
    local_crew_controls_turret: bool,
) -> bool {
    entities::should_transfer_network_tank_turret_state(sending, local_crew_controls_turret)
}

/// # Safety
/// `new_body_frame`, `main_turret_transform`, and `out` must be valid, properly aligned pointers.
#[no_mangle]
pub unsafe extern "C" fn prs_build_commander_tank_turret_stabilization_frame(
    commander_turret_on_main_turret: bool,
    new_body_frame: *const Matrix3,
    main_turret_transform: *const Matrix4,
    out: *mut Matrix3,
) {
    if new_body_frame.is_null() || main_turret_transform.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises all pointers are valid and properly aligned.
    let (body, turret) = unsafe { (&*new_body_frame, &*main_turret_transform) };
    let res = entities::build_commander_tank_turret_stabilization_frame(
        commander_turret_on_main_turret,
        body,
        turret,
    );
    // SAFETY: caller promises `out` is valid and writable.
    unsafe { out.write(res) };
}

#[no_mangle]
pub extern "C" fn prs_tank_exhaust_size(mass: f32) -> f32 {
    entities::tank_exhaust_size(mass)
}

#[no_mangle]
pub extern "C" fn prs_tank_brake_lights_on(last_pilot_brake_ms: i32, time_ms: i32) -> bool {
    entities::tank_brake_lights_on(last_pilot_brake_ms, time_ms)
}

/// Result of [`prs_step_track_alpha`].
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrsStepTrackAlphaResult {
    pub alpha: f32,
    pub should_delete: bool,
}

#[no_mangle]
pub extern "C" fn prs_step_track_alpha(
    alpha: f32,
    is_shadow_vehicle: bool,
    delta_t: f32,
    inv_ttl: f32,
) -> PrsStepTrackAlphaResult {
    let (next_alpha, should_delete) =
        entities::step_track_alpha(alpha, is_shadow_vehicle, delta_t, inv_ttl);
    PrsStepTrackAlphaResult { alpha: next_alpha, should_delete }
}

#[no_mangle]
pub extern "C" fn prs_track_alpha_to_byte(alpha: f32) -> u8 {
    entities::track_alpha_to_byte(alpha)
}

#[no_mangle]
pub extern "C" fn prs_tank_steer_ahead(
    base_val: f32,
    can_float: bool,
    water_contact: bool,
    land_contact: bool,
) -> f32 {
    entities::tank_steer_ahead(base_val, can_float, water_contact, land_contact)
}

#[no_mangle]
pub extern "C" fn prs_tank_precision(base_val: f32, can_float: bool, water_contact: bool) -> f32 {
    entities::tank_precision(base_val, can_float, water_contact)
}

/// # Safety
/// `out` must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_tank_exhaust_params(
    thrust: f32,
    thrust_wanted: f32,
    dammage: f32,
    gear_sound: bool,
    exhaust_size: f32,
    out: *mut TankExhaustParams,
) {
    if out.is_null() {
        return;
    }
    let res =
        entities::tank_exhaust_params(thrust, thrust_wanted, dammage, gear_sound, exhaust_size);
    // SAFETY: caller promises `out` is valid and writable.
    unsafe { out.write(res) };
}

#[no_mangle]
pub extern "C" fn prs_track_step_sim_precision(track_time_to_live: f32) -> f32 {
    entities::track_step_sim_precision(track_time_to_live)
}

/// # Safety
/// `verts` must point to 4 writable `i32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_track_step_flip_quad_winding(normal_y: f32, verts: *mut i32) -> bool {
    if verts.is_null() {
        return false;
    }
    // SAFETY: caller promises `verts` points to 4 writable `i32` elements.
    let v = unsafe { &mut *(verts as *mut [i32; 4]) };
    entities::track_step_flip_quad_winding(normal_y, v)
}

/// # Safety
/// `speed` must point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_parachute_body_friction(speed: *const f32, open: f32, out: *mut f32) {
    if speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `speed` holds 3 readable floats and `out` holds 3 writable floats.
    let s = unsafe { *(speed as *const [f32; 3]) };
    let res = entities::parachute_body_friction(s, open);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}

/// # Safety
/// `o_speed` must point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_seagull_body_friction(o_speed: *const f32, out: *mut f32) {
    if o_speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `o_speed` holds 3 readable floats and `out` holds 3 writable floats.
    let s = unsafe { *(o_speed as *const [f32; 3]) };
    let res = entities::seagull_body_friction(s);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}

/// # Safety
/// `o_speed` must point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_seagull_wing_up_force(
    o_speed: *const f32,
    coef: f32,
    wing_dive: f32,
    out: *mut f32,
) {
    if o_speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `o_speed` holds 3 readable floats and `out` holds 3 writable floats.
    let s = unsafe { *(o_speed as *const [f32; 3]) };
    let res = entities::seagull_wing_up_force(s, coef, wing_dive);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}

/// # Safety
/// `speed` must point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_world_helicopter_body_friction(
    speed: *const f32,
    rotor_eff: f32,
    large: bool,
    out: *mut f32,
) {
    if speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `speed` holds 3 readable floats and `out` holds 3 writable floats.
    let s = unsafe { *(speed as *const [f32; 3]) };
    let res = entities::helicopter_body_friction(s, rotor_eff, large);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}

/// # Safety
/// `speed` must point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_world_helicopter_rotor_up_force(
    speed: *const f32,
    coef: f32,
    alt: f32,
    out: *mut f32,
) {
    if speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `speed` holds 3 readable floats and `out` holds 3 writable floats.
    let s = unsafe { *(speed as *const [f32; 3]) };
    let res = entities::helicopter_rotor_up_force(s, coef, alt);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}

#[no_mangle]
pub extern "C" fn prs_world_airplane_up_force(speed: f32, aoa: f32, max_speed: f32) -> f32 {
    entities::airplane_up_force(speed, aoa, max_speed)
}

/// # Safety
/// `speed` must point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_world_car_friction(speed: *const f32, mass: f32, out: *mut f32) {
    if speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `speed` holds 3 readable floats and `out` holds 3 writable floats.
    let s = unsafe { *(speed as *const [f32; 3]) };
    let res = entities::car_friction(s, mass);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}

/// # Safety
/// `speed` must point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_world_motorcycle_friction(
    speed: *const f32,
    mass: f32,
    out: *mut f32,
) {
    if speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `speed` holds 3 readable floats and `out` holds 3 writable floats.
    let s = unsafe { *(speed as *const [f32; 3]) };
    let res = entities::motorcycle_friction(s, mass);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}

/// # Safety
/// `speed` must point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_world_tank_friction(speed: *const f32, mass: f32, out: *mut f32) {
    if speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `speed` holds 3 readable floats and `out` holds 3 writable floats.
    let s = unsafe { *(speed as *const [f32; 3]) };
    let res = entities::tank_friction(s, mass);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}

/// # Safety
/// `f_speed` must point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_world_tank_land_friction_force(
    f_speed: *const f32,
    brake_friction: bool,
    out: *mut f32,
) {
    if f_speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `f_speed` holds 3 readable floats and `out` holds 3 writable floats.
    let s = unsafe { *(f_speed as *const [f32; 3]) };
    let res = entities::tank_land_friction_force(s, brake_friction);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}

/// # Safety
/// `speed` must point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_world_tank_land_moved_friction_force(
    speed: *const f32,
    has_texture: bool,
    roughness: f32,
    brake_friction: bool,
    out: *mut f32,
) {
    if speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `speed` holds 3 readable floats and `out` holds 3 writable floats.
    let s = unsafe { *(speed as *const [f32; 3]) };
    let res = entities::tank_land_moved_friction_force(s, has_texture, roughness, brake_friction);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}

/// # Safety
/// `force` and `friction` must each point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_world_tank_add_friction(
    force: *const f32,
    friction: *const f32,
    out: *mut f32,
) {
    if force.is_null() || friction.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `force` holds 3 readable floats.
    let f = unsafe { *(force as *const [f32; 3]) };
    // SAFETY: caller promises `friction` holds 3 readable floats.
    let fr = unsafe { *(friction as *const [f32; 3]) };
    let res = entities::tank_add_friction(f, fr);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}

/// # Safety
/// `speed` must point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_world_ship_drag_friction(speed: *const f32, mass: f32, out: *mut f32) {
    if speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `speed` holds 3 readable floats and `out` holds 3 writable floats.
    let s = unsafe { *(speed as *const [f32; 3]) };
    let res = entities::ship_drag_friction(s, mass);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}

/// # Safety
/// `speed` must point to 3 readable `f32` elements and `out` must point to 3 writable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_world_ship_drag_force(speed: *const f32, mass: f32, out: *mut f32) {
    if speed.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `speed` holds 3 readable floats and `out` holds 3 writable floats.
    let s = unsafe { *(speed as *const [f32; 3]) };
    let res = entities::ship_drag_force(s, mass);
    // SAFETY: caller promises `out` holds 3 writable floats.
    unsafe { (out as *mut [f32; 3]).write(res) };
}
