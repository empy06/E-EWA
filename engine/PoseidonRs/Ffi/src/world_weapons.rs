//! C interface to `poseidon_world::weapons`.

use poseidon_core::math::Matrix4;
use poseidon_world::weapons::{self, RecoilFFRamp, RecoilItem};

/// Build a [`RecoilItem`] matching `RecoilFunction::AddItem(float, float, float)`.
///
/// # Safety
/// `out` must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_recoil_make_item(
    has_prev: bool,
    prev_time: f32,
    time: f32,
    offset: f32,
    angle: f32,
    out: *mut RecoilItem,
) {
    if out.is_null() {
        return;
    }
    let prev = if has_prev { Some(prev_time) } else { None };
    let item = weapons::recoil_make_item(prev, time, offset, angle);
    // SAFETY: caller promises `out` is valid and writable.
    unsafe { out.write(item) };
}

/// Apply recoil interpolation to `mat`.
///
/// # Safety
/// `items` must be readable for `count` elements when `count > 0`; `mat` must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_recoil_apply(
    items: *const RecoilItem,
    count: usize,
    time: f32,
    mat: *mut Matrix4,
    factor: f32,
) {
    if mat.is_null() {
        return;
    }
    let slice = if count == 0 || items.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `items` holds `count` readable elements.
        unsafe { std::slice::from_raw_parts(items, count) }
    };
    // SAFETY: caller promises `mat` is valid and writable.
    let mat_ref = unsafe { &mut *mat };
    weapons::recoil_apply(slice, time, mat_ref, factor);
}

/// Return `RecoilFunction::GetRecoilRotX(time)`.
///
/// # Safety
/// `items` must be readable for `count` elements when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_recoil_get_rot_x(
    items: *const RecoilItem,
    count: usize,
    time: f32,
) -> f32 {
    let slice = if count == 0 || items.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `items` holds `count` readable elements.
        unsafe { std::slice::from_raw_parts(items, count) }
    };
    weapons::recoil_get_rot_x(slice, time)
}

/// Compute `RecoilFunction::GetFFEdge(index, time, amplitude)`.
///
/// # Safety
/// `items` must be readable for `count` elements when `count > 0`;
/// `out_time` and `out_amplitude` must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_recoil_get_ff_edge(
    items: *const RecoilItem,
    count: usize,
    index: i32,
    out_time: *mut f32,
    out_amplitude: *mut f32,
) {
    if out_time.is_null() || out_amplitude.is_null() {
        return;
    }
    let slice = if count == 0 || items.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `items` holds `count` readable elements.
        unsafe { std::slice::from_raw_parts(items, count) }
    };
    let (t, amp) = if index < 0 {
        (0.0_f32, 0.0_f32)
    } else {
        weapons::recoil_get_ff_edge(slice, index as usize)
    };
    // SAFETY: caller promises output pointers are valid and writable.
    unsafe {
        out_time.write(t);
        out_amplitude.write(amp);
    }
}

/// Compute `RecoilFunction::GetFFRamp(index, ramp)`.
///
/// # Safety
/// `items` must be readable for `count` elements when `count > 0`; `out_ramp` must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_recoil_get_ff_ramp(
    items: *const RecoilItem,
    count: usize,
    index: i32,
    out_ramp: *mut RecoilFFRamp,
) -> bool {
    if out_ramp.is_null() {
        return false;
    }
    let slice = if count == 0 || items.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `items` holds `count` readable elements.
        unsafe { std::slice::from_raw_parts(items, count) }
    };
    let (ok, ramp) = if index < 0 {
        (
            false,
            RecoilFFRamp {
                start_time: 0.0_f32,
                duration: 1000.0_f32,
                beg_amplitude: 0.0_f32,
                end_amplitude: 0.0_f32,
            },
        )
    } else {
        weapons::recoil_get_ff_ramp(slice, index as usize)
    };
    // SAFETY: caller promises `out_ramp` is valid and writable.
    unsafe { out_ramp.write(ramp) };
    ok
}

/// Return `RecoilFunction::GetTerminated(time)`.
///
/// # Safety
/// `items` must be readable for `count` elements when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_recoil_get_terminated(
    items: *const RecoilItem,
    count: usize,
    time: f32,
) -> bool {
    let slice = if count == 0 || items.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `items` holds `count` readable elements.
        unsafe { std::slice::from_raw_parts(items, count) }
    };
    weapons::recoil_get_terminated(slice, time)
}

#[no_mangle]
pub extern "C" fn prs_calc_damage(distance2: f32, val_range2: f32) -> f32 {
    weapons::calc_damage(distance2, val_range2)
}

#[no_mangle]
pub extern "C" fn prs_calc_direct_damage_range(val: f32) -> f32 {
    weapons::calc_direct_damage_range(val)
}

#[no_mangle]
pub extern "C" fn prs_calc_direct_avg_damage(val: f32, val_range: f32, obj_radius: f32) -> f32 {
    weapons::calc_direct_avg_damage(val, val_range, obj_radius)
}

#[no_mangle]
pub extern "C" fn prs_calc_indirect_avg_damage(
    val: f32,
    val_range: f32,
    obj_radius: f32,
    dist2_to_center: f32,
) -> f32 {
    weapons::calc_indirect_avg_damage(val, val_range, obj_radius, dist2_to_center)
}

#[no_mangle]
pub extern "C" fn prs_damage_regions_repair(total_damage: f32, amount: f32) -> f32 {
    weapons::damage_regions_repair(total_damage, amount)
}

/// Select a random sound index matching `RandomSound::SelectSound(float)`.
///
/// # Safety
/// If `count > 0`, `probs` must point to at least `count` readable `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn prs_select_random_sound_index(
    probs: *const f32,
    count: usize,
    probab: f32,
) -> i32 {
    let slice = if count == 0 || probs.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `probs` holds `count` readable elements.
        unsafe { std::slice::from_raw_parts(probs, count) }
    };
    weapons::select_random_sound_index(slice, probab)
}

#[no_mangle]
pub extern "C" fn prs_damage_has_geometry(is_destroyed: bool, destr_type: i32) -> bool {
    weapons::damage_has_geometry(is_destroyed, destr_type)
}

#[no_mangle]
pub extern "C" fn prs_damage_set_total_action(current: f32, val: f32) -> i32 {
    weapons::damage_set_total_action(current, val)
}
