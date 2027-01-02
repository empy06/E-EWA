//! Game, AI pathfinding heuristic, title effect, and mission ending leaf math.
//!
//! Exact bit-for-bit ports of:
//! - `engine/Poseidon/Game/OperMap.cpp` (`OperHeuristic`, `AI::CalcDirection`,
//!   `ASOHeuristicFunction::operator()`)
//! - `engine/Poseidon/Game/TitEffects.cpp` (`TitleEffectTimed`, `SubtitleShadowOffset`,
//!   `SplitTitleLines`)
//! - `engine/Poseidon/Game/Mission/MissionInfo.cpp` (`EndingsFromSensorFlags`)
//! - `engine/Poseidon/Game/OperMapDoor.cpp` (`FindDoor`, `ResultPath` same-house collapse,
//!   `OperField::Rasterize` bounds and overlap rejection)
//! - `engine/Poseidon/Game/Mission/MissionTemplateCatalog.cpp` (`EndsWithIgnoreCase`,
//!   `StripSuffix`, `GetMissionTemplateRoot`, `GetMissionTemplateBasePath`)

/// Matches `Poseidon::Foundation::HPi` (`H_PI`) in `MathDefs.hpp`.
pub const H_PI: f32 = std::f32::consts::PI;

/// Matches `Poseidon::Foundation::HSqrt2` (`H_SQRT2`) in `MathDefs.hpp`.
pub const H_SQRT2: f32 = std::f32::consts::SQRT_2;

/// Matches `::toIntFloor(float)` via `poseidon_core::math::round_down`.
#[inline]
fn to_int_floor(f: f32) -> i32 {
    poseidon_core::math::round_down(f)
}

/// Matches `::toInt(float)` in `engine/Poseidon/Foundation/Common/FltOpts.hpp`.
#[inline]
fn to_int(f: f32) -> i32 {
    let r = f.round_ties_even();
    if r >= 2_147_483_648.0_f32 {
        i32::MAX
    } else if r < -2_147_483_648.0_f32 {
        i32::MIN
    } else {
        r as i32
    }
}

/// Matches `OperHeuristic(float dx, float dz)` in `engine/Poseidon/Game/OperMap.cpp`.
///
/// In C++, the `0.5` literal is `double`, so both products and the final sum are
/// evaluated in `f64` before narrowing back to `f32`.
pub fn oper_heuristic(dx: f32, dz: f32) -> f32 {
    let dx = dx.abs();
    let dz = dz.abs();
    let sum = dx + dz;
    let adif = (dx - dz).abs();
    let min_d2 = sum - adif;
    let max_d2 = sum + adif;
    let straight = f64::from(max_d2 - min_d2) * 0.5_f64;
    let diag = (f64::from(H_SQRT2) * 0.5_f64) * f64::from(min_d2);
    (straight + diag) as f32
}

/// Matches `AI::CalcDirection(Vector3 direction)` in `engine/Poseidon/Game/OperMap.cpp`.
///
/// Returns one of 16 compass directions (preserving the C++ wrap `> 16` -> `-= 16`,
/// `< 0` -> `+= 16`, so `16` is kept as `16`).
pub fn calc_direction(dir: [f32; 3]) -> i32 {
    let mut angle = dir[0].atan2(dir[2]) + H_PI;
    angle *= 8.0_f32 / H_PI;
    let mut d = to_int(angle);
    if d > 16 {
        d -= 16;
    }
    if d < 0 {
        d += 16;
    }
    d
}

/// Matches `ASOHeuristicFunction::operator()` in `engine/Poseidon/Game/OperMap.cpp`.
///
/// When `xs == xe && zs == ze`, returns `0.0` (matching `ASOField::operator==`, which
/// compares only `(x, z)` via `u.key`). When `dir == 0xee`, the direction penalty is
/// skipped.
pub fn aso_heuristic(
    xs: i32,
    zs: i32,
    dir: i32,
    xe: i32,
    ze: i32,
    coef: f32,
    turn_cost_1: f32,
) -> f32 {
    if xs == xe && zs == ze {
        return 0.0_f32;
    }

    let dx = xs.wrapping_sub(xe).wrapping_abs();
    let dz = zs.wrapping_sub(ze).wrapping_abs();
    let dif = (dx.wrapping_sub(dz) as f64).abs() as f32;
    let mut result = coef * (dif + (0.5_f32 * H_SQRT2) * (dx.wrapping_add(dz) as f32 - dif));

    if dir != 0xee {
        let mut dir_d =
            calc_direction([xe.wrapping_sub(xs) as f32, 0.0_f32, ze.wrapping_sub(zs) as f32])
                .wrapping_sub(dir);
        if dir_d >= 8 {
            dir_d -= 16;
        } else if dir_d < -8 {
            dir_d += 16;
        }
        if dir_d != 0 {
            result += turn_cost_1 * dir_d.wrapping_abs() as f32;
        }
    }

    result
}

/// Mirrors `TitleEffectTimed` in `engine/Poseidon/Game/TitEffects.cpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TitleEffectTimed {
    pub speed: f32,
    pub time_to_live: f32,
    pub fade_in_time: f32,
    pub fade_in_total: f32,
    pub fade_out_time: f32,
    pub fade_out_total: f32,
    pub alpha: f32,
}

impl Default for TitleEffectTimed {
    fn default() -> Self {
        Self::new()
    }
}

impl TitleEffectTimed {
    /// Matches `TitleEffectTimed::TitleEffectTimed()`.
    pub fn new() -> Self {
        Self {
            speed: 1.0_f32,
            time_to_live: 0.0_f32,
            fade_in_time: 0.0_f32,
            fade_in_total: 0.0_f32,
            fade_out_time: 0.0_f32,
            fade_out_total: 0.0_f32,
            alpha: 0.0_f32,
        }
    }

    /// Matches `TitleEffectTimed::SetTimes(float fadeIn, float live, float fadeOut)`.
    pub fn set_times(&mut self, fade_in: f32, live: f32, fade_out: f32) {
        self.fade_in_time = fade_in;
        self.fade_in_total = fade_in;
        self.fade_out_time = fade_out;
        self.fade_out_total = fade_out;
        self.time_to_live = live;
        self.alpha = 0.0_f32;
    }

    /// Matches `TitleEffectTimed::Simulate(float deltaT)`.
    pub fn simulate(&mut self, delta_t: f32) {
        let dt = delta_t / self.speed;
        if self.fade_in_time > 0.0_f32 {
            self.fade_in_time -= dt;
            self.alpha = 1.0_f32 - self.fade_in_time / self.fade_in_total;
        } else if self.time_to_live > 0.0_f32 {
            self.time_to_live -= dt;
            self.alpha = 1.0_f32;
        } else {
            self.fade_out_time -= dt;
            self.alpha = self.fade_out_time / self.fade_out_total;
        }
        // Matches `saturate(_alpha, 0, 1)` (preserves NaN).
        self.alpha = self.alpha.clamp(0.0_f32, 1.0_f32);
    }

    /// Matches `TitleEffectTimed::IsTerminated()`.
    pub fn is_terminated(&self) -> bool {
        if self.fade_in_time > 0.0_f32 {
            return false;
        }
        if self.time_to_live > 0.0_f32 {
            return false;
        }
        if self.fade_out_time > 0.0_f32 {
            return false;
        }
        true
    }

    /// Matches `TitleEffectTimed::Terminate()`.
    pub fn terminate(&mut self) {
        self.time_to_live = 0.0_f32;
    }

    /// Matches `TitleEffectTimed::Prolong(float time)`.
    pub fn prolong(&mut self, time: f32) {
        if self.time_to_live > time {
            return;
        }
        if self.fade_out_time >= self.fade_out_total {
            self.time_to_live = time;
        } else if self.fade_out_time < time {
            self.fade_out_time = time;
            // Matches `saturateMax(_alpha, 0.2)` calling the `float` overload.
            if self.alpha < 0.2_f32 {
                self.alpha = 0.2_f32;
            }
            self.fade_out_total = self.fade_out_time / self.alpha;
        }
    }
}

/// Matches `SubtitleShadowOffset(int width2D, int height2D)` in
/// `engine/Poseidon/Game/TitEffects.cpp`.
pub fn subtitle_shadow_offset(width_2d: i32, height_2d: i32) -> [f32; 2] {
    let offset_y = 0.002_f32;
    let offset_x =
        if width_2d > 0 { (offset_y * (height_2d as f32)) / (width_2d as f32) } else { offset_y };
    [offset_x, offset_y]
}

/// Matches `SplitTitleLines(RString text, AutoArray<RString>& out)` in
/// `engine/Poseidon/Game/TitEffects.cpp`.
///
/// Splits on the literal two-byte marker `b"\\n"` (`0x5C 0x6E`). A raw newline byte
/// (`0x0A`) is left intact. Returns `(start, end)` byte offset ranges; empty input
/// returns an empty `Vec`.
pub fn split_title_lines(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if bytes.is_empty() {
        return out;
    }
    let mut start = 0;
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'\\' && bytes[i + 1] == b'n' {
            out.push((start, i));
            i += 2;
            start = i;
        } else {
            i += 1;
        }
    }
    out.push((start, bytes.len()));
    out
}

/// Matches `MissionInfo::EndingsFromSensorFlags(bool, const bool hasEnd[6])` in
/// `engine/Poseidon/Game/Mission/MissionInfo.cpp`.
///
/// Returns a bitmask where bit `i` is set iff `has_end[i]` is `true`.
/// `has_loose` is intentionally ignored to match C++.
pub fn endings_from_sensor_flags(_has_loose: bool, has_end: [bool; 6]) -> u8 {
    let mut mask = 0_u8;
    for (i, &present) in has_end.iter().enumerate() {
        if present {
            mask |= 1_u8 << i;
        }
    }
    mask
}

/// Mirrors `OperDoor` in `engine/Poseidon/Game/OperMap.hpp` for FFI queries.
///
/// `house_id` is the opaque building identity (0 represents null).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperDoor {
    pub x: i32,
    pub z: i32,
    pub house_id: usize,
    pub exit: i32,
}

/// Matches `OperMap::FindDoor(int x, int z)` in `engine/Poseidon/Game/OperMapDoor.cpp`.
///
/// Returns the index of the first door at `(x, z)` with a non-zero `house_id`.
pub fn find_door(doors: &[OperDoor], x: i32, z: i32) -> Option<usize> {
    doors.iter().position(|d| d.x == x && d.z == z && d.house_id != 0)
}

/// Matches `OperMap::FindDoor(int x, int z, Object* house)` in
/// `engine/Poseidon/Game/OperMapDoor.cpp`.
///
/// Preserves the C++ behavior of matching `house_id == 0` when queried with `0`.
pub fn find_door_house(doors: &[OperDoor], x: i32, z: i32, house_id: usize) -> Option<usize> {
    doors.iter().position(|d| d.x == x && d.z == z && d.house_id == house_id)
}

/// Matches `OperMap::FindDoor(OperInfo& info, int xs, int zs, int xe, int ze)` and
/// `OperMap::FindDoor(int xs, int zs, int xe, int ze)` in
/// `engine/Poseidon/Game/OperMapDoor.cpp`.
///
/// Returns `(start_door_index, end_door_index)` for the first non-zero-house door at
/// `(xs, zs)` that has a matching same-house door at `(xe, ze)`.
pub fn find_door_pair(
    doors: &[OperDoor],
    xs: i32,
    zs: i32,
    xe: i32,
    ze: i32,
) -> Option<(usize, usize)> {
    for (d1, door1) in doors.iter().enumerate() {
        if door1.x != xs || door1.z != zs || door1.house_id == 0 {
            continue;
        }
        if let Some(d2) = find_door_house(doors, xe, ze, door1.house_id) {
            return Some((d1, d2));
        }
    }
    None
}

/// Entry for the same-house step collapsing pass in `OperMap::ResultPath`
/// (`engine/Poseidon/Game/OperMapDoor.cpp`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperPathStep {
    pub house_id: usize,
    pub from: i32,
}

/// Collapses consecutive same-house path steps in place, matching lines 145-160 of
/// `engine/Poseidon/Game/OperMapDoor.cpp`.
///
/// When `last.house_id != 0 && cur.house_id == last.house_id`, `cur.from` is set to
/// `last.from` and `last` is deleted. Returns the new length.
pub fn collapse_same_house_steps(steps: &mut [OperPathStep]) -> usize {
    let mut write = 0_usize;
    for read in 0..steps.len() {
        if write > 0
            && steps[write - 1].house_id != 0
            && steps[read].house_id == steps[write - 1].house_id
        {
            let from = steps[write - 1].from;
            steps[write - 1] = OperPathStep { house_id: steps[read].house_id, from };
        } else {
            steps[write] = steps[read];
            write += 1;
        }
    }
    write
}

/// Same as [`collapse_same_house_steps`], additionally writing the original surviving
/// index of each compacted entry into `out_kept_indices[..new_len]` so callers with
/// extra per-step fields (like `OperInfo`) keep the trailing entry's metadata.
pub fn collapse_same_house_steps_indexed(
    steps: &mut [OperPathStep],
    out_kept_indices: &mut [usize],
) -> usize {
    let mut write = 0_usize;
    for read in 0..steps.len() {
        if write > 0
            && steps[write - 1].house_id != 0
            && steps[read].house_id == steps[write - 1].house_id
        {
            let from = steps[write - 1].from;
            steps[write - 1] = OperPathStep { house_id: steps[read].house_id, from };
            out_kept_indices[write - 1] = read;
        } else {
            steps[write] = steps[read];
            out_kept_indices[write] = read;
            write += 1;
        }
    }
    write
}

/// Matches the straight-line run skipping loop in `OperMap::ResultPath`
/// (`engine/Poseidon/Game/OperMapDoor.cpp`).
///
/// Starting from `i = last_index + 1`, advances `i` while `i < n - 1`, neither node `i`
/// nor `i + 1` is inside a house (`in_house[...] == 0`), and the step vector
/// `(xs[i + 1] - xs[i], zs[i + 1] - zs[i])` matches `(dx, dz)`.
pub fn oper_result_path_next_index(
    xs: &[i32],
    zs: &[i32],
    in_house: &[u8],
    last_index: usize,
) -> usize {
    let n = xs.len().min(zs.len()).min(in_house.len());
    let mut i = last_index.saturating_add(1);
    if i == 0 || i >= n {
        return i;
    }
    let dx = xs[i].wrapping_sub(xs[i - 1]);
    let dz = zs[i].wrapping_sub(zs[i - 1]);
    while i < n - 1
        && in_house[i] == 0
        && in_house[i + 1] == 0
        && xs[i + 1].wrapping_sub(xs[i]) == dx
        && zs[i + 1].wrapping_sub(zs[i]) == dz
    {
        i += 1;
    }
    i
}

/// Matches the final cost clamping loop in `OperMap::ResultPath`
/// (`engine/Poseidon/Game/OperMapDoor.cpp`).
///
/// Mutates `costs[1..n]` in place (leaving `costs[0]` untouched, matching C++) and
/// invokes `on_high_cost(i)` whenever `diff_cost > 1e5_f32` (before clamping to
/// `max_cost`). Returns the number of times `on_high_cost` was invoked.
pub fn oper_result_path_clamp_costs(
    positions: &[[f32; 3]],
    costs: &mut [f32],
    min_cost_per_m: f32,
    mut on_high_cost: impl FnMut(usize),
) -> usize {
    let n = positions.len().min(costs.len());
    if n <= 1 {
        return 0;
    }
    let mut max_cost_per_m = min_cost_per_m * 20.0_f32;
    let max_limit = 3.6_f64 as f32;
    if max_cost_per_m > max_limit {
        max_cost_per_m = max_limit;
    }

    let mut last_pos =
        poseidon_core::math::Vector3::new(positions[0][0], positions[0][1], positions[0][2]);
    let mut last_src_cost = costs[0];
    let mut last_dst_cost = 0.0_f32;
    let mut high_count = 0_usize;

    for i in 1..n {
        let pos =
            poseidon_core::math::Vector3::new(positions[i][0], positions[i][1], positions[i][2]);
        let src_cost = costs[i];
        let dist = pos.distance(last_pos);

        let mut diff_cost = src_cost - last_src_cost;
        let min_cost = min_cost_per_m * dist;
        let max_cost = max_cost_per_m * dist;

        if diff_cost < min_cost {
            diff_cost = min_cost;
        } else if diff_cost > max_cost {
            if diff_cost > 1e5_f32 {
                on_high_cost(i);
                high_count += 1;
            }
            diff_cost = max_cost;
        }

        last_dst_cost += diff_cost;
        costs[i] = last_dst_cost;
        last_pos = pos;
        last_src_cost = src_cost;
    }
    high_count
}

/// Clamped `[x_min..=x_max] x [z_min..=z_max]` range returned by
/// [`oper_map_clamp_create_range`].
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperMapCellRange {
    pub x_min: i32,
    pub z_min: i32,
    pub x_max: i32,
    pub z_max: i32,
}

/// Intersects `[x_min..=x_max] x [z_min..=z_max]` with `[0, land_range) x [0, land_range)`
/// for `OperMap::CreateMap` in `engine/Poseidon/Game/OperMap.cpp`.
///
/// Returns `None` when the intersection is empty (including `land_range <= 0` or inverted
/// bounds `x_min > x_max` / `z_min > z_max`).
pub fn oper_map_clamp_create_range(
    x_min: i32,
    z_min: i32,
    x_max: i32,
    z_max: i32,
    land_range: i32,
) -> Option<OperMapCellRange> {
    if land_range <= 0 || x_min > x_max || z_min > z_max {
        return None;
    }
    let max_coord = land_range - 1;
    let cx_min = x_min.max(0);
    let cx_max = x_max.min(max_coord);
    let cz_min = z_min.max(0);
    let cz_max = z_max.min(max_coord);
    if cx_min > cx_max || cz_min > cz_max {
        return None;
    }
    Some(OperMapCellRange { x_min: cx_min, z_min: cz_min, x_max: cx_max, z_max: cz_max })
}

/// Matches `operator<(OperItem& a, OperItem& b)` in `engine/Poseidon/Game/OperMap.cpp`.
pub fn oper_item_less(a_cost: f32, a_heur: f32, b_cost: f32, b_heur: f32) -> bool {
    (a_cost + a_heur) < (b_cost + b_heur)
}

/// Matches `operator<=(OperItem& a, OperItem& b)` in `engine/Poseidon/Game/OperMap.cpp`.
pub fn oper_item_less_or_equal(a_cost: f32, a_heur: f32, b_cost: f32, b_heur: f32) -> bool {
    (a_cost + a_heur) <= (b_cost + b_heur)
}

/// Matches `const float maxWater = -0.5;` in `OperField::CreateField`
/// (`engine/Poseidon/Game/OperMapDoor.cpp`).
pub const OPER_FIELD_MAX_WATER: f32 = -0.5_f32;

/// Matches `OITNormal` in `engine/Poseidon/Game/OperMap.hpp`.
pub const OIT_NORMAL: i32 = 0;

/// Matches `OITWater` in `engine/Poseidon/Game/OperMap.hpp`.
pub const OIT_WATER: i32 = 4;

/// Matches the sample center `(xt, zt)` computation in `OperField::CreateField`
/// (`engine/Poseidon/Game/OperMapDoor.cpp`).
pub fn oper_field_sample_center(
    field_x: i32,
    field_z: i32,
    ix: i32,
    iz: i32,
    land_grid: f32,
    oper_item_grid: f32,
) -> [f32; 2] {
    let half = oper_item_grid * 0.5_f32;
    let xt = (field_x as f32) * land_grid + (ix as f32) * oper_item_grid + half;
    let zt = (field_z as f32) * land_grid + (iz as f32) * oper_item_grid + half;
    [xt, zt]
}

/// Matches the water classification check in `OperField::CreateField`
/// (`engine/Poseidon/Game/OperMapDoor.cpp`).
///
/// Returns `OIT_WATER` (`4`) if `yt < -0.5f`, else `OIT_NORMAL` (`0`).
pub fn oper_field_classify_water(yt: f32) -> i32 {
    if yt < OPER_FIELD_MAX_WATER {
        OIT_WATER
    } else {
        OIT_NORMAL
    }
}

/// Matches `EndsWithIgnoreCase(const char* value, const char* suffix)` in
/// `engine/Poseidon/Game/Mission/MissionTemplateCatalog.cpp` (ASCII case-insensitive).
pub fn ends_with_ignore_case(value: &[u8], suffix: &[u8]) -> bool {
    if value.len() < suffix.len() {
        return false;
    }
    value[value.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

/// Returns the prefix length produced by `StripSuffix(value, suffix)` in
/// `engine/Poseidon/Game/Mission/MissionTemplateCatalog.cpp`.
///
/// DIVERGENCE: C++ computes `value.GetLength() - (int)strlen(suffix)` which can become
/// negative if `suffix` is longer than `value`; Rust clamps to `0` via `saturating_sub`.
pub fn strip_suffix_len(value_len: usize, suffix_len: usize) -> usize {
    value_len.saturating_sub(suffix_len)
}

/// Matches `StripSuffix(RString value, const char* suffix)` in
/// `engine/Poseidon/Game/Mission/MissionTemplateCatalog.cpp`.
pub fn strip_suffix<'a>(value: &'a [u8], suffix: &[u8]) -> &'a [u8] {
    &value[..strip_suffix_len(value.len(), suffix.len())]
}

/// Matches `GetMissionTemplateRoot(bool multiplayer)` in
/// `engine/Poseidon/Game/Mission/MissionTemplateCatalog.cpp`.
pub fn get_mission_template_root(multiplayer: bool) -> &'static [u8] {
    if multiplayer {
        b"Templates"
    } else {
        b"SPTemplates"
    }
}

/// Byte-offset spans produced by [`describe_mission_file_spans`].
///
/// Offsets refer to the input slice after replacing `\` with `/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissionSelectionSpans {
    pub parent_dir: (usize, usize),
    pub mission_name: (usize, usize),
    pub world_name: (usize, usize),
}

/// Owned result of [`describe_mission_file`], mirroring `MissionPathLoader::Selection`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionSelection {
    pub mission_file_path: String,
    pub mission_parent_directory: String,
    pub mission_name: String,
    pub world_name: String,
}

/// Byte-level core of `MissionPathLoader::Loader::DescribeMissionFile` in
/// `engine/Poseidon/Game/Mission/MissionPathLoader.hpp`.
pub fn describe_mission_file_spans(path: &[u8]) -> Option<MissionSelectionSpans> {
    let mission_file_slash = path.iter().rposition(|&b| b == b'/' || b == b'\\')?;
    if !path[mission_file_slash + 1..].eq_ignore_ascii_case(b"mission.sqm") {
        return None;
    }
    let mission_directory = &path[..mission_file_slash];
    let mission_directory_slash = mission_directory.iter().rposition(|&b| b == b'/' || b == b'\\');
    let (folder_start, parent_dir) = match mission_directory_slash {
        Some(idx) => (idx + 1, (0, idx + 1)),
        None => (0, (0, 0)),
    };
    let folder = &mission_directory[folder_start..];
    let dot = folder.iter().rposition(|&b| b == b'.')?;
    if dot == 0 || dot + 1 >= folder.len() {
        return None;
    }
    Some(MissionSelectionSpans {
        parent_dir,
        mission_name: (folder_start, folder_start + dot),
        world_name: (folder_start + dot + 1, mission_file_slash),
    })
}

/// Matches `MissionPathLoader::Loader::DescribeMissionFile` in
/// `engine/Poseidon/Game/Mission/MissionPathLoader.hpp`.
pub fn describe_mission_file(path: &str) -> Option<MissionSelection> {
    let spans = describe_mission_file_spans(path.as_bytes())?;
    let normalized = path.replace('\\', "/");
    Some(MissionSelection {
        mission_parent_directory: normalized[spans.parent_dir.0..spans.parent_dir.1].to_owned(),
        mission_name: normalized[spans.mission_name.0..spans.mission_name.1].to_owned(),
        world_name: normalized[spans.world_name.0..spans.world_name.1].to_owned(),
        mission_file_path: normalized,
    })
}

/// Matches `GetMissionTemplateBasePath(bool multiplayer, RString templ, RString world)` in
/// `engine/Poseidon/Game/Mission/MissionTemplateCatalog.cpp`.
pub fn get_mission_template_base_path(multiplayer: bool, templ: &[u8], world: &[u8]) -> Vec<u8> {
    let root = get_mission_template_root(multiplayer);
    let mut out = Vec::with_capacity(root.len() + 1 + templ.len() + 1 + world.len());
    out.extend_from_slice(root);
    out.push(b'\\');
    out.extend_from_slice(templ);
    out.push(b'.');
    out.extend_from_slice(world);
    out
}

/// Matches `VoNChatChannelToChatChannel(int channel)` in `engine/Poseidon/Game/Chat.cpp`.
///
/// In C++, `channel` is cast to `VoNChatChannel` (underlying type `uint8_t`), so values
/// wrap modulo 256 before matching:
/// - `0` (`Direct`) -> `4` (`CCDirect`)
/// - `1` (`Vehicle`) -> `3` (`CCVehicle`)
/// - `2` (`Group`) -> `2` (`CCGroup`)
/// - `3` (`Side`) -> `1` (`CCSide`)
/// - `4` (`Global`) or other -> `0` (`CCGlobal`)
pub fn von_chat_channel_to_chat_channel(channel: i32) -> i32 {
    match channel as u8 {
        0 => 4,
        1 => 3,
        2 => 2,
        3 => 1,
        _ => 0,
    }
}

/// Matches the index update in `ChatList::BrowseUp()` (`engine/Poseidon/Game/Chat.cpp`).
pub fn chat_browse_up(offset: i32, size: i32) -> i32 {
    if offset < size.wrapping_sub(1) {
        offset.wrapping_add(1)
    } else {
        offset
    }
}

/// Matches the index update in `ChatList::BrowseDown()` (`engine/Poseidon/Game/Chat.cpp`).
pub fn chat_browse_down(offset: i32) -> i32 {
    if offset > 0 {
        offset.wrapping_sub(1)
    } else {
        offset
    }
}

/// Matches the direction-delta wrap in `ASOCostFunction::operator()`
/// (`engine/Poseidon/Game/OperMap.cpp`).
pub fn aso_turn_dir_delta(dir_from: i32, dir_to: i32) -> i32 {
    let mut dir_d = dir_to.wrapping_sub(dir_from);
    if dir_d >= 8 {
        dir_d -= 16;
    } else if dir_d < -8 {
        dir_d += 16;
    }
    dir_d
}

/// Matches the step-cost switch and turn-cost addition in `ASOCostFunction::operator()`
/// (`engine/Poseidon/Game/OperMap.cpp`).
pub fn aso_step_cost(
    dx: i32,
    dz: i32,
    c_from: f32,
    c_to: f32,
    c_mid1: f32,
    c_mid2: f32,
    turn_cost: f32,
) -> f32 {
    let mut result = crate::ai::ass_step_cost(dx, dz, c_from, c_to, c_mid1, c_mid2);
    if turn_cost != 0.0_f32 {
        result += turn_cost;
    }
    result
}

/// Matches the door / inside-house step cost in `ASOCostFunction::operator()`
/// (`engine/Poseidon/Game/OperMap.cpp`).
///
/// In C++, `Square(xt - xf) + Square(zt - zf)` is `int`, promoted to `double` for
/// `sqrt(...)`, so the trailing products are evaluated in `f64` before narrowing to `f32`.
pub fn aso_door_step_cost(dx: i32, dz: i32, coef: f32, oper_item_grid: f32, min_cost: f32) -> f32 {
    let dist2 = dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz));
    let dist = (dist2 as f64).sqrt();
    let base = coef * oper_item_grid;
    ((f64::from(base) * dist) * f64::from(min_cost)) as f32
}

/// Even-indexed entries of `directions20` in `engine/Poseidon/AI/AIUnit.cpp`,
/// used by `ASOIterator::operator ASOField()` (`direction_delta[2 * _index]`).
const ASO_DIRECTIONS_8: [(i32, i32, i32); 8] = [
    (0, -1, 0),
    (-1, -1, 2),
    (-1, 0, 4),
    (-1, 1, 6),
    (0, 1, 8),
    (1, 1, 10),
    (1, 0, 12),
    (1, -1, 14),
];

/// Flat door entry for [`AsoIteratorState`], with `house_id` as an opaque integer
/// (`0` represents a null `Object*` pointer).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AsoDoor {
    pub house_id: u64,
    pub x: i32,
    pub z: i32,
}

/// Current neighbor field produced by [`AsoIteratorState::current`].
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AsoIterField {
    pub x: i32,
    pub z: i32,
    pub dir: i32,
    pub is_door: bool,
}

/// Stateful port of `ASOIterator` in `engine/Poseidon/Game/OperMap.cpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AsoIteratorState {
    pub x: i32,
    pub z: i32,
    pub index: i32,
    pub door_from: i32,
    pub door_to: i32,
    pub has_map: bool,
}

impl AsoIteratorState {
    /// Matches `ASOIterator::ASOIterator(const ASOField& field, void* context)`.
    pub fn new(x: i32, z: i32, doors: &[AsoDoor], has_map: bool) -> Self {
        let mut state =
            Self { x, z, index: if has_map { -1 } else { 0 }, door_from: 0, door_to: -1, has_map };
        if has_map {
            state.advance(doors);
        }
        state
    }

    /// Matches `ASOIterator::operator bool() const`.
    pub fn is_valid(&self) -> bool {
        self.index < 8
    }

    /// Matches `ASOIterator::operator++()`.
    pub fn advance(&mut self, doors: &[AsoDoor]) {
        if self.index >= 0 {
            self.index += 1;
            return;
        }
        if !self.has_map {
            self.index = 0;
            return;
        }
        let len = doors.len() as i32;
        while self.door_from >= 0 && self.door_from < len {
            let door_from = doors[self.door_from as usize];
            if door_from.house_id == 0 || door_from.x != self.x || door_from.z != self.z {
                self.door_from += 1;
                continue;
            }
            loop {
                self.door_to += 1;
                if self.door_to >= len {
                    break;
                }
                if self.door_to == self.door_from {
                    continue;
                }
                let door_to = doors[self.door_to as usize];
                if door_to.house_id == door_from.house_id {
                    return;
                }
            }
            self.door_from += 1;
            self.door_to = -1;
        }
        self.index = 0;
    }

    /// Matches `ASOIterator::operator ASOField()`.
    pub fn current(&self, doors: &[AsoDoor]) -> AsoIterField {
        if self.index >= 0 {
            if let Some(&(dx, dz, dir)) = ASO_DIRECTIONS_8.get(self.index as usize) {
                return AsoIterField {
                    x: self.x.wrapping_add(dx),
                    z: self.z.wrapping_add(dz),
                    dir,
                    is_door: false,
                };
            }
            return AsoIterField { x: 0, z: 0, dir: 0, is_door: false };
        }
        if self.door_to >= 0 {
            if let Some(door_to) = doors.get(self.door_to as usize) {
                return AsoIterField { x: door_to.x, z: door_to.z, dir: 0xee, is_door: true };
            }
        }
        AsoIterField { x: 0, z: 0, dir: 0, is_door: false }
    }
}

/// Matches `OperMap::GetCost(int xf, int zf, int dir, ...)` in
/// `engine/Poseidon/Game/OperMap.cpp` for all 20 directions (`0..=19`).
///
/// Constants and `0.5 * (...)` `f64` promotion match C++ verbatim.
/// Returns `0.0` when `dir` is outside `0..=19`.
pub fn oper_map_get_cost(
    xf: i32,
    zf: i32,
    dir: i32,
    mut field_cost: impl FnMut(i32, i32) -> f32,
) -> f32 {
    const H_SQRT5: f32 = 2.236_067_977_5_f64 as f32;
    const H_SQRT5_4: f32 = (0.25_f64 * H_SQRT5 as f64) as f32;
    const H_SQRT2_2: f32 = (0.5_f64 * H_SQRT2 as f64) as f32;

    match dir {
        0 => (0.5_f64 * f64::from(field_cost(xf, zf) + field_cost(xf, zf.wrapping_sub(1)))) as f32,
        1 => {
            H_SQRT5_4
                * (((field_cost(xf, zf) + field_cost(xf, zf.wrapping_sub(1)))
                    + field_cost(xf.wrapping_sub(1), zf.wrapping_sub(1)))
                    + field_cost(xf.wrapping_sub(1), zf.wrapping_sub(2)))
        }
        2 => H_SQRT2_2 * (field_cost(xf, zf) + field_cost(xf.wrapping_sub(1), zf.wrapping_sub(1))),
        3 => {
            H_SQRT5_4
                * (((field_cost(xf, zf) + field_cost(xf.wrapping_sub(1), zf))
                    + field_cost(xf.wrapping_sub(1), zf.wrapping_sub(1)))
                    + field_cost(xf.wrapping_sub(2), zf.wrapping_sub(1)))
        }
        4 => (0.5_f64 * f64::from(field_cost(xf, zf) + field_cost(xf.wrapping_sub(1), zf))) as f32,
        5 => {
            H_SQRT5_4
                * (((field_cost(xf, zf) + field_cost(xf.wrapping_sub(1), zf))
                    + field_cost(xf.wrapping_sub(1), zf.wrapping_add(1)))
                    + field_cost(xf.wrapping_sub(2), zf.wrapping_add(1)))
        }
        6 => H_SQRT2_2 * (field_cost(xf, zf) + field_cost(xf.wrapping_sub(1), zf.wrapping_add(1))),
        7 => {
            H_SQRT5_4
                * (((field_cost(xf, zf) + field_cost(xf, zf.wrapping_add(1)))
                    + field_cost(xf.wrapping_sub(1), zf.wrapping_add(1)))
                    + field_cost(xf.wrapping_sub(1), zf.wrapping_add(2)))
        }
        8 => (0.5_f64 * f64::from(field_cost(xf, zf) + field_cost(xf, zf.wrapping_add(1)))) as f32,
        9 => {
            H_SQRT5_4
                * (((field_cost(xf, zf) + field_cost(xf, zf.wrapping_add(1)))
                    + field_cost(xf.wrapping_add(1), zf.wrapping_add(1)))
                    + field_cost(xf.wrapping_add(1), zf.wrapping_add(2)))
        }
        10 => H_SQRT2_2 * (field_cost(xf, zf) + field_cost(xf.wrapping_add(1), zf.wrapping_add(1))),
        11 => {
            H_SQRT5_4
                * (((field_cost(xf, zf) + field_cost(xf.wrapping_add(1), zf))
                    + field_cost(xf.wrapping_add(1), zf.wrapping_add(1)))
                    + field_cost(xf.wrapping_add(2), zf.wrapping_add(1)))
        }
        12 => (0.5_f64 * f64::from(field_cost(xf, zf) + field_cost(xf.wrapping_add(1), zf))) as f32,
        13 => {
            H_SQRT5_4
                * (((field_cost(xf, zf) + field_cost(xf.wrapping_add(1), zf))
                    + field_cost(xf.wrapping_add(1), zf.wrapping_sub(1)))
                    + field_cost(xf.wrapping_add(2), zf.wrapping_sub(1)))
        }
        14 => H_SQRT2_2 * (field_cost(xf, zf) + field_cost(xf.wrapping_add(1), zf.wrapping_sub(1))),
        15 => {
            H_SQRT5_4
                * (((field_cost(xf, zf) + field_cost(xf, zf.wrapping_sub(1)))
                    + field_cost(xf.wrapping_add(1), zf.wrapping_sub(1)))
                    + field_cost(xf.wrapping_add(1), zf.wrapping_sub(2)))
        }
        16 => {
            (0.5_f64 * f64::from(field_cost(xf, zf) + field_cost(xf, zf.wrapping_sub(2)))
                + f64::from(field_cost(xf, zf.wrapping_sub(1)))) as f32
        }
        17 => {
            (0.5_f64 * f64::from(field_cost(xf, zf) + field_cost(xf.wrapping_sub(2), zf))
                + f64::from(field_cost(xf.wrapping_sub(1), zf))) as f32
        }
        18 => {
            (0.5_f64 * f64::from(field_cost(xf, zf) + field_cost(xf, zf.wrapping_add(2)))
                + f64::from(field_cost(xf, zf.wrapping_add(1)))) as f32
        }
        19 => {
            (0.5_f64 * f64::from(field_cost(xf, zf) + field_cost(xf.wrapping_add(2), zf))
                + f64::from(field_cost(xf.wrapping_add(1), zf))) as f32
        }
        _ => 0.0_f32,
    }
}

/// Matches `OperMap::IsIntersection(int xs, int zs, int xe, int ze, float& cost, float& costPerItem, ...)`
/// in `engine/Poseidon/Game/OperMap.cpp`.
///
/// Returns `(intersected, cost, cost_per_item)`. On early `intersected == true` return,
/// `cost` holds the partial accumulated cost and `cost_per_item` is `0.0` (callers in C++
/// leave `costPerItem` untouched when returning `true`).
pub fn oper_map_is_intersection(
    mut xs: i32,
    mut zs: i32,
    xe: i32,
    ze: i32,
    get_unaccessible: f32,
    mut field_cost: impl FnMut(i32, i32) -> f32,
) -> (bool, f32, f32) {
    if xs == xe && zs == ze {
        return (false, 0.0_f32, 1.0_f32);
    }
    let mut dx = xe.wrapping_sub(xs) as f32;
    let mut dz = ze.wrapping_sub(zs) as f32;
    let incz = if zs < ze { 1_i32 } else { -1_i32 };
    let incx = if xs < xe { 1_i32 } else { -1_i32 };
    let mut cost = 0.0_f32;

    if dx.abs() < dz.abs() {
        let invabsdz = (1.0_f64 / f64::from(dz.abs())) as f32;
        dx *= invabsdz;
        let invdx = if dx != 0.0_f32 { (1.0_f64 / f64::from(dx)) as f32 } else { 1e10_f64 as f32 };
        let coef = (1.0_f32 + dx * dx).sqrt();
        let mut x = (f64::from(xs) + 0.5_f64) as f32;
        let mut z = zs;
        while z != ze.wrapping_add(incz) {
            x = (f64::from(x) + 0.5_f64 * f64::from(dx)) as f32;
            if to_int_floor(x) != xs {
                let cost1 = field_cost(xs, z);
                let cost2 = field_cost(xs.wrapping_add(incx), z);
                let a = if dx > 0.0_f32 {
                    (x - xs.wrapping_add(1) as f32) * invdx
                } else {
                    (x - xs as f32) * invdx
                };
                if a < 0.99_f32 && cost1 >= get_unaccessible {
                    return (true, cost, 0.0_f32);
                }
                if a > 0.01_f32 && cost2 >= get_unaccessible {
                    return (true, cost, 0.0_f32);
                }
                if z != zs {
                    cost = (f64::from(cost)
                        + (f64::from(a * cost2) + (1.0_f64 - f64::from(a)) * f64::from(cost1)))
                        as f32;
                }
                xs = xs.wrapping_add(incx);
            } else {
                let cost1 = field_cost(xs, z);
                if cost1 >= get_unaccessible {
                    return (true, cost, 0.0_f32);
                }
                if z != zs {
                    cost += cost1;
                }
            }
            x = (f64::from(x) + 0.5_f64 * f64::from(dx)) as f32;
            z = z.wrapping_add(incz);
        }
        let cost_per_item = cost * invabsdz;
        cost *= coef;
        (false, cost, cost_per_item)
    } else {
        let invabsdx = (1.0_f64 / f64::from(dx.abs())) as f32;
        dz *= invabsdx;
        let invdz = if dz != 0.0_f32 { (1.0_f64 / f64::from(dz)) as f32 } else { 1e10_f64 as f32 };
        let coef = (1.0_f32 + dz * dz).sqrt();
        let mut z = (f64::from(zs) + 0.5_f64) as f32;
        let mut x = xs;
        while x != xe.wrapping_add(incx) {
            z = (f64::from(z) + 0.5_f64 * f64::from(dz)) as f32;
            if to_int_floor(z) != zs {
                let cost1 = field_cost(x, zs);
                let cost2 = field_cost(x, zs.wrapping_add(incz));
                let a = if dz > 0.0_f32 {
                    (z - zs.wrapping_add(1) as f32) * invdz
                } else {
                    (z - zs as f32) * invdz
                };
                if a < 0.99_f32 && cost1 >= get_unaccessible {
                    return (true, cost, 0.0_f32);
                }
                if a > 0.01_f32 && cost2 >= get_unaccessible {
                    return (true, cost, 0.0_f32);
                }
                if x != xs {
                    cost = (f64::from(cost)
                        + (f64::from(a * cost2) + (1.0_f64 - f64::from(a)) * f64::from(cost1)))
                        as f32;
                }
                zs = zs.wrapping_add(incz);
            } else {
                let cost1 = field_cost(x, zs);
                if cost1 >= get_unaccessible {
                    return (true, cost, 0.0_f32);
                }
                if x != xs {
                    cost += cost1;
                }
            }
            z = (f64::from(z) + 0.5_f64 * f64::from(dz)) as f32;
            x = x.wrapping_add(incx);
        }
        let cost_per_item = cost * invabsdx;
        cost *= coef;
        (false, cost, cost_per_item)
    }
}

/// Cell decomposition `(x0, z0)` (land cell) and `(x1, z1)` (sub-cell) for
/// `OperMap::GetFieldCost` in `engine/Poseidon/Game/OperMap.cpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperMapFieldCell {
    pub x0: i32,
    pub z0: i32,
    pub x1: i32,
    pub z1: i32,
}

/// Matches the bounds check and `OperItemRange` cell decomposition in
/// `OperMap::GetFieldCost` (`engine/Poseidon/Game/OperMap.cpp`).
///
/// Returns `None` when `oper_item_range <= 0`, when `x`/`z` is negative, or when
/// `x >= oper_item_range * land_range` or `z >= oper_item_range * land_range`.
/// Uses `wrapping_mul` for the upper bound to match 32-bit C++ `int` multiplication.
pub fn oper_map_field_cell(
    x: i32,
    z: i32,
    oper_item_range: i32,
    land_range: i32,
) -> Option<OperMapFieldCell> {
    if oper_item_range <= 0 {
        return None;
    }
    let limit = oper_item_range.wrapping_mul(land_range);
    if x < 0 || x >= limit || z < 0 || z >= limit {
        return None;
    }
    let x0 = x / oper_item_range;
    let z0 = z / oper_item_range;
    let x1 = x - x0 * oper_item_range;
    let z1 = z - z0 * oper_item_range;
    Some(OperMapFieldCell { x0, z0, x1, z1 })
}

/// Matches the initial `nMax` calculation and `< 160` guard in
/// `OperMap::FindNearestEmpty` (`engine/Poseidon/Game/OperMap.cpp`).
///
/// Returns `None` when `n_max >= 160`.
pub fn oper_map_find_nearest_empty_nmax(
    x: i32,
    z: i32,
    xbase: i32,
    zbase: i32,
    xsize: i32,
    zsize: i32,
) -> Option<i32> {
    let xrest = x.wrapping_sub(xbase);
    let zrest = z.wrapping_sub(zbase);
    let mut n_max = xrest;
    if zrest > n_max {
        n_max = zrest;
    }
    let tx = xsize.wrapping_sub(1).wrapping_sub(xrest);
    if tx > n_max {
        n_max = tx;
    }
    let tz = zsize.wrapping_sub(1).wrapping_sub(zrest);
    if tz > n_max {
        n_max = tz;
    }
    if n_max >= 160 {
        return None;
    }
    Some(n_max)
}

/// Matches the soldier house-distance `nMax` clamp in `OperMap::FindNearestEmpty`
/// (`engine/Poseidon/Game/OperMap.cpp`).
///
/// In C++, `1e9` is a `double` literal, so `nearestDist2` is promoted to `f64` for
/// the comparison. `sqrt(nearestDist2) * H_SQRT2` is evaluated in `f32`.
pub fn oper_map_clamp_nmax_for_house_dist(
    n_max: i32,
    nearest_dist2: f32,
    inv_oper_item_grid: f32,
) -> i32 {
    if f64::from(nearest_dist2) < 1e9_f64 {
        let max_dist = nearest_dist2.sqrt() * H_SQRT2;
        let max_dist_grid = poseidon_core::math::round_up(max_dist * inv_oper_item_grid);
        if max_dist_grid < n_max {
            max_dist_grid
        } else {
            n_max
        }
    } else {
        n_max
    }
}

/// Bounding box and minimum-Z corner index computed by `OperField::Rasterize`
/// (`engine/Poseidon/Game/OperMapDoor.cpp` lines 481-521).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OperFieldRasterizeBounds {
    pub x_min: f32,
    pub x_max: f32,
    pub z_min: f32,
    pub z_max: f32,
    pub jz_min: i32,
}

/// Matches the corner bounding-box scan and tile-overlap rejection in
/// `OperField::Rasterize` (`engine/Poseidon/Game/OperMapDoor.cpp` lines 481-521).
///
/// Preserves the exact `<` / `else if >` branch order, `jz_min` tie-breaking (strict `<`,
/// so the first corner achieving minimum Z wins), and the four overlap rejection
/// comparisons (including NaN pass-through behavior).
pub fn oper_field_rasterize_bounds(
    corners_xz: [[f32; 2]; 4],
    field_x: i32,
    field_z: i32,
    oper_item_range: i32,
) -> Option<OperFieldRasterizeBounds> {
    let mut x_min = corners_xz[0][0];
    let mut x_max = corners_xz[0][0];
    let mut jz_min = 0_i32;
    let mut z_min = corners_xz[0][1];
    let mut z_max = corners_xz[0][1];
    for (j, corner) in corners_xz.iter().enumerate().skip(1) {
        if corner[0] < x_min {
            x_min = corner[0];
        } else if corner[0] > x_max {
            x_max = corner[0];
        }
        if corner[1] < z_min {
            z_min = corner[1];
            jz_min = j as i32;
        } else if corner[1] > z_max {
            z_max = corner[1];
        }
    }
    if x_min >= field_x.wrapping_add(1).wrapping_mul(oper_item_range) as f32 {
        return None;
    }
    if x_max < field_x.wrapping_mul(oper_item_range) as f32 {
        return None;
    }
    if z_min >= field_z.wrapping_add(1).wrapping_mul(oper_item_range) as f32 {
        return None;
    }
    if z_max < field_z.wrapping_mul(oper_item_range) as f32 {
        return None;
    }
    Some(OperFieldRasterizeBounds { x_min, x_max, z_min, z_max, jz_min })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_cpp_mathdefs() {
        assert_eq!(H_PI.to_bits(), 0x4049_0fdb);
        assert_eq!(H_SQRT2.to_bits(), 0x3fb5_04f3);
    }

    #[test]
    fn oper_heuristic_cases() {
        assert_eq!(oper_heuristic(0.0, 0.0), 0.0);
        assert_eq!(oper_heuristic(3.0, 0.0), 3.0);
        assert_eq!(oper_heuristic(-3.0, 0.0), 3.0);
        assert_eq!(oper_heuristic(0.0, -4.5), 4.5);
        assert_eq!(oper_heuristic(2.0, 2.0), (f64::from(H_SQRT2) * 2.0_f64) as f32);
        assert_eq!(oper_heuristic(5.0, 2.0), oper_heuristic(-2.0, 5.0));
        assert_eq!(
            oper_heuristic(1.0, 4.0).to_bits(),
            ((3.0_f64 + (f64::from(H_SQRT2) * 0.5_f64) * 2.0_f64) as f32).to_bits()
        );
    }

    #[test]
    fn calc_direction_quadrants_and_wrap() {
        // (0, 0, -1): atan2(0, -1) = pi -> angle = 2*pi -> 16 (kept as 16, not wrapped).
        assert_eq!(calc_direction([0.0, 0.0, -1.0]), 16);
        // (0, 0, +1): atan2(0, 1) = 0 -> angle = pi -> 8.
        assert_eq!(calc_direction([0.0, 0.0, 1.0]), 8);
        // (+1, 0, 0): atan2(1, 0) = pi/2 -> 12.
        assert_eq!(calc_direction([1.0, 0.0, 0.0]), 12);
        // (-1, 0, 0): atan2(-1, 0) = -pi/2 -> 4.
        assert_eq!(calc_direction([-1.0, 0.0, 0.0]), 4);
        // (-0.0, 0, -1): atan2(-0.0, -1) = -pi -> 0.
        assert_eq!(calc_direction([-0.0, 0.0, -1.0]), 0);
        // Diagonal (1, 0, 1): atan2(1, 1) = pi/4 -> 10.
        assert_eq!(calc_direction([1.0, 0.0, 1.0]), 10);
        // Y component is ignored.
        assert_eq!(calc_direction([1.0, 999.0, 1.0]), 10);
    }

    #[test]
    fn aso_heuristic_cases() {
        // Same coordinates return 0 regardless of dir.
        assert_eq!(aso_heuristic(5, 7, 3, 5, 7, 2.0, 1.5), 0.0);
        assert_eq!(aso_heuristic(5, 7, 0xee, 5, 7, 2.0, 1.5), 0.0);
        // No direction penalty when dir == 0xee.
        let h_no_dir = aso_heuristic(0, 0, 0xee, 3, 4, 1.0, 10.0);
        let expected_base = 1.0_f32 * (1.0_f32 + (0.5_f32 * H_SQRT2) * 6.0_f32);
        assert_eq!(h_no_dir.to_bits(), expected_base.to_bits());
        // With direction aligned to (3, 0, 4).
        let target_dir = calc_direction([3.0, 0.0, 4.0]);
        assert_eq!(aso_heuristic(0, 0, target_dir, 3, 4, 1.0, 10.0).to_bits(), h_no_dir.to_bits());
        // With direction off by 2 steps (including wrap around 0/16).
        let h_turn = aso_heuristic(0, 0, 0, 0, 4, 1.0, 2.5);
        // calc_direction(0, 0, 4) = 8; dirD = 8 - 0 = 8 -> wrapped to -8 -> abs = 8.
        let expected_turn = 4.0_f32 + 2.5_f32 * 8.0_f32;
        assert_eq!(h_turn.to_bits(), expected_turn.to_bits());
    }

    #[test]
    fn title_effect_timed_phases() {
        let mut eff = TitleEffectTimed::new();
        assert!(eff.is_terminated());
        eff.set_times(2.0, 3.0, 1.0);
        assert!(!eff.is_terminated());
        assert_eq!(eff.alpha, 0.0);

        // Fade in halfway.
        eff.simulate(1.0);
        assert_eq!(eff.alpha, 0.5);
        // Finish fade in.
        eff.simulate(1.0);
        assert_eq!(eff.alpha, 1.0);
        // Prolong while fade-out hasn't started updates time_to_live.
        eff.prolong(5.0);
        assert_eq!(eff.time_to_live, 5.0);
        // Prolong with shorter time is ignored.
        eff.prolong(2.0);
        assert_eq!(eff.time_to_live, 5.0);
        // Terminate clears time_to_live.
        eff.terminate();
        assert_eq!(eff.time_to_live, 0.0);
        // Enter fade out.
        eff.simulate(0.5);
        assert_eq!(eff.alpha, 0.5);
        // Prolong during fade out clamps alpha >= 0.2 and rescales fade_out_total.
        eff.simulate(0.45);
        assert!(eff.alpha < 0.2);
        eff.prolong(2.0);
        assert_eq!(eff.alpha, 0.2);
        assert_eq!(eff.fade_out_time, 2.0);
        assert_eq!(eff.fade_out_total, 2.0_f32 / 0.2_f32);
        // Drain fade out to termination.
        eff.simulate(2.0);
        assert!(eff.is_terminated());
        assert_eq!(eff.alpha, 0.0);
    }

    #[test]
    fn subtitle_shadow_offset_cases() {
        assert_eq!(subtitle_shadow_offset(1920, 1080), [0.002_f32 * 1080.0 / 1920.0, 0.002_f32]);
        assert_eq!(subtitle_shadow_offset(0, 1080), [0.002_f32, 0.002_f32]);
        assert_eq!(subtitle_shadow_offset(-640, 480), [0.002_f32, 0.002_f32]);
    }

    #[test]
    fn split_title_lines_cases() {
        assert!(split_title_lines(b"").is_empty());
        assert_eq!(split_title_lines(b"hello"), vec![(0, 5)]);
        assert_eq!(split_title_lines(b"a\\nb"), vec![(0, 1), (3, 4)]);
        // Raw 0x0A is kept intact.
        assert_eq!(split_title_lines(b"a\nb\\nc"), vec![(0, 3), (5, 6)]);
        // Leading, trailing, and consecutive markers.
        assert_eq!(split_title_lines(b"\\n\\n"), vec![(0, 0), (2, 2), (4, 4)]);
        // Single trailing backslash.
        assert_eq!(split_title_lines(b"abc\\"), vec![(0, 4)]);
    }

    #[test]
    fn endings_from_sensor_flags_cases() {
        assert_eq!(endings_from_sensor_flags(false, [false; 6]), 0);
        assert_eq!(endings_from_sensor_flags(true, [false; 6]), 0);
        assert_eq!(endings_from_sensor_flags(false, [true; 6]), 0b0011_1111);
        assert_eq!(
            endings_from_sensor_flags(true, [true, false, true, false, false, true]),
            0b0010_0101
        );
    }

    #[test]
    fn oper_find_door_cases() {
        let empty: [OperDoor; 0] = [];
        assert_eq!(find_door(&empty, 1, 2), None);
        assert_eq!(find_door_house(&empty, 1, 2, 0), None);
        assert_eq!(find_door_pair(&empty, 1, 2, 3, 4), None);

        let doors = [
            OperDoor { x: 1, z: 2, house_id: 0, exit: 10 },
            OperDoor { x: 1, z: 2, house_id: 100, exit: 1 },
            OperDoor { x: 3, z: 4, house_id: 200, exit: 2 },
            OperDoor { x: 3, z: 4, house_id: 100, exit: 3 },
            OperDoor { x: 5, z: 6, house_id: 200, exit: 4 },
        ];
        // FindDoor(x, z) skips house_id == 0.
        assert_eq!(find_door(&doors, 1, 2), Some(1));
        assert_eq!(find_door(&doors, 9, 9), None);

        // FindDoor(x, z, house) matches house_id == 0 verbatim.
        assert_eq!(find_door_house(&doors, 1, 2, 0), Some(0));
        assert_eq!(find_door_house(&doors, 3, 4, 100), Some(3));
        assert_eq!(find_door_house(&doors, 3, 4, 999), None);

        // FindDoor pair finds matching same-house start/end doors.
        assert_eq!(find_door_pair(&doors, 1, 2, 3, 4), Some((1, 3)));
        assert_eq!(find_door_pair(&doors, 3, 4, 5, 6), Some((2, 4)));
        assert_eq!(find_door_pair(&doors, 1, 2, 5, 6), None);
        // Zero-house doors never start a teleport pair.
        let only_zero = [
            OperDoor { x: 0, z: 0, house_id: 0, exit: 1 },
            OperDoor { x: 1, z: 1, house_id: 0, exit: 2 },
        ];
        assert_eq!(find_door_pair(&only_zero, 0, 0, 1, 1), None);
    }

    #[test]
    fn collapse_same_house_steps_cases() {
        let mut empty: [OperPathStep; 0] = [];
        assert_eq!(collapse_same_house_steps(&mut empty), 0);

        let mut single = [OperPathStep { house_id: 10, from: 3 }];
        assert_eq!(collapse_same_house_steps(&mut single), 1);
        assert_eq!(single, [OperPathStep { house_id: 10, from: 3 }]);

        // Triple consecutive same-house run keeps first `from` and trailing index.
        let mut triple = [
            OperPathStep { house_id: 0, from: 0 },
            OperPathStep { house_id: 42, from: 1 },
            OperPathStep { house_id: 42, from: 2 },
            OperPathStep { house_id: 42, from: 3 },
            OperPathStep { house_id: 0, from: 4 },
            OperPathStep { house_id: 0, from: 5 },
            OperPathStep { house_id: 7, from: 6 },
            OperPathStep { house_id: 42, from: 7 },
        ];
        let mut kept = [0_usize; 8];
        let new_len = collapse_same_house_steps_indexed(&mut triple, &mut kept);
        assert_eq!(new_len, 6);
        assert_eq!(
            &triple[..new_len],
            &[
                OperPathStep { house_id: 0, from: 0 },
                OperPathStep { house_id: 42, from: 1 },
                OperPathStep { house_id: 0, from: 4 },
                OperPathStep { house_id: 0, from: 5 },
                OperPathStep { house_id: 7, from: 6 },
                OperPathStep { house_id: 42, from: 7 },
            ]
        );
        assert_eq!(&kept[..new_len], &[0, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn mission_template_catalog_cases() {
        assert!(ends_with_ignore_case(b"", b""));
        assert!(ends_with_ignore_case(b"coop.eden.PBO", b".Eden.pbo"));
        assert!(!ends_with_ignore_case(b"a.pbo", b"longer.pbo"));
        assert!(!ends_with_ignore_case(b"coop.eden.pbo", b".malden.pbo"));
        assert!(ends_with_ignore_case(b"abc", b""));

        assert_eq!(strip_suffix(b"coop.eden.pbo", b".eden.pbo"), b"coop");
        assert_eq!(strip_suffix(b"short", b"much_longer_suffix"), b"");
        assert_eq!(strip_suffix(b"", b""), b"");
        assert_eq!(strip_suffix(b"abc", b""), b"abc");
        assert_eq!(strip_suffix(b"abc", b"xyz"), b"");

        assert_eq!(get_mission_template_root(true), b"Templates");
        assert_eq!(get_mission_template_root(false), b"SPTemplates");
        assert_eq!(get_mission_template_base_path(true, b"coop", b"eden"), b"Templates\\coop.eden");
        assert_eq!(get_mission_template_base_path(false, b"", b"abel"), b"SPTemplates\\.abel");
    }

    #[test]
    fn describe_mission_file_cases() {
        // Basic forward slash and backslash normalization.
        assert_eq!(
            describe_mission_file("C:\\Missions\\MyMission.Eden\\mission.sqm"),
            Some(MissionSelection {
                mission_file_path: "C:/Missions/MyMission.Eden/mission.sqm".to_owned(),
                mission_parent_directory: "C:/Missions/".to_owned(),
                mission_name: "MyMission".to_owned(),
                world_name: "Eden".to_owned(),
            })
        );
        // Mixed-case filename.
        assert_eq!(
            describe_mission_file("/tmp/demo.noe/MiSsIoN.sQm"),
            Some(MissionSelection {
                mission_file_path: "/tmp/demo.noe/MiSsIoN.sQm".to_owned(),
                mission_parent_directory: "/tmp/".to_owned(),
                mission_name: "demo".to_owned(),
                world_name: "noe".to_owned(),
            })
        );
        // No parent directory slash.
        assert_eq!(
            describe_mission_file("coop.malden\\MISSION.SQM"),
            Some(MissionSelection {
                mission_file_path: "coop.malden/MISSION.SQM".to_owned(),
                mission_parent_directory: String::new(),
                mission_name: "coop".to_owned(),
                world_name: "malden".to_owned(),
            })
        );
        // Multi-dot folder name splits at last dot.
        assert_eq!(
            describe_mission_file("a/b.v1.2.abel/mission.sqm"),
            Some(MissionSelection {
                mission_file_path: "a/b.v1.2.abel/mission.sqm".to_owned(),
                mission_parent_directory: "a/".to_owned(),
                mission_name: "b.v1.2".to_owned(),
                world_name: "abel".to_owned(),
            })
        );
        // Invalid cases.
        assert_eq!(describe_mission_file(""), None);
        assert_eq!(describe_mission_file("mission.sqm"), None);
        assert_eq!(describe_mission_file("folder.eden/other.sqm"), None);
        assert_eq!(describe_mission_file("dir/nodot/mission.sqm"), None);
        assert_eq!(describe_mission_file("dir/.eden/mission.sqm"), None);
        assert_eq!(describe_mission_file("dir/name./mission.sqm"), None);
        assert_eq!(describe_mission_file("dir/./mission.sqm"), None);
        assert_eq!(describe_mission_file("/mission.sqm"), None);
    }

    #[test]
    fn chat_helpers_cases() {
        assert_eq!(von_chat_channel_to_chat_channel(0), 4);
        assert_eq!(von_chat_channel_to_chat_channel(1), 3);
        assert_eq!(von_chat_channel_to_chat_channel(2), 2);
        assert_eq!(von_chat_channel_to_chat_channel(3), 1);
        assert_eq!(von_chat_channel_to_chat_channel(4), 0);
        assert_eq!(von_chat_channel_to_chat_channel(5), 0);
        assert_eq!(von_chat_channel_to_chat_channel(-1), 0);
        // uint8_t wraparound: 256 -> 0 (Direct -> CCDirect)
        assert_eq!(von_chat_channel_to_chat_channel(256), 4);
        assert_eq!(von_chat_channel_to_chat_channel(259), 1);

        assert_eq!(chat_browse_up(-1, 0), -1);
        assert_eq!(chat_browse_up(-1, 1), 0);
        assert_eq!(chat_browse_up(0, 1), 0);
        assert_eq!(chat_browse_up(0, 5), 1);
        assert_eq!(chat_browse_up(3, 5), 4);
        assert_eq!(chat_browse_up(4, 5), 4);
        assert_eq!(chat_browse_up(10, 5), 10);

        assert_eq!(chat_browse_down(-1), -1);
        assert_eq!(chat_browse_down(0), 0);
        assert_eq!(chat_browse_down(1), 0);
        assert_eq!(chat_browse_down(4), 3);
        assert_eq!(chat_browse_down(i32::MIN), i32::MIN);
    }

    #[test]
    fn aso_cost_function_helpers_cases() {
        assert_eq!(aso_turn_dir_delta(0, 0), 0);
        assert_eq!(aso_turn_dir_delta(0, 7), 7);
        assert_eq!(aso_turn_dir_delta(0, 8), -8);
        assert_eq!(aso_turn_dir_delta(0, 15), -1);
        assert_eq!(aso_turn_dir_delta(15, 0), 1);
        assert_eq!(aso_turn_dir_delta(10, 1), 7);
        assert_eq!(aso_turn_dir_delta(9, 0), 7);
        assert_eq!(aso_turn_dir_delta(8, 0), -8);

        let (cf, ct, m1, m2) = (1.25_f32, 2.5_f32, 3.75_f32, 5.125_f32);
        let base = crate::ai::ass_step_cost(1, 0, cf, ct, m1, m2);
        assert_eq!(aso_step_cost(1, 0, cf, ct, m1, m2, 0.0).to_bits(), base.to_bits());
        assert_eq!(aso_step_cost(1, 0, cf, ct, m1, m2, 2.25).to_bits(), (base + 2.25).to_bits());
        // Preserve -0.0 when turn_cost == 0.0.
        assert_eq!(aso_step_cost(1, 0, -0.0, -0.0, 0.0, 0.0, 0.0).to_bits(), (-0.0_f32).to_bits());

        let d0 = aso_door_step_cost(0, 0, 1.5, 3.125, 0.25);
        assert_eq!(d0.to_bits(), 0.0_f32.to_bits());
        let d34 = aso_door_step_cost(3, 4, 1.0, 3.125, 0.25);
        let expected_34 = ((f64::from(1.0_f32 * 3.125_f32) * 5.0_f64) * f64::from(0.25_f32)) as f32;
        assert_eq!(d34.to_bits(), expected_34.to_bits());
        let d11 = aso_door_step_cost(-1, 1, 2.5, 3.125, 0.4);
        let expected_11 =
            ((f64::from(2.5_f32 * 3.125_f32) * 2.0_f64.sqrt()) * f64::from(0.4_f32)) as f32;
        assert_eq!(d11.to_bits(), expected_11.to_bits());
    }

    fn collect_aso(x: i32, z: i32, doors: &[AsoDoor], has_map: bool) -> Vec<AsoIterField> {
        let mut it = AsoIteratorState::new(x, z, doors, has_map);
        let mut out = Vec::new();
        while it.is_valid() {
            out.push(it.current(doors));
            it.advance(doors);
        }
        out
    }

    #[test]
    fn aso_iterator_8_directions_without_map_and_empty_doors() {
        let expected = vec![
            AsoIterField { x: 10, z: 19, dir: 0, is_door: false },
            AsoIterField { x: 9, z: 19, dir: 2, is_door: false },
            AsoIterField { x: 9, z: 20, dir: 4, is_door: false },
            AsoIterField { x: 9, z: 21, dir: 6, is_door: false },
            AsoIterField { x: 10, z: 21, dir: 8, is_door: false },
            AsoIterField { x: 11, z: 21, dir: 10, is_door: false },
            AsoIterField { x: 11, z: 20, dir: 12, is_door: false },
            AsoIterField { x: 11, z: 19, dir: 14, is_door: false },
        ];
        // has_map = false ignores doors completely.
        let doors = [AsoDoor { house_id: 1, x: 10, z: 20 }, AsoDoor { house_id: 1, x: 50, z: 60 }];
        assert_eq!(collect_aso(10, 20, &doors, false), expected);
        // has_map = true with empty doors immediately falls through to 8 directions.
        assert_eq!(collect_aso(10, 20, &[], true), expected);
    }

    #[test]
    fn aso_iterator_doors_null_self_and_multiple() {
        let doors = [
            // Null house_id == 0 must be skipped even when coordinates match.
            AsoDoor { house_id: 0, x: 5, z: 5 },
            AsoDoor { house_id: 0, x: 99, z: 99 },
            // House 100 has three doors: two matching (5,5) and one at (1,2).
            AsoDoor { house_id: 100, x: 5, z: 5 },
            AsoDoor { house_id: 200, x: 5, z: 5 },
            AsoDoor { house_id: 100, x: 1, z: 2 },
            AsoDoor { house_id: 200, x: 7, z: 8 },
            AsoDoor { house_id: 100, x: 5, z: 5 },
            // Non-matching house with single door at (5,5) yields nothing (self skipped).
            AsoDoor { house_id: 300, x: 5, z: 5 },
        ];
        let fields = collect_aso(5, 5, &doors, true);
        // Expected doors in order:
        // From index 2 (house 100, (5,5)): index 4 (1,2), index 6 (5,5)
        // From index 3 (house 200, (5,5)): index 5 (7,8)
        // From index 6 (house 100, (5,5)): index 2 (5,5), index 4 (1,2)
        // From index 7 (house 300, (5,5)): none
        assert_eq!(
            &fields[..5],
            &[
                AsoIterField { x: 1, z: 2, dir: 0xee, is_door: true },
                AsoIterField { x: 5, z: 5, dir: 0xee, is_door: true },
                AsoIterField { x: 7, z: 8, dir: 0xee, is_door: true },
                AsoIterField { x: 5, z: 5, dir: 0xee, is_door: true },
                AsoIterField { x: 1, z: 2, dir: 0xee, is_door: true },
            ]
        );
        // Followed by 8 neighbor directions.
        assert_eq!(fields.len(), 5 + 8);
        assert!(fields[5..].iter().all(|f| !f.is_door));
        assert_eq!(fields[5].dir, 0);
        assert_eq!(fields[12].dir, 14);
    }

    #[test]
    fn oper_map_get_cost_all_20_directions() {
        const H_SQRT5: f32 = 2.236_067_977_5_f64 as f32;
        const H_SQRT5_4: f32 = (0.25_f64 * H_SQRT5 as f64) as f32;
        const H_SQRT2_2: f32 = (0.5_f64 * H_SQRT2 as f64) as f32;

        let fc = |x: i32, z: i32| -> f32 { (x * 3 + z * 7 + 100) as f32 * 0.25_f32 };

        // Out of range returns 0.0.
        assert_eq!(oper_map_get_cost(5, 5, -1, fc), 0.0);
        assert_eq!(oper_map_get_cost(5, 5, 20, fc), 0.0);

        // Straight 1-step.
        assert_eq!(
            oper_map_get_cost(5, 5, 0, fc).to_bits(),
            ((0.5_f64 * f64::from(fc(5, 5) + fc(5, 4))) as f32).to_bits()
        );
        // Diagonal.
        assert_eq!(
            oper_map_get_cost(5, 5, 10, fc).to_bits(),
            (H_SQRT2_2 * (fc(5, 5) + fc(6, 6))).to_bits()
        );
        // Knight.
        assert_eq!(
            oper_map_get_cost(5, 5, 1, fc).to_bits(),
            (H_SQRT5_4 * (((fc(5, 5) + fc(5, 4)) + fc(4, 4)) + fc(4, 3))).to_bits()
        );
        // Straight 2-step.
        assert_eq!(
            oper_map_get_cost(5, 5, 16, fc).to_bits(),
            ((0.5_f64 * f64::from(fc(5, 5) + fc(5, 3)) + f64::from(fc(5, 4))) as f32).to_bits()
        );
        assert_eq!(
            oper_map_get_cost(5, 5, 19, fc).to_bits(),
            ((0.5_f64 * f64::from(fc(5, 5) + fc(7, 5)) + f64::from(fc(6, 5))) as f32).to_bits()
        );

        // Every direction 0..=19 returns a finite positive value for positive field cost.
        for d in 0..=19 {
            let c = oper_map_get_cost(5, 5, d, fc);
            assert!(c.is_finite() && c > 0.0, "dir {d} gave {c}");
        }
    }

    #[test]
    fn oper_map_is_intersection_cases() {
        let unacc = crate::ai::GET_UNACCESSIBLE;

        // Same start and end.
        assert_eq!(oper_map_is_intersection(3, 4, 3, 4, unacc, |_, _| 5.0), (false, 0.0, 1.0));

        // Straight Z-major clear path (unit cost).
        let (hit, cost, cpi) = oper_map_is_intersection(2, 0, 2, 4, unacc, |_, _| 1.0);
        assert!(!hit);
        assert!((cost - 4.0).abs() < 1e-5);
        assert!((cpi - 1.0).abs() < 1e-5);

        // Straight X-major clear path (negative direction).
        let (hit, cost, cpi) = oper_map_is_intersection(5, 2, 1, 2, unacc, |_, _| 2.0);
        assert!(!hit);
        assert!((cost - 8.0).abs() < 1e-5);
        assert!((cpi - 2.0).abs() < 1e-5);

        // Diagonal clear path (|dx| == |dz|, takes X-major branch).
        let (hit, cost, cpi) = oper_map_is_intersection(0, 0, 3, 3, unacc, |_, _| 1.0);
        assert!(!hit);
        assert!((cpi - 1.0).abs() < 1e-4);
        assert!((cost - 3.0 * H_SQRT2).abs() < 1e-4);

        // Blocked cell causes early return true.
        let (hit, partial, _) =
            oper_map_is_intersection(0, 0, 4, 0, unacc, |x, _| if x == 2 { unacc } else { 1.0 });
        assert!(hit);
        assert!((partial - 1.0).abs() < 1e-5);

        // Z-major with diagonal crossing blocked cell.
        let (hit, _, _) =
            oper_map_is_intersection(
                0,
                0,
                1,
                3,
                unacc,
                |x, z| {
                    if x == 1 && z == 2 {
                        unacc
                    } else {
                        1.5
                    }
                },
            );
        assert!(hit);
    }

    #[test]
    fn oper_map_field_cell_cases() {
        let range = 16;
        let land = 256;
        assert_eq!(
            oper_map_field_cell(0, 0, range, land),
            Some(OperMapFieldCell { x0: 0, z0: 0, x1: 0, z1: 0 })
        );
        assert_eq!(
            oper_map_field_cell(35, 19, range, land),
            Some(OperMapFieldCell { x0: 2, z0: 1, x1: 3, z1: 3 })
        );
        assert_eq!(oper_map_field_cell(-1, 5, range, land), None);
        assert_eq!(oper_map_field_cell(5, -1, range, land), None);
        assert_eq!(oper_map_field_cell(range * land, 5, range, land), None);
        assert_eq!(oper_map_field_cell(5, range * land, range, land), None);
        assert_eq!(oper_map_field_cell(0, 0, 0, land), None);
        assert_eq!(oper_map_field_cell(0, 0, -4, land), None);
        assert_eq!(oper_map_field_cell(0, 0, range, 0), None);
    }

    #[test]
    fn oper_map_find_nearest_empty_nmax_cases() {
        // Centered in a 10x10 box: xrest=5, zrest=5, tx=4, tz=4 -> 5.
        assert_eq!(oper_map_find_nearest_empty_nmax(15, 25, 10, 20, 10, 10), Some(5));
        // Corner (0, 0) in a 10x12 box -> max(0, 0, 9, 11) = 11.
        assert_eq!(oper_map_find_nearest_empty_nmax(10, 20, 10, 20, 10, 12), Some(11));
        // Negative coordinates outside base still compute max(xrest, zrest, tx, tz).
        assert_eq!(oper_map_find_nearest_empty_nmax(-5, -2, 0, 0, 10, 10), Some(14));
        // Boundary: 159 is accepted, 160 is rejected.
        assert_eq!(oper_map_find_nearest_empty_nmax(159, 0, 0, 0, 10, 10), Some(159));
        assert_eq!(oper_map_find_nearest_empty_nmax(160, 0, 0, 0, 10, 10), None);
        assert_eq!(oper_map_find_nearest_empty_nmax(0, 0, 0, 0, 161, 10), None);
    }

    #[test]
    fn oper_map_clamp_nmax_for_house_dist_cases() {
        let inv_grid = 1.0_f32 / 3.125_f32;
        // At or above 1e9 leaves n_max untouched.
        assert_eq!(oper_map_clamp_nmax_for_house_dist(50, 1e9_f32, inv_grid), 50);
        assert_eq!(oper_map_clamp_nmax_for_house_dist(50, 1e10_f32, inv_grid), 50);
        // Zero distance clamps to 0 when n_max > 0, preserves negative n_max.
        assert_eq!(oper_map_clamp_nmax_for_house_dist(50, 0.0_f32, inv_grid), 0);
        assert_eq!(oper_map_clamp_nmax_for_house_dist(-3, 0.0_f32, inv_grid), -3);
        // dist2 = 9.0 -> max_dist = 3 * sqrt(2) ~= 4.2426 -> * 0.32 ~= 1.3576 -> ceil = 2.
        assert_eq!(oper_map_clamp_nmax_for_house_dist(10, 9.0_f32, inv_grid), 2);
        // Smaller n_max is preserved.
        assert_eq!(oper_map_clamp_nmax_for_house_dist(1, 9.0_f32, inv_grid), 1);
    }

    #[test]
    fn oper_field_rasterize_bounds_cases() {
        let range = 16;
        // Overlapping quad inside field (1, 2) => x:[16, 32), z:[32, 48).
        let quad = [[20.0, 40.0], [18.0, 35.0], [28.0, 33.0], [30.0, 45.0]];
        assert_eq!(
            oper_field_rasterize_bounds(quad, 1, 2, range),
            Some(OperFieldRasterizeBounds {
                x_min: 18.0,
                x_max: 30.0,
                z_min: 33.0,
                z_max: 45.0,
                jz_min: 2,
            })
        );
        // Boundary rejections: xMin >= (x+1)*R, xMax < x*R, zMin >= (z+1)*R, zMax < z*R.
        let right_edge = [[32.0, 35.0], [35.0, 35.0], [35.0, 40.0], [32.0, 40.0]];
        assert_eq!(oper_field_rasterize_bounds(right_edge, 1, 2, range), None);
        let left_edge = [[10.0, 35.0], [15.999, 35.0], [15.999, 40.0], [10.0, 40.0]];
        assert_eq!(oper_field_rasterize_bounds(left_edge, 1, 2, range), None);
        let top_edge = [[20.0, 48.0], [25.0, 48.0], [25.0, 50.0], [20.0, 50.0]];
        assert_eq!(oper_field_rasterize_bounds(top_edge, 1, 2, range), None);
        let bot_edge = [[20.0, 20.0], [25.0, 20.0], [25.0, 31.999], [20.0, 31.999]];
        assert_eq!(oper_field_rasterize_bounds(bot_edge, 1, 2, range), None);
        // Touching lower bound (xMax == 16.0, zMax == 32.0) is accepted.
        let touch_min = [[10.0, 20.0], [16.0, 20.0], [16.0, 32.0], [10.0, 32.0]];
        assert_eq!(
            oper_field_rasterize_bounds(touch_min, 1, 2, range),
            Some(OperFieldRasterizeBounds {
                x_min: 10.0,
                x_max: 16.0,
                z_min: 20.0,
                z_max: 32.0,
                jz_min: 0,
            })
        );
        // Tie-breaking for jz_min keeps the earliest corner with minimum Z.
        let tied = [[20.0, 40.0], [22.0, 34.0], [25.0, 34.0], [21.0, 42.0]];
        assert_eq!(oper_field_rasterize_bounds(tied, 1, 2, range).unwrap().jz_min, 1);
        // Negative coordinates overlapping field (-1, -1) => x:[-16, 0), z:[-16, 0).
        let neg = [[-5.0, -5.0], [-10.0, -12.0], [-2.0, -1.0], [-8.0, -3.0]];
        assert_eq!(
            oper_field_rasterize_bounds(neg, -1, -1, range),
            Some(OperFieldRasterizeBounds {
                x_min: -10.0,
                x_max: -2.0,
                z_min: -12.0,
                z_max: -1.0,
                jz_min: 1,
            })
        );
        // NaN in corner 0 passes through all comparisons and is not rejected.
        let nan0 = [[f32::NAN, f32::NAN], [20.0, 40.0], [25.0, 35.0], [30.0, 45.0]];
        let res = oper_field_rasterize_bounds(nan0, 1, 2, range).unwrap();
        assert!(
            res.x_min.is_nan() && res.x_max.is_nan() && res.z_min.is_nan() && res.z_max.is_nan()
        );
        assert_eq!(res.jz_min, 0);
    }

    #[test]
    fn oper_result_path_next_index_cases() {
        // Pure straight run: collapses all intermediate nodes.
        let xs = [0, 1, 2, 3, 4];
        let zs = [0, 0, 0, 0, 0];
        let h = [0, 0, 0, 0, 0];
        assert_eq!(oper_result_path_next_index(&xs, &zs, &h, 0), 4);

        // Direction change stops at the bend node.
        let xs = [0, 1, 2, 2, 2];
        let zs = [0, 0, 0, 1, 2];
        let h = [0, 0, 0, 0, 0];
        assert_eq!(oper_result_path_next_index(&xs, &zs, &h, 0), 2);
        assert_eq!(oper_result_path_next_index(&xs, &zs, &h, 2), 4);

        // House node stops before entering house and does not skip through house.
        let xs = [0, 1, 2, 3, 4];
        let zs = [0, 0, 0, 0, 0];
        let h = [0, 0, 1, 0, 0];
        assert_eq!(oper_result_path_next_index(&xs, &zs, &h, 0), 1);
        assert_eq!(oper_result_path_next_index(&xs, &zs, &h, 1), 2);
        assert_eq!(oper_result_path_next_index(&xs, &zs, &h, 2), 4);

        // Starting at n - 1 returns n (out-of-bounds guard).
        assert_eq!(oper_result_path_next_index(&xs, &zs, &h, 4), 5);
    }

    #[test]
    fn oper_result_path_clamp_costs_cases() {
        // Empty and single-element paths are no-ops.
        let mut empty: [f32; 0] = [];
        assert_eq!(oper_result_path_clamp_costs(&[], &mut empty, 0.25, |_| {}), 0);
        let mut single = [5.0_f32];
        assert_eq!(oper_result_path_clamp_costs(&[[0.0, 0.0, 0.0]], &mut single, 0.25, |_| {}), 0);
        assert_eq!(single, [5.0_f32]);

        // Clamp low (diffCost < minCost), pass-through, clamp high with high-cost callback.
        let positions = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [20.0, 0.0, 0.0], [30.0, 0.0, 0.0]];
        // min_cost_per_m = 0.2 -> max_cost_per_m = min(4.0, 3.6) = 3.6
        // seg 1 (dist 10): min=2, max=36; diff=0.5 -> clamped to 2.0
        // seg 2 (dist 10): min=2, max=36; diff=10.0 -> kept at 10.0 (dst=12.0)
        // seg 3 (dist 10): min=2, max=36; diff=200_000.0 -> logs index 3, clamped to 36.0 (dst=48.0)
        let mut costs = [0.0_f32, 0.5, 10.5, 200_010.5];
        let mut flagged = Vec::new();
        let count = oper_result_path_clamp_costs(&positions, &mut costs, 0.2, |idx| {
            flagged.push(idx);
        });
        assert_eq!(count, 1);
        assert_eq!(flagged, vec![3]);
        assert_eq!(costs[0].to_bits(), 0.0_f32.to_bits());
        assert_eq!(costs[1].to_bits(), 2.0_f32.to_bits());
        assert_eq!(costs[2].to_bits(), 12.0_f32.to_bits());
        assert_eq!(costs[3].to_bits(), 48.0_f32.to_bits());

        // Exact 1e5 threshold does NOT trigger the callback (strict >).
        let p2 = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let mut c2 = [0.0_f32, 1e5_f32];
        let mut f2 = Vec::new();
        assert_eq!(oper_result_path_clamp_costs(&p2, &mut c2, 0.1, |idx| f2.push(idx)), 0);
        assert!(f2.is_empty());
        assert_eq!(c2[1].to_bits(), (0.1_f32 * 20.0_f32).to_bits());
    }

    #[test]
    fn oper_map_clamp_create_range_cases() {
        assert_eq!(
            oper_map_clamp_create_range(2, 3, 5, 7, 256),
            Some(OperMapCellRange { x_min: 2, z_min: 3, x_max: 5, z_max: 7 })
        );
        // Clamped on all four sides.
        assert_eq!(
            oper_map_clamp_create_range(-5, -10, 300, 260, 256),
            Some(OperMapCellRange { x_min: 0, z_min: 0, x_max: 255, z_max: 255 })
        );
        // Completely outside returns None.
        assert_eq!(oper_map_clamp_create_range(-10, 0, -1, 5, 256), None);
        assert_eq!(oper_map_clamp_create_range(256, 0, 260, 5, 256), None);
        assert_eq!(oper_map_clamp_create_range(0, -10, 5, -1, 256), None);
        assert_eq!(oper_map_clamp_create_range(0, 256, 5, 260, 256), None);
        // Inverted or degenerate land_range returns None.
        assert_eq!(oper_map_clamp_create_range(5, 0, 4, 5, 256), None);
        assert_eq!(oper_map_clamp_create_range(0, 5, 5, 4, 256), None);
        assert_eq!(oper_map_clamp_create_range(0, 0, 5, 5, 0), None);
        assert_eq!(oper_map_clamp_create_range(0, 0, 5, 5, -1), None);
    }

    #[test]
    fn oper_item_compare_cases() {
        assert!(oper_item_less(1.0, 2.0, 1.5, 2.0));
        assert!(oper_item_less_or_equal(1.0, 2.0, 1.5, 2.0));
        assert!(!oper_item_less(1.5, 1.5, 2.0, 1.0));
        assert!(oper_item_less_or_equal(1.5, 1.5, 2.0, 1.0));
        // NaN returns false for both.
        assert!(!oper_item_less(f32::NAN, 1.0, 2.0, 1.0));
        assert!(!oper_item_less_or_equal(f32::NAN, 1.0, 2.0, 1.0));
        assert!(!oper_item_less(1.0, 1.0, f32::NAN, 1.0));
        assert!(!oper_item_less_or_equal(1.0, 1.0, f32::NAN, 1.0));
        // Infinities.
        assert!(!oper_item_less(f32::INFINITY, 0.0, f32::INFINITY, 0.0));
        assert!(oper_item_less_or_equal(f32::INFINITY, 0.0, f32::INFINITY, 0.0));
        assert!(oper_item_less(f32::NEG_INFINITY, 0.0, f32::INFINITY, 0.0));
        assert!(!oper_item_less(f32::INFINITY, f32::NEG_INFINITY, 0.0, 0.0));
        assert!(!oper_item_less_or_equal(f32::INFINITY, f32::NEG_INFINITY, 0.0, 0.0));
    }

    #[test]
    fn oper_field_create_cases() {
        let [xt, zt] = oper_field_sample_center(2, 3, 1, 4, 50.0, 3.125);
        assert_eq!(xt.to_bits(), (2.0_f32 * 50.0 + 1.0 * 3.125 + 3.125 * 0.5).to_bits());
        assert_eq!(zt.to_bits(), (3.0_f32 * 50.0 + 4.0 * 3.125 + 3.125 * 0.5).to_bits());

        assert_eq!(oper_field_classify_water(-0.500_000_1), OIT_WATER);
        assert_eq!(oper_field_classify_water(-0.5), OIT_NORMAL);
        assert_eq!(oper_field_classify_water(0.0), OIT_NORMAL);
        assert_eq!(oper_field_classify_water(f32::NAN), OIT_NORMAL);
        assert_eq!(oper_field_classify_water(f32::NEG_INFINITY), OIT_WATER);
    }
}
