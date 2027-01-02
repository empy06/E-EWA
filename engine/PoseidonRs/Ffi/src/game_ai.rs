//! C interface to `poseidon_game::ai`.

use poseidon_game::ai::{self, PathNode};

/// # Safety
/// `nodes` must be readable for `count` elements when `count > 0`.
unsafe fn nodes_slice<'a>(nodes: *const PathNode, count: i32) -> &'a [PathNode] {
    if count <= 0 || nodes.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `nodes` holds `count` readable elements.
        unsafe { std::slice::from_raw_parts(nodes, count as usize) }
    }
}

/// # Safety
/// `nodes` must be readable for `count` elements when `count > 0`;
/// `pos` must be readable for 3 floats.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_path_find_nearest(
    nodes: *const PathNode,
    count: i32,
    pos: *const f32,
) -> i32 {
    if pos.is_null() {
        return -1;
    }
    // SAFETY: caller promises `nodes` and `pos` are valid for the stated lengths.
    let (slice, p) = unsafe { (nodes_slice(nodes, count), *(pos.cast::<[f32; 3]>())) };
    ai::find_nearest(slice, p)
}

/// # Safety
/// `nodes` must be readable for `count` elements when `count > 0`;
/// `pos` must be readable for 3 floats.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_path_distance(
    nodes: *const PathNode,
    count: i32,
    index: i32,
    pos: *const f32,
) -> f32 {
    if index < 0 || pos.is_null() {
        return 0.0_f32;
    }
    // SAFETY: caller promises `nodes` and `pos` are valid for the stated lengths.
    let (slice, p) = unsafe { (nodes_slice(nodes, count), *(pos.cast::<[f32; 3]>())) };
    ai::distance(slice, index as usize, p)
}

/// # Safety
/// `nodes` must be readable for `count` elements when `count > 0`;
/// `pos` must be readable for 3 floats.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_path_find_next(
    nodes: *const PathNode,
    count: i32,
    pos: *const f32,
) -> i32 {
    if pos.is_null() {
        return 1;
    }
    // SAFETY: caller promises `nodes` and `pos` are valid for the stated lengths.
    let (slice, p) = unsafe { (nodes_slice(nodes, count), *(pos.cast::<[f32; 3]>())) };
    ai::find_next(slice, p)
}

/// # Safety
/// `nodes` must be readable for `count` elements when `count > 0`;
/// `pos` must be readable for 3 floats.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_path_cost_at_pos(
    nodes: *const PathNode,
    count: i32,
    pos: *const f32,
) -> f32 {
    if pos.is_null() {
        return 0.0_f32;
    }
    // SAFETY: caller promises `nodes` and `pos` are valid for the stated lengths.
    let (slice, p) = unsafe { (nodes_slice(nodes, count), *(pos.cast::<[f32; 3]>())) };
    ai::cost_at_pos(slice, p)
}

/// # Safety
/// `nodes` must be readable for `count` elements when `count > 0`;
/// `pos` must be readable for 3 floats; `out` must be writable for 3 floats.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_path_nearest_pos(
    nodes: *const PathNode,
    count: i32,
    pos: *const f32,
    out: *mut f32,
) {
    if pos.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `nodes` and `pos` are valid for the stated lengths.
    let (slice, p) = unsafe { (nodes_slice(nodes, count), *(pos.cast::<[f32; 3]>())) };
    let res = ai::nearest_pos(slice, p);
    // SAFETY: caller promises `out` is writable for 3 floats.
    unsafe { out.cast::<[f32; 3]>().write_unaligned(res) };
}

/// # Safety
/// `nodes` must be readable for `count` elements when `count > 0`;
/// `out` must be writable for 3 floats.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_path_pos_at_cost(
    nodes: *const PathNode,
    count: i32,
    cost: f32,
    out: *mut f32,
) {
    if out.is_null() {
        return;
    }
    // SAFETY: caller promises `nodes` holds `count` readable elements.
    let slice = unsafe { nodes_slice(nodes, count) };
    let res = ai::pos_at_cost(slice, cost);
    // SAFETY: caller promises `out` is writable for 3 floats.
    unsafe { out.cast::<[f32; 3]>().write_unaligned(res) };
}

/// # Safety
/// `nodes` must be readable for `count` elements when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_path_in_house_at_cost(
    nodes: *const PathNode,
    count: i32,
    cost: f32,
) -> bool {
    // SAFETY: caller promises `nodes` holds `count` readable elements.
    let slice = unsafe { nodes_slice(nodes, count) };
    ai::in_house_at_cost(slice, cost)
}

/// # Safety
/// `nodes` must be readable for `count` elements when `count > 0`;
/// `point` must be readable for 3 floats; `out` must be writable for 3 floats.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_path_pos_at_cost_point(
    nodes: *const PathNode,
    count: i32,
    cost: f32,
    point: *const f32,
    out: *mut f32,
) {
    if point.is_null() || out.is_null() {
        return;
    }
    // SAFETY: caller promises `nodes` and `point` are valid for the stated lengths.
    let (slice, p) = unsafe { (nodes_slice(nodes, count), *(point.cast::<[f32; 3]>())) };
    let res = ai::pos_at_cost_point(slice, cost, p);
    // SAFETY: caller promises `out` is writable for 3 floats.
    unsafe { out.cast::<[f32; 3]>().write_unaligned(res) };
}

/// # Safety
/// `nodes` must be readable for `count` elements when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_path_speed_at_cost(
    nodes: *const PathNode,
    count: i32,
    cost: f32,
    unaccessible: f32,
) -> f32 {
    // SAFETY: caller promises `nodes` holds `count` readable elements.
    let slice = unsafe { nodes_slice(nodes, count) };
    ai::speed_at_cost(slice, cost, unaccessible)
}

#[no_mangle]
pub extern "C" fn prs_ai_campaign_score_points(
    score: f32,
    min_score: f32,
    avg_score: f32,
    max_score: f32,
) -> i32 {
    ai::campaign_score_points(score, min_score, avg_score, max_score)
}
