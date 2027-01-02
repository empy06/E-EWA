//! C interface to `poseidon_game::mission`.

use poseidon_game::mission::{self, TitleEffectTimed};

/// Matches `OperHeuristic(float dx, float dz)`.
#[no_mangle]
pub extern "C" fn prs_oper_heuristic(dx: f32, dz: f32) -> f32 {
    mission::oper_heuristic(dx, dz)
}

/// Matches `AI::CalcDirection(Vector3 direction)`.
///
/// # Safety
/// `dir` must point to 3 readable `f32` values.
#[no_mangle]
pub unsafe extern "C" fn prs_calc_direction(dir: *const f32) -> i32 {
    if dir.is_null() {
        return 0;
    }
    // SAFETY: caller promises `dir` holds 3 readable floats.
    let s = unsafe { std::slice::from_raw_parts(dir, 3) };
    mission::calc_direction([s[0], s[1], s[2]])
}

/// Matches `ASOHeuristicFunction::operator()`.
#[no_mangle]
pub extern "C" fn prs_aso_heuristic(
    xs: i32,
    zs: i32,
    dir: i32,
    xe: i32,
    ze: i32,
    coef: f32,
    turn_cost_1: f32,
) -> f32 {
    mission::aso_heuristic(xs, zs, dir, xe, ze, coef, turn_cost_1)
}

/// Matches `TitleEffectTimed::TitleEffectTimed()`.
///
/// # Safety
/// `out` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn prs_title_effect_timed_init(out: *mut TitleEffectTimed) {
    if out.is_null() {
        return;
    }
    // SAFETY: caller promises `out` is valid and writable.
    unsafe { out.write(TitleEffectTimed::new()) };
}

/// Matches `TitleEffectTimed::SetTimes`.
///
/// # Safety
/// `eff` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn prs_title_effect_timed_set_times(
    eff: *mut TitleEffectTimed,
    fade_in: f32,
    live: f32,
    fade_out: f32,
) {
    if eff.is_null() {
        return;
    }
    // SAFETY: caller promises `eff` is valid and writable.
    unsafe { (*eff).set_times(fade_in, live, fade_out) };
}

/// Matches `TitleEffectTimed::Simulate`.
///
/// # Safety
/// `eff` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn prs_title_effect_timed_simulate(eff: *mut TitleEffectTimed, delta_t: f32) {
    if eff.is_null() {
        return;
    }
    // SAFETY: caller promises `eff` is valid and writable.
    unsafe { (*eff).simulate(delta_t) };
}

/// Matches `TitleEffectTimed::IsTerminated`.
///
/// # Safety
/// `eff` must be a valid readable pointer.
#[no_mangle]
pub unsafe extern "C" fn prs_title_effect_timed_is_terminated(
    eff: *const TitleEffectTimed,
) -> bool {
    if eff.is_null() {
        return true;
    }
    // SAFETY: caller promises `eff` is valid and readable.
    unsafe { (*eff).is_terminated() }
}

/// Matches `TitleEffectTimed::Terminate`.
///
/// # Safety
/// `eff` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn prs_title_effect_timed_terminate(eff: *mut TitleEffectTimed) {
    if eff.is_null() {
        return;
    }
    // SAFETY: caller promises `eff` is valid and writable.
    unsafe { (*eff).terminate() };
}

/// Matches `TitleEffectTimed::Prolong`.
///
/// # Safety
/// `eff` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn prs_title_effect_timed_prolong(eff: *mut TitleEffectTimed, time: f32) {
    if eff.is_null() {
        return;
    }
    // SAFETY: caller promises `eff` is valid and writable.
    unsafe { (*eff).prolong(time) };
}

/// Matches `SubtitleShadowOffset(int width2D, int height2D)`.
///
/// # Safety
/// `out_x` and `out_y` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn prs_subtitle_shadow_offset(
    width_2d: i32,
    height_2d: i32,
    out_x: *mut f32,
    out_y: *mut f32,
) {
    if out_x.is_null() || out_y.is_null() {
        return;
    }
    let [x, y] = mission::subtitle_shadow_offset(width_2d, height_2d);
    // SAFETY: caller promises `out_x` and `out_y` are valid and writable.
    unsafe {
        out_x.write(x);
        out_y.write(y);
    }
}

/// Byte span of a line produced by [`prs_split_title_lines`].
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrsByteSpan {
    pub start: usize,
    pub end: usize,
}

/// Matches `SplitTitleLines`, writing `(start, end)` byte offset spans into `out_spans`.
///
/// Returns the total number of spans. If `out_spans` is null or `out_cap` is smaller than
/// the total count, at most `out_cap` spans are written and the total count is returned so
/// the caller can allocate and retry.
///
/// # Safety
/// `data` must be readable for `len` bytes when `len > 0`; `out_spans` must be writable
/// for `out_cap` elements when non-null and `out_cap > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_split_title_lines(
    data: *const u8,
    len: usize,
    out_spans: *mut PrsByteSpan,
    out_cap: usize,
) -> usize {
    if len == 0 || data.is_null() {
        return 0;
    }
    // SAFETY: caller promises `data` holds `len` readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    let spans = mission::split_title_lines(bytes);
    if !out_spans.is_null() && out_cap > 0 {
        let to_write = spans.len().min(out_cap);
        for (i, &(start, end)) in spans.iter().take(to_write).enumerate() {
            // SAFETY: caller promises `out_spans` has room for `out_cap >= to_write` items.
            unsafe { out_spans.add(i).write(PrsByteSpan { start, end }) };
        }
    }
    spans.len()
}

/// Matches `MissionInfo::EndingsFromSensorFlags`, returning a 6-bit mask where bit `i`
/// is set iff `has_end[i]` is `true`.
///
/// # Safety
/// `has_end` must point to 6 readable `bool` values.
#[no_mangle]
pub unsafe extern "C" fn prs_endings_from_sensor_flags(
    has_loose: bool,
    has_end: *const bool,
) -> u8 {
    if has_end.is_null() {
        return 0;
    }
    // SAFETY: caller promises `has_end` holds 6 readable bools.
    let s = unsafe { std::slice::from_raw_parts(has_end, 6) };
    mission::endings_from_sensor_flags(has_loose, [s[0], s[1], s[2], s[3], s[4], s[5]])
}
