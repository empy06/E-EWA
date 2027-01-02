//! C interface to `poseidon_game::mission`.

use poseidon_game::mission::{
    self, AsoDoor, AsoIterField, AsoIteratorState, OperDoor, OperFieldRasterizeBounds,
    OperMapCellRange, OperMapFieldCell, OperPathStep, TitleEffectTimed,
};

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

/// Matches `OperMap::FindDoor(int x, int z)`. Returns door index, or `-1` when not found.
///
/// # Safety
/// `doors` must be readable for `count` elements when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_oper_find_door(
    doors: *const OperDoor,
    count: usize,
    x: i32,
    z: i32,
) -> i32 {
    if count == 0 || doors.is_null() {
        return -1;
    }
    // SAFETY: caller promises `doors` holds `count` readable entries.
    let slice = unsafe { std::slice::from_raw_parts(doors, count) };
    mission::find_door(slice, x, z).and_then(|i| i32::try_from(i).ok()).unwrap_or(-1)
}

/// Matches `OperMap::FindDoor(int x, int z, Object* house)`. Returns door index, or `-1`.
///
/// # Safety
/// `doors` must be readable for `count` elements when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_oper_find_door_house(
    doors: *const OperDoor,
    count: usize,
    x: i32,
    z: i32,
    house_id: usize,
) -> i32 {
    if count == 0 || doors.is_null() {
        return -1;
    }
    // SAFETY: caller promises `doors` holds `count` readable entries.
    let slice = unsafe { std::slice::from_raw_parts(doors, count) };
    mission::find_door_house(slice, x, z, house_id)
        .and_then(|i| i32::try_from(i).ok())
        .unwrap_or(-1)
}

/// Matches `OperMap::FindDoor(OperInfo&, xs, zs, xe, ze)` and `FindDoor(xs, zs, xe, ze)`.
///
/// # Safety
/// `doors` must be readable for `count` elements when `count > 0`. `out_d1` and `out_d2`
/// must be valid writable pointers when non-null.
#[no_mangle]
pub unsafe extern "C" fn prs_oper_find_door_pair(
    doors: *const OperDoor,
    count: usize,
    xs: i32,
    zs: i32,
    xe: i32,
    ze: i32,
    out_d1: *mut i32,
    out_d2: *mut i32,
) -> bool {
    if count == 0 || doors.is_null() {
        return false;
    }
    // SAFETY: caller promises `doors` holds `count` readable entries.
    let slice = unsafe { std::slice::from_raw_parts(doors, count) };
    match mission::find_door_pair(slice, xs, zs, xe, ze) {
        Some((d1, d2)) => {
            if let (Ok(i1), Ok(i2)) = (i32::try_from(d1), i32::try_from(d2)) {
                // SAFETY: caller promises non-null out pointers are valid and writable.
                unsafe {
                    if !out_d1.is_null() {
                        out_d1.write(i1);
                    }
                    if !out_d2.is_null() {
                        out_d2.write(i2);
                    }
                }
                true
            } else {
                false
            }
        }
        None => false,
    }
}

/// Matches the consecutive same-house step collapsing pass in `OperMap::ResultPath`.
///
/// # Safety
/// `steps` must be readable and writable for `count` elements when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_oper_collapse_path_steps(
    steps: *mut OperPathStep,
    count: usize,
) -> usize {
    if count == 0 || steps.is_null() {
        return 0;
    }
    // SAFETY: caller promises `steps` holds `count` valid mutable entries.
    let slice = unsafe { std::slice::from_raw_parts_mut(steps, count) };
    mission::collapse_same_house_steps(slice)
}

/// Same as [`prs_oper_collapse_path_steps`], additionally writing surviving original
/// indices into `out_kept_indices[..new_len]`.
///
/// # Safety
/// `steps` and `out_kept_indices` must be valid for `count` elements when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_oper_collapse_path_steps_indexed(
    steps: *mut OperPathStep,
    count: usize,
    out_kept_indices: *mut usize,
) -> usize {
    if count == 0 || steps.is_null() || out_kept_indices.is_null() {
        return 0;
    }
    // SAFETY: caller promises `steps` holds `count` valid mutable entries.
    let slice = unsafe { std::slice::from_raw_parts_mut(steps, count) };
    // SAFETY: caller promises `out_kept_indices` holds `count` valid mutable entries.
    let kept = unsafe { std::slice::from_raw_parts_mut(out_kept_indices, count) };
    mission::collapse_same_house_steps_indexed(slice, kept)
}

/// Matches `EndsWithIgnoreCase(value, suffix)` in `MissionTemplateCatalog.cpp`.
///
/// # Safety
/// `value` must be readable for `value_len` bytes when `value_len > 0`; `suffix` must be
/// readable for `suffix_len` bytes when `suffix_len > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_ends_with_ignore_case(
    value: *const u8,
    value_len: usize,
    suffix: *const u8,
    suffix_len: usize,
) -> bool {
    let v = if value_len == 0 || value.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `value` holds `value_len` readable bytes.
        unsafe { std::slice::from_raw_parts(value, value_len) }
    };
    let s = if suffix_len == 0 || suffix.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `suffix` holds `suffix_len` readable bytes.
        unsafe { std::slice::from_raw_parts(suffix, suffix_len) }
    };
    mission::ends_with_ignore_case(v, s)
}

/// Matches the prefix length of `StripSuffix(value, suffix)` in `MissionTemplateCatalog.cpp`.
#[no_mangle]
pub extern "C" fn prs_strip_suffix_len(value_len: usize, suffix_len: usize) -> usize {
    mission::strip_suffix_len(value_len, suffix_len)
}

/// Matches `GetMissionTemplateRoot(bool multiplayer)`.
/// Returns a static NUL-terminated ASCII pointer (`"Templates"` or `"SPTemplates"`).
#[no_mangle]
pub extern "C" fn prs_mission_template_root(multiplayer: bool) -> *const i8 {
    if multiplayer {
        c"Templates".as_ptr()
    } else {
        c"SPTemplates".as_ptr()
    }
}

/// Matches `GetMissionTemplateBasePath(multiplayer, templ, world)`.
///
/// Writes `<root>\<templ>.<world>` into `out_buf` (up to `out_cap` bytes) and returns
/// the total byte length required (excluding any NUL terminator).
///
/// # Safety
/// `templ`, `world` must be readable for their lengths when non-zero; `out_buf` must be
/// writable for `out_cap` bytes when non-null and `out_cap > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_mission_template_base_path(
    multiplayer: bool,
    templ: *const u8,
    templ_len: usize,
    world: *const u8,
    world_len: usize,
    out_buf: *mut u8,
    out_cap: usize,
) -> usize {
    let t = if templ_len == 0 || templ.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `templ` holds `templ_len` readable bytes.
        unsafe { std::slice::from_raw_parts(templ, templ_len) }
    };
    let w = if world_len == 0 || world.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `world` holds `world_len` readable bytes.
        unsafe { std::slice::from_raw_parts(world, world_len) }
    };
    let path = mission::get_mission_template_base_path(multiplayer, t, w);
    if !out_buf.is_null() && out_cap > 0 {
        let to_copy = path.len().min(out_cap);
        // SAFETY: caller promises `out_buf` holds `out_cap >= to_copy` writable bytes.
        unsafe { std::ptr::copy_nonoverlapping(path.as_ptr(), out_buf, to_copy) };
    }
    path.len()
}

/// Byte-offset spans produced by [`prs_describe_mission_file`].
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrsMissionSelectionSpans {
    pub parent_dir: PrsByteSpan,
    pub mission_name: PrsByteSpan,
    pub world_name: PrsByteSpan,
}

/// Matches `MissionPathLoader::Loader::DescribeMissionFile`, writing byte spans into `out`.
///
/// # Safety
/// `path` must be readable for `len` bytes when `len > 0`; `out` must be valid and writable
/// when non-null.
#[no_mangle]
pub unsafe extern "C" fn prs_describe_mission_file(
    path: *const u8,
    len: usize,
    out: *mut PrsMissionSelectionSpans,
) -> bool {
    if len == 0 || path.is_null() || out.is_null() {
        return false;
    }
    // SAFETY: caller promises `path` holds `len` readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(path, len) };
    let Some(spans) = mission::describe_mission_file_spans(bytes) else {
        return false;
    };
    // SAFETY: caller promises `out` is valid and writable.
    unsafe {
        out.write(PrsMissionSelectionSpans {
            parent_dir: PrsByteSpan { start: spans.parent_dir.0, end: spans.parent_dir.1 },
            mission_name: PrsByteSpan { start: spans.mission_name.0, end: spans.mission_name.1 },
            world_name: PrsByteSpan { start: spans.world_name.0, end: spans.world_name.1 },
        });
    }
    true
}

/// Matches `VoNChatChannelToChatChannel(int channel)` in `engine/Poseidon/Game/Chat.cpp`.
#[no_mangle]
pub extern "C" fn prs_von_chat_channel_to_chat_channel(channel: i32) -> i32 {
    mission::von_chat_channel_to_chat_channel(channel)
}

/// Matches the index update in `ChatList::BrowseUp()`.
#[no_mangle]
pub extern "C" fn prs_chat_browse_up(offset: i32, size: i32) -> i32 {
    mission::chat_browse_up(offset, size)
}

/// Matches the index update in `ChatList::BrowseDown()`.
#[no_mangle]
pub extern "C" fn prs_chat_browse_down(offset: i32) -> i32 {
    mission::chat_browse_down(offset)
}

/// Matches the direction-delta wrap in `ASOCostFunction::operator()`.
#[no_mangle]
pub extern "C" fn prs_aso_turn_dir_delta(dir_from: i32, dir_to: i32) -> i32 {
    mission::aso_turn_dir_delta(dir_from, dir_to)
}

/// Matches the step-cost switch and turn-cost addition in `ASOCostFunction::operator()`.
#[no_mangle]
pub extern "C" fn prs_aso_step_cost(
    dx: i32,
    dz: i32,
    c_from: f32,
    c_to: f32,
    c_mid1: f32,
    c_mid2: f32,
    turn_cost: f32,
) -> f32 {
    mission::aso_step_cost(dx, dz, c_from, c_to, c_mid1, c_mid2, turn_cost)
}

/// Matches the door / inside-house step cost in `ASOCostFunction::operator()`.
#[no_mangle]
pub extern "C" fn prs_aso_door_step_cost(
    dx: i32,
    dz: i32,
    coef: f32,
    oper_item_grid: f32,
    min_cost: f32,
) -> f32 {
    mission::aso_door_step_cost(dx, dz, coef, oper_item_grid, min_cost)
}

/// Initializes an [`AsoIteratorState`], matching `ASOIterator::ASOIterator`.
///
/// # Safety
/// `doors` must be readable for `door_count` entries when `door_count > 0`;
/// `out_state` must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_aso_iterator_init(
    x: i32,
    z: i32,
    doors: *const AsoDoor,
    door_count: usize,
    has_map: bool,
    out_state: *mut AsoIteratorState,
) {
    if out_state.is_null() {
        return;
    }
    let slice = if door_count == 0 || doors.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `doors` holds `door_count` readable entries.
        unsafe { std::slice::from_raw_parts(doors, door_count) }
    };
    // SAFETY: caller promises `out_state` is valid and writable.
    unsafe { out_state.write(AsoIteratorState::new(x, z, slice, has_map)) };
}

/// Matches `ASOIterator::operator bool() const`.
///
/// # Safety
/// `state` must be valid and readable.
#[no_mangle]
pub unsafe extern "C" fn prs_aso_iterator_valid(state: *const AsoIteratorState) -> bool {
    if state.is_null() {
        return false;
    }
    // SAFETY: caller promises `state` is valid and readable.
    unsafe { (*state).is_valid() }
}

/// Matches `ASOIterator::operator++()`.
///
/// # Safety
/// `state` must be valid and writable; `doors` must be readable for `door_count` entries
/// when `door_count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_aso_iterator_advance(
    state: *mut AsoIteratorState,
    doors: *const AsoDoor,
    door_count: usize,
) {
    if state.is_null() {
        return;
    }
    let slice = if door_count == 0 || doors.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `doors` holds `door_count` readable entries.
        unsafe { std::slice::from_raw_parts(doors, door_count) }
    };
    // SAFETY: caller promises `state` is valid and writable.
    unsafe { (*state).advance(slice) };
}

/// Matches `ASOIterator::operator ASOField()`.
///
/// # Safety
/// `state` must be valid and readable; `doors` must be readable for `door_count` entries
/// when `door_count > 0`; `out_field` must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_aso_iterator_current(
    state: *const AsoIteratorState,
    doors: *const AsoDoor,
    door_count: usize,
    out_field: *mut AsoIterField,
) {
    if state.is_null() || out_field.is_null() {
        return;
    }
    let slice = if door_count == 0 || doors.is_null() {
        &[]
    } else {
        // SAFETY: caller promises `doors` holds `door_count` readable entries.
        unsafe { std::slice::from_raw_parts(doors, door_count) }
    };
    // SAFETY: caller promises `state` is readable and `out_field` is writable.
    let field = unsafe { (*state).current(slice) };
    // SAFETY: caller promises `out_field` is valid and writable.
    unsafe { out_field.write(field) };
}

/// Matches `OperMap::GetCost(int xf, int zf, int dir, ...)` in
/// `engine/Poseidon/Game/OperMap.cpp`.
///
/// # Safety
/// If `field_cost` is non-null, it must be safe to call with `ctx` and any `(x, z)`.
#[no_mangle]
pub unsafe extern "C" fn prs_oper_map_get_cost(
    xf: i32,
    zf: i32,
    dir: i32,
    ctx: *mut core::ffi::c_void,
    field_cost: Option<unsafe extern "C" fn(ctx: *mut core::ffi::c_void, x: i32, z: i32) -> f32>,
) -> f32 {
    let Some(cb) = field_cost else {
        return 0.0_f32;
    };
    mission::oper_map_get_cost(xf, zf, dir, |x, z| {
        // SAFETY: caller promises `cb` is safe to invoke with `ctx`.
        unsafe { cb(ctx, x, z) }
    })
}

/// Matches `OperMap::IsIntersection(int xs, int zs, int xe, int ze, float& cost, float& costPerItem, ...)`
/// in `engine/Poseidon/Game/OperMap.cpp`.
///
/// # Safety
/// If `field_cost` is non-null, it must be safe to call with `ctx` and any `(x, z)`.
/// Non-null `out_cost` and `out_cost_per_item` must be valid writable pointers.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn prs_oper_map_is_intersection(
    xs: i32,
    zs: i32,
    xe: i32,
    ze: i32,
    get_unaccessible: f32,
    ctx: *mut core::ffi::c_void,
    field_cost: Option<unsafe extern "C" fn(ctx: *mut core::ffi::c_void, x: i32, z: i32) -> f32>,
    out_cost: *mut f32,
    out_cost_per_item: *mut f32,
) -> bool {
    let Some(cb) = field_cost else {
        return false;
    };
    let (hit, cost, cost_per_item) =
        mission::oper_map_is_intersection(xs, zs, xe, ze, get_unaccessible, |x, z| {
            // SAFETY: caller promises `cb` is safe to invoke with `ctx`.
            unsafe { cb(ctx, x, z) }
        });
    // SAFETY: caller promises non-null output pointers are valid and writable.
    unsafe {
        if !out_cost.is_null() {
            out_cost.write(cost);
        }
        if !out_cost_per_item.is_null() && !hit {
            out_cost_per_item.write(cost_per_item);
        }
    }
    hit
}

/// Matches the bounds check and `OperItemRange` cell decomposition in
/// `OperMap::GetFieldCost` (`engine/Poseidon/Game/OperMap.cpp`).
///
/// # Safety
/// If `out` is non-null, it must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_oper_map_field_cell(
    x: i32,
    z: i32,
    oper_item_range: i32,
    land_range: i32,
    out: *mut OperMapFieldCell,
) -> bool {
    let Some(cell) = mission::oper_map_field_cell(x, z, oper_item_range, land_range) else {
        return false;
    };
    if !out.is_null() {
        // SAFETY: caller promises `out` is valid and writable when non-null.
        unsafe { out.write(cell) };
    }
    true
}

/// Matches the initial `nMax` calculation and `< 160` guard in
/// `OperMap::FindNearestEmpty` (`engine/Poseidon/Game/OperMap.cpp`).
///
/// # Safety
/// If `out_nmax` is non-null, it must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_oper_map_find_nearest_empty_nmax(
    x: i32,
    z: i32,
    xbase: i32,
    zbase: i32,
    xsize: i32,
    zsize: i32,
    out_nmax: *mut i32,
) -> bool {
    let Some(n_max) = mission::oper_map_find_nearest_empty_nmax(x, z, xbase, zbase, xsize, zsize)
    else {
        return false;
    };
    if !out_nmax.is_null() {
        // SAFETY: caller promises `out_nmax` is valid and writable when non-null.
        unsafe { out_nmax.write(n_max) };
    }
    true
}

/// Matches the soldier house-distance `nMax` clamp in `OperMap::FindNearestEmpty`
/// (`engine/Poseidon/Game/OperMap.cpp`).
#[no_mangle]
pub extern "C" fn prs_oper_map_clamp_nmax_for_house_dist(
    n_max: i32,
    nearest_dist2: f32,
    inv_oper_item_grid: f32,
) -> i32 {
    mission::oper_map_clamp_nmax_for_house_dist(n_max, nearest_dist2, inv_oper_item_grid)
}

/// Matches the corner bounding-box scan and tile-overlap rejection in
/// `OperField::Rasterize` (`engine/Poseidon/Game/OperMapDoor.cpp` lines 481-521).
///
/// # Safety
/// `corners_xz` must be readable for 4 `[f32; 2]` pairs when non-null.
/// If `out` is non-null, it must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_oper_field_rasterize_bounds(
    corners_xz: *const [f32; 2],
    field_x: i32,
    field_z: i32,
    oper_item_range: i32,
    out: *mut OperFieldRasterizeBounds,
) -> bool {
    if corners_xz.is_null() {
        return false;
    }
    // SAFETY: caller promises `corners_xz` holds 4 readable `[f32; 2]` entries.
    let corners = unsafe { *(corners_xz.cast::<[[f32; 2]; 4]>()) };
    let Some(bounds) =
        mission::oper_field_rasterize_bounds(corners, field_x, field_z, oper_item_range)
    else {
        return false;
    };
    if !out.is_null() {
        // SAFETY: caller promises `out` is valid and writable when non-null.
        unsafe { out.write(bounds) };
    }
    true
}

/// Matches the straight-line run skipping loop in `OperMap::ResultPath`
/// (`engine/Poseidon/Game/OperMapDoor.cpp`).
///
/// # Safety
/// `xs`, `zs`, and `in_house` must each be readable for `count` elements when `count > 0`.
#[no_mangle]
pub unsafe extern "C" fn prs_oper_result_path_next_index(
    xs: *const i32,
    zs: *const i32,
    in_house: *const u8,
    count: usize,
    last_index: usize,
) -> usize {
    if count == 0 || xs.is_null() || zs.is_null() || in_house.is_null() {
        return last_index.saturating_add(1);
    }
    // SAFETY: caller promises all three arrays hold `count` readable entries.
    let (xs_s, zs_s, h_s) = unsafe {
        (
            std::slice::from_raw_parts(xs, count),
            std::slice::from_raw_parts(zs, count),
            std::slice::from_raw_parts(in_house, count),
        )
    };
    mission::oper_result_path_next_index(xs_s, zs_s, h_s, last_index)
}

/// Matches the final cost clamping loop in `OperMap::ResultPath`
/// (`engine/Poseidon/Game/OperMapDoor.cpp`).
///
/// Mutates `costs[1..count]` in place and invokes `on_high_cost(ctx, index)` for each
/// node where `diffCost > 1e5`. Returns the number of high-cost events emitted.
///
/// # Safety
/// `positions` must be readable for `count` `[f32; 3]` triples and `costs` must be
/// readable and writable for `count` `f32` values when `count > 0`.
/// If `on_high_cost` is non-null, it must be safe to call with `ctx` and an index.
#[no_mangle]
pub unsafe extern "C" fn prs_oper_result_path_clamp_costs(
    positions: *const f32,
    costs: *mut f32,
    count: usize,
    min_cost_per_m: f32,
    ctx: *mut core::ffi::c_void,
    on_high_cost: Option<unsafe extern "C" fn(ctx: *mut core::ffi::c_void, index: usize)>,
) -> usize {
    if count <= 1 || positions.is_null() || costs.is_null() {
        return 0;
    }
    // SAFETY: caller promises `positions` holds `count` triples and `costs` holds `count` floats.
    let (pos_s, cost_s) = unsafe {
        (
            std::slice::from_raw_parts(positions.cast::<[f32; 3]>(), count),
            std::slice::from_raw_parts_mut(costs, count),
        )
    };
    mission::oper_result_path_clamp_costs(pos_s, cost_s, min_cost_per_m, |idx| {
        if let Some(cb) = on_high_cost {
            // SAFETY: caller promises `cb` is safe to invoke with `ctx`.
            unsafe { cb(ctx, idx) };
        }
    })
}

/// Intersects `[x_min..=x_max] x [z_min..=z_max]` with `[0, land_range) x [0, land_range)`
/// for `OperMap::CreateMap` (`engine/Poseidon/Game/OperMap.cpp`).
///
/// # Safety
/// If `out` is non-null, it must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn prs_oper_map_clamp_create_range(
    x_min: i32,
    z_min: i32,
    x_max: i32,
    z_max: i32,
    land_range: i32,
    out: *mut OperMapCellRange,
) -> bool {
    let Some(range) = mission::oper_map_clamp_create_range(x_min, z_min, x_max, z_max, land_range)
    else {
        return false;
    };
    if !out.is_null() {
        // SAFETY: caller promises `out` is valid and writable when non-null.
        unsafe { out.write(range) };
    }
    true
}

/// Matches `operator<(OperItem& a, OperItem& b)` in `engine/Poseidon/Game/OperMap.cpp`.
#[no_mangle]
pub extern "C" fn prs_oper_item_less(a_cost: f32, a_heur: f32, b_cost: f32, b_heur: f32) -> bool {
    mission::oper_item_less(a_cost, a_heur, b_cost, b_heur)
}

/// Matches `operator<=(OperItem& a, OperItem& b)` in `engine/Poseidon/Game/OperMap.cpp`.
#[no_mangle]
pub extern "C" fn prs_oper_item_less_or_equal(
    a_cost: f32,
    a_heur: f32,
    b_cost: f32,
    b_heur: f32,
) -> bool {
    mission::oper_item_less_or_equal(a_cost, a_heur, b_cost, b_heur)
}

/// Matches the sample center `(xt, zt)` computation in `OperField::CreateField`
/// (`engine/Poseidon/Game/OperMapDoor.cpp`).
///
/// # Safety
/// Non-null `out_xt` and `out_zt` must be valid and writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn prs_oper_field_sample_center(
    field_x: i32,
    field_z: i32,
    ix: i32,
    iz: i32,
    land_grid: f32,
    oper_item_grid: f32,
    out_xt: *mut f32,
    out_zt: *mut f32,
) {
    let [xt, zt] =
        mission::oper_field_sample_center(field_x, field_z, ix, iz, land_grid, oper_item_grid);
    // SAFETY: caller promises non-null output pointers are valid and writable.
    unsafe {
        if !out_xt.is_null() {
            out_xt.write(xt);
        }
        if !out_zt.is_null() {
            out_zt.write(zt);
        }
    }
}

/// Matches the water classification check in `OperField::CreateField`
/// (`engine/Poseidon/Game/OperMapDoor.cpp`).
#[no_mangle]
pub extern "C" fn prs_oper_field_classify_water(yt: f32) -> i32 {
    mission::oper_field_classify_water(yt)
}
