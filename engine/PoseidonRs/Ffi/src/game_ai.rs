//! C interface to `poseidon_game::ai`.

use poseidon_game::ai::{
    self, AiTargetChangeKey, ExperienceDestroyInfo, LicensePlateTextFrame, LicensePlateTextTuning,
    LockerItemCell, PathNode,
};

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

/// Matches `BuildLicensePlateTextFrame` in `engine/Poseidon/AI/VehicleAI.cpp`.
///
/// # Safety
/// `center`, `normal`, `model_up` must be readable for 3 floats; `tuning` must be
/// readable; `out` must be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_build_license_plate_text_frame(
    center: *const f32,
    normal: *const f32,
    model_up: *const f32,
    size: f32,
    tuning: *const LicensePlateTextTuning,
    out: *mut LicensePlateTextFrame,
) {
    if center.is_null()
        || normal.is_null()
        || model_up.is_null()
        || tuning.is_null()
        || out.is_null()
    {
        return;
    }
    // SAFETY: caller promises all pointers are valid for their stated types.
    let (c, n, u, t) = unsafe {
        (
            *(center.cast::<[f32; 3]>()),
            *(normal.cast::<[f32; 3]>()),
            *(model_up.cast::<[f32; 3]>()),
            *tuning,
        )
    };
    let frame = ai::build_license_plate_text_frame(c, n, u, size, t);
    // SAFETY: caller promises `out` is valid and writable.
    unsafe { out.write(frame) };
}

/// Matches `JoinUnitNumbers` in `engine/Poseidon/AI/UnitNumberList.hpp`.
///
/// Writes up to `out_cap` UTF-8 bytes (without NUL terminator) into `out_buf` and returns
/// the full required byte length. If `out_buf` is null or too small, callers can reallocate
/// and retry with the returned length.
///
/// # Safety
/// `bits` must be readable for `count` bytes when `count > 0`; `out_buf` must be writable
/// for `out_cap` bytes when non-null and `out_cap > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_join_unit_numbers(
    bits: *const u8,
    count: usize,
    out_buf: *mut u8,
    out_cap: usize,
) -> usize {
    if count == 0 || bits.is_null() {
        return 0;
    }
    // SAFETY: caller promises `bits` holds `count` readable bytes.
    let slice = unsafe { std::slice::from_raw_parts(bits, count) };
    let joined = ai::join_unit_numbers(slice, count);
    if !out_buf.is_null() && out_cap > 0 {
        let to_copy = joined.len().min(out_cap);
        // SAFETY: caller promises `out_buf` holds `out_cap >= to_copy` writable bytes.
        unsafe { std::ptr::copy_nonoverlapping(joined.as_ptr(), out_buf, to_copy) };
    }
    joined.len()
}

/// Matches `AITimeRelative::AITimeRelative(AITime delta, int owner)`.
#[no_mangle]
pub extern "C" fn prs_ai_time_relative_encode(delta: i32, owner: i32) -> u16 {
    ai::ai_time_relative_encode(delta, owner)
}

/// Matches `AITimeRelative::operator AITime() const`.
#[no_mangle]
pub extern "C" fn prs_ai_time_relative_decode(packed: u16) -> i32 {
    ai::ai_time_relative_decode(packed)
}

/// Matches `AI::ExpForRank(Rank rank, bool ingame)`.
///
/// # Safety
/// `table` must be readable for `count` floats when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_exp_for_rank(
    rank: i32,
    ingame: bool,
    table: *const f32,
    count: i32,
) -> f32 {
    let slice = if count <= 0 || table.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `table` holds `count` readable floats.
        unsafe { std::slice::from_raw_parts(table, count as usize) }
    };
    ai::exp_for_rank(rank, ingame, slice)
}

/// Matches `AI::RankFromExp(float exp, bool ingame)`.
///
/// # Safety
/// `table` must be readable for `count` floats when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_rank_from_exp(
    exp: f32,
    ingame: bool,
    table: *const f32,
    count: i32,
) -> i32 {
    let slice = if count <= 0 || table.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `table` holds `count` readable floats.
        unsafe { std::slice::from_raw_parts(table, count as usize) }
    };
    ai::rank_from_exp(exp, ingame, slice)
}

/// Matches `Poseidon::ExperienceForDestroyedCost(float cost)`.
///
/// # Safety
/// `table` must be readable for `count` entries when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_experience_for_destroyed_cost(
    cost: f32,
    table: *const ExperienceDestroyInfo,
    count: i32,
) -> f32 {
    let slice = if count <= 0 || table.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `table` holds `count` readable entries.
        unsafe { std::slice::from_raw_parts(table, count as usize) }
    };
    ai::experience_for_destroyed_cost(cost, slice)
}

/// Matches the active `#else` (`USE_BAD_COST_FUNCTION == 0`) step-cost combination math
/// in `ASSCostFunction::operator()`.
#[no_mangle]
pub extern "C" fn prs_ass_step_cost(
    dx: i32,
    dz: i32,
    c_from: f32,
    c_to: f32,
    c_mid1: f32,
    c_mid2: f32,
) -> f32 {
    ai::ass_step_cost(dx, dz, c_from, c_to, c_mid1, c_mid2)
}

/// Matches `Heuristic(float dx, float dz)` in `engine/Poseidon/AI/Path/PathPlanner.cpp`.
#[no_mangle]
pub extern "C" fn prs_path_planner_heuristic(dx: f32, dz: f32) -> f32 {
    ai::path_planner_heuristic(dx, dz)
}

/// Matches `AIPathPlanner::Distance(int index, Vector3Par pos)` in
/// `engine/Poseidon/AI/Path/PathPlanner.cpp`.
///
/// # Safety
/// `beg`, `end`, and `pos` must each be readable for 3 floats.
#[no_mangle]
pub unsafe extern "C" fn prs_path_planner_segment_dist2(
    beg: *const f32,
    end: *const f32,
    pos: *const f32,
) -> f32 {
    if beg.is_null() || end.is_null() || pos.is_null() {
        return f32::NAN;
    }
    // SAFETY: caller promises each pointer holds 3 readable floats.
    let (b, e, p) = unsafe {
        (*(beg.cast::<[f32; 3]>()), *(end.cast::<[f32; 3]>()), *(pos.cast::<[f32; 3]>()))
    };
    ai::path_planner_segment_dist2(b, e, p)
}

/// Matches `AIPathPlanner::FindBestIndex(Vector3Par pos)` in
/// `engine/Poseidon/AI/Path/PathPlanner.cpp`.
///
/// # Safety
/// `positions` must be readable for `count * 3` floats when `count > 0`;
/// `pos` must be readable for 3 floats.
#[no_mangle]
pub unsafe extern "C" fn prs_path_planner_find_best_index(
    positions: *const f32,
    count: i32,
    pos: *const f32,
) -> i32 {
    if count <= 0 || positions.is_null() || pos.is_null() {
        return -1;
    }
    // SAFETY: caller promises `positions` holds `count` triples and `pos` holds 3 floats.
    let (slice, p) = unsafe {
        (
            std::slice::from_raw_parts(positions.cast::<[f32; 3]>(), count as usize),
            *(pos.cast::<[f32; 3]>()),
        )
    };
    ai::path_planner_find_best_index(slice, p)
}

/// Matches `RankToSkill(int rank)` in `engine/Poseidon/AI/ArcadeTemplate.cpp`.
#[no_mangle]
pub extern "C" fn prs_ai_rank_to_skill(rank: i32) -> f32 {
    ai::rank_to_skill(rank)
}

/// Matches the shared XZ position and degree-angle rotation in
/// `ArcadeUnitInfo::Rotate`, `ArcadeSensorInfo::Rotate`, and `ArcadeMarkerInfo::Rotate`
/// (`engine/Poseidon/AI/ArcadeTemplate.cpp`).
///
/// # Safety
/// Non-null output pointers (`out_x`, `out_z`, `out_angle_deg`) must be valid and writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn prs_ai_rotate_arcade_xz(
    pos_x: f32,
    pos_z: f32,
    angle_deg: f32,
    center_x: f32,
    center_z: f32,
    alpha: f32,
    out_x: *mut f32,
    out_z: *mut f32,
    out_angle_deg: *mut f32,
) {
    let res = ai::rotate_arcade_xz(pos_x, pos_z, angle_deg, center_x, center_z, alpha);
    // SAFETY: caller promises non-null output pointers are valid and writable.
    unsafe {
        if !out_x.is_null() {
            out_x.write(res.x);
        }
        if !out_z.is_null() {
            out_z.write(res.z);
        }
        if !out_angle_deg.is_null() {
            out_angle_deg.write(res.angle_deg);
        }
    }
}

/// Matches the bounds check and `OperItemRange` cell decomposition in
/// `AILocker::LockItem` and `AILocker::UnlockItem` (`engine/Poseidon/AI/AIUnit.cpp`).
///
/// # Safety
/// If `out` is non-null, it must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_locker_item_cell(
    x: i32,
    z: i32,
    oper_item_range: i32,
    land_range: i32,
    out: *mut LockerItemCell,
) -> bool {
    let Some(cell) = ai::ai_locker_item_cell(x, z, oper_item_range, land_range) else {
        return false;
    };
    if !out.is_null() {
        // SAFETY: caller promises `out` is valid and writable when non-null.
        unsafe { out.write(cell) };
    }
    true
}

/// Enumerates `(cx, cz)` grid cells covered by `AILocker::LockPosition` and
/// `AILocker::UnlockPosition` in `engine/Poseidon/AI/AIUnit.cpp`.
///
/// # Safety
/// If `callback` is non-null, it must be safe to call with `ctx` and each `(cx, cz)` cell.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_locker_position_cells(
    pos_x: f32,
    pos_z: f32,
    radius: f32,
    oper_item_grid: f32,
    inv_oper_item_grid: f32,
    ctx: *mut core::ffi::c_void,
    callback: Option<unsafe extern "C" fn(ctx: *mut core::ffi::c_void, cx: i32, cz: i32)>,
) {
    let Some(cb) = callback else {
        return;
    };
    ai::ai_locker_position_cells(
        pos_x,
        pos_z,
        radius,
        oper_item_grid,
        inv_oper_item_grid,
        |cx, cz| {
            // SAFETY: caller promises `cb` is safe to invoke with `ctx`.
            unsafe { cb(ctx, cx, cz) };
        },
    );
}

/// Matches `AITargetInfo::FadingPositionAccuracy` in `engine/Poseidon/AI/AICenterStats.cpp`.
#[no_mangle]
pub extern "C" fn prs_ai_target_fading_position_accuracy(glob_time_ms: i32, time_ms: i32) -> f32 {
    ai::ai_target_fading_position_accuracy(glob_time_ms, time_ms)
}

/// Matches `AITargetInfo::FadingSideAccuracy` and `AITargetInfo::FadingTypeAccuracy`
/// in `engine/Poseidon/AI/AICenterStats.cpp`.
#[no_mangle]
pub extern "C" fn prs_ai_target_fading_accuracy(
    glob_time_ms: i32,
    time_ms: i32,
    accuracy: f32,
) -> f32 {
    ai::ai_target_fading_accuracy(glob_time_ms, time_ms, accuracy)
}

/// Enumerates `(cx, cz)` dirty exposure cells for `AIMap::ProcessChange` in
/// `engine/Poseidon/AI/AICenterStats.cpp`.
///
/// # Safety
/// If `callback` is non-null, it must be safe to call with `ctx` and each `(cx, cz)` cell.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_exposure_dirty_cells(
    x: i32,
    z: i32,
    max_range: f32,
    inv_land_grid: f32,
    land_range: i32,
    land_range_mask: i32,
    ctx: *mut core::ffi::c_void,
    callback: Option<unsafe extern "C" fn(ctx: *mut core::ffi::c_void, cx: i32, cz: i32)>,
) {
    let Some(cb) = callback else {
        return;
    };
    ai::ai_exposure_dirty_cells(
        x,
        z,
        max_range,
        inv_land_grid,
        land_range,
        land_range_mask,
        |cx, cz| {
            // SAFETY: caller promises `cb` is safe to invoke with `ctx`.
            unsafe { cb(ctx, cx, cz) };
        },
    );
}

/// Matches the backward insert-delete cancellation scan in `AIMap::AddChange`
/// (`engine/Poseidon/AI/AICenterStats.cpp`).
///
/// # Safety
/// `queue` must be readable for `count` elements when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_map_find_cancel_change(
    queue: *const AiTargetChangeKey,
    count: usize,
    erase: bool,
    enemy: bool,
    id_exact: u64,
    type_id: u64,
) -> i32 {
    let slice = if count == 0 || queue.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `queue` holds `count` readable entries.
        unsafe { std::slice::from_raw_parts(queue, count) }
    };
    ai::ai_map_find_cancel_change(slice, erase, enemy, id_exact, type_id)
}

/// Matches `AICenter::GetLanguage()` in `engine/Poseidon/AI/AICenterStats.cpp`.
#[no_mangle]
pub extern "C" fn prs_ai_center_get_language(side: i32) -> i32 {
    ai::ai_center_get_language(side)
}

/// Matches `AICenter::IsFriendly(TargetSide side)` in `engine/Poseidon/AI/AICenterStats.cpp`.
///
/// # Safety
/// `friends` must be readable for `count` floats when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_center_is_friendly(
    friends: *const f32,
    count: usize,
    side: i32,
) -> bool {
    let slice = if count == 0 || friends.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `friends` holds `count` readable floats.
        unsafe { std::slice::from_raw_parts(friends, count) }
    };
    ai::ai_center_is_friendly(slice, side)
}

/// Matches `AICenter::IsEnemy(TargetSide side)` in `engine/Poseidon/AI/AICenterStats.cpp`.
///
/// # Safety
/// `friends` must be readable for `count` floats when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_ai_center_is_enemy(
    friends: *const f32,
    count: usize,
    side: i32,
) -> bool {
    let slice = if count == 0 || friends.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `friends` holds `count` readable floats.
        unsafe { std::slice::from_raw_parts(friends, count) }
    };
    ai::ai_center_is_enemy(slice, side)
}
