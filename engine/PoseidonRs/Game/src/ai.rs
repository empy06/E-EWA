//! AI leaf math: `Path` steering queries and `AIStatsCampaign` score calculation.
//!
//! Exact bit-for-bit ports of:
//! - `engine/Poseidon/AI/Path/PathSteer.cpp`
//! - `engine/Poseidon/AI/AICenterStats.cpp` (`AIStatsCampaign::Update`,
//!   `AITargetInfo::FadingSideAccuracy`, `FadingTypeAccuracy`, `FadingPositionAccuracy`)

use poseidon_core::math::{round, round_down, round_up, saturate, Vector3};

/// Matches `GET_UNACCESSIBLE` in `engine/Poseidon/AI/Path/PathPlanner.hpp`.
pub const GET_UNACCESSIBLE: f32 = 1e20_f32;

/// Leaf fields of `Poseidon::OperInfoResult` needed by `Path` queries.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathNode {
    pub pos: [f32; 3],
    pub cost: f32,
    pub in_house: bool,
}

#[inline]
fn vec(p: [f32; 3]) -> Vector3 {
    Vector3::new(p[0], p[1], p[2])
}

#[inline]
fn arr(v: Vector3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

#[inline]
fn nearest_point_t(beg: Vector3, end: Vector3, pos: Vector3) -> f32 {
    let eb = end - beg;
    let pb = pos - beg;
    eb.dot(pb) / eb.square_size()
}

#[inline]
fn nearest_point(beg: Vector3, end: Vector3, pos: Vector3) -> Vector3 {
    let eb = end - beg;
    let pb = pos - beg;
    let mut t = eb.dot(pb) / eb.square_size();
    t = saturate(t, 0.0_f32, 1.0_f32);
    beg + eb * t
}

#[inline]
fn nearest_point_infinite(beg: Vector3, end: Vector3, pos: Vector3) -> Vector3 {
    let eb = end - beg;
    let pb = pos - beg;
    let t = eb.dot(pb) / eb.square_size();
    beg + eb * t
}

#[inline]
fn find_segment_for_cost(nodes: &[PathNode], cost: f32) -> usize {
    let size = nodes.len();
    let mut next = 1;
    while next < size {
        if nodes[next].cost >= cost {
            break;
        }
        next += 1;
    }
    next
}

/// Matches `Path::FindNearest`.
pub fn find_nearest(nodes: &[PathNode], pos: [f32; 3]) -> i32 {
    let p = vec(pos);
    let mut min_i = -1_i32;
    let mut min_dist2 = 1e10_f32;
    for (i, info) in nodes.iter().enumerate() {
        let dist2 = vec(info.pos).distance2(p);
        if min_dist2 > dist2 {
            min_dist2 = dist2;
            min_i = i as i32;
        }
    }
    min_i
}

/// Matches `Path::Distance`.
pub fn distance(nodes: &[PathNode], index: usize, pos: [f32; 3]) -> f32 {
    if index + 1 >= nodes.len() {
        return 0.0_f32;
    }
    let b = vec(nodes[index].pos);
    let e = vec(nodes[index + 1].pos) - b;
    let p_vec = vec(pos);
    let p = p_vec - b;
    let t = saturate(e.dot(p) / e.square_size(), 0.0_f32, 1.0_f32);
    let nearest = b + e * t;
    nearest.distance2(p_vec)
}

/// Matches `Path::FindNext`.
pub fn find_next(nodes: &[PathNode], pos: [f32; 3]) -> i32 {
    let mut index = 0_i32;
    let mut min_dist = 1e10_f32;
    let count = nodes.len().saturating_sub(1);
    for i in 0..count {
        let dist = distance(nodes, i, pos);
        if min_dist >= dist {
            min_dist = dist;
            index = i as i32;
        }
    }
    index + 1
}

/// Matches `Path::CostAtPos`.
pub fn cost_at_pos(nodes: &[PathNode], pos: [f32; 3]) -> f32 {
    if nodes.is_empty() {
        return 0.0_f32;
    }
    if nodes.len() < 2 {
        return nodes[nodes.len() - 1].cost;
    }
    let index = find_next(nodes, pos);
    if index < 1 {
        return nodes[0].cost;
    }
    let curr = &nodes[index as usize];
    let prev = &nodes[(index - 1) as usize];
    let t_prev =
        saturate(nearest_point_t(vec(curr.pos), vec(prev.pos), vec(pos)), 0.0_f32, 1.0_f32);
    curr.cost + (prev.cost - curr.cost) * t_prev
}

/// Matches `Path::NearestPos`.
pub fn nearest_pos(nodes: &[PathNode], pos: [f32; 3]) -> [f32; 3] {
    if nodes.is_empty() {
        return [0.0_f32; 3];
    }
    if nodes.len() < 2 {
        return nodes[nodes.len() - 1].pos;
    }
    let index = find_next(nodes, pos);
    if index < 1 {
        return nodes[nodes.len() - 1].pos;
    }
    let curr = &nodes[index as usize];
    let prev = &nodes[(index - 1) as usize];
    arr(nearest_point(vec(curr.pos), vec(prev.pos), vec(pos)))
}

/// Matches `Path::PosAtCost(float)`.
pub fn pos_at_cost(nodes: &[PathNode], cost: f32) -> [f32; 3] {
    let size = nodes.len();
    if size == 0 {
        return [0.0_f32; 3];
    }
    let next = find_segment_for_cost(nodes, cost);
    if next >= size {
        return nodes[size - 1].pos;
    }
    let p_info = &nodes[next - 1];
    let n_info = &nodes[next];
    let denom = n_info.cost - p_info.cost;
    if denom <= 0.0_f32 {
        return n_info.pos;
    }
    let factor = (cost - p_info.cost) / denom;
    let beg = vec(p_info.pos);
    let end = vec(n_info.pos);
    arr(beg * (1.0_f32 - factor) + end * factor)
}

/// Matches `Path::InHouseAtCost`.
pub fn in_house_at_cost(nodes: &[PathNode], cost: f32) -> bool {
    let size = nodes.len();
    if size == 0 {
        return false;
    }
    let next = find_segment_for_cost(nodes, cost);
    if next >= size {
        return nodes[size - 1].in_house;
    }
    nodes[next - 1].in_house && nodes[next].in_house
}

/// Matches `Path::PosAtCost(float, Vector3Par)`.
pub fn pos_at_cost_point(nodes: &[PathNode], cost: f32, point: [f32; 3]) -> [f32; 3] {
    let size = nodes.len();
    if size == 0 {
        return [0.0_f32; 3];
    }
    let next = find_segment_for_cost(nodes, cost);
    if next >= size {
        return nodes[size - 1].pos;
    }
    let p_info = &nodes[next - 1];
    let n_info = &nodes[next];
    let denom = n_info.cost - p_info.cost;
    if denom <= 0.0_f32 {
        return n_info.pos;
    }
    let factor = (cost - p_info.cost) / denom;
    let beg = vec(p_info.pos);
    let end = vec(n_info.pos);
    let ret = beg * (1.0_f32 - factor) + end * factor;
    let eb = end - beg;
    if f64::from(eb.square_size()) < 1e-6_f64 {
        return arr(ret);
    }
    let plane_normal = Vector3::UP.cross(eb);
    let perp_from_eb = plane_normal.cross(eb);
    arr(nearest_point_infinite(ret, ret + perp_from_eb, vec(point)))
}

/// Matches `Path::SpeedAtCost`.
pub fn speed_at_cost(nodes: &[PathNode], cost: f32, unaccessible: f32) -> f32 {
    let size = nodes.len();
    let mut next = find_segment_for_cost(nodes, cost);
    if next >= size {
        if size <= 1 {
            return 0.0_f32;
        }
        next = size - 1;
    }
    let p_info = &nodes[next - 1];
    let n_info = &nodes[next];
    let nom = vec(n_info.pos).distance(vec(p_info.pos));
    let denom = n_info.cost - p_info.cost;
    if n_info.cost > unaccessible || p_info.cost > unaccessible {
        return 1.0_f32;
    }
    if denom <= 0.0_f32 {
        return nom * 100.0_f32;
    }
    nom / denom
}

/// Mirrors `LicensePlateTextTuning` in `engine/Poseidon/AI/LicensePlateTextTuning.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LicensePlateTextTuning {
    pub width_scale: f32,
    pub horizontal_offset: f32,
    pub vertical_offset: f32,
    pub surface_offset: f32,
    pub softness: f32,
}

/// Mirrors `LicensePlateTextFrame` in `engine/Poseidon/AI/LicensePlateTextTuning.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LicensePlateTextFrame {
    pub origin: [f32; 3],
    pub up: [f32; 3],
    pub right: [f32; 3],
}

/// Matches `BuildLicensePlateTextFrame` in `engine/Poseidon/AI/VehicleAI.cpp`.
pub fn build_license_plate_text_frame(
    center: [f32; 3],
    normal: [f32; 3],
    model_up: [f32; 3],
    size: f32,
    tuning: LicensePlateTextTuning,
) -> LicensePlateTextFrame {
    let normal = vec(normal).normalized();
    let up = vec(model_up);
    let right = up.cross(normal).normalized();
    let up = normal.cross(right).normalized();

    let up = up * size;
    let right = right * (size * tuning.width_scale);
    let center = vec(center) - normal * tuning.surface_offset;
    let origin = center + up * tuning.vertical_offset + right * tuning.horizontal_offset;

    LicensePlateTextFrame { origin: arr(origin), up: arr(up), right: arr(right) }
}

/// Matches `JoinUnitNumbers(const PackedBoolArray& units, int count)` in
/// `engine/Poseidon/AI/UnitNumberList.hpp`.
///
/// Formats the 1-based positions of set entries (`bits[i] != 0` for `i < count`) as
/// decimal integers joined by `", "`. Returns an empty string when `count == 0` or no
/// bit is set.
pub fn join_unit_numbers(bits: &[u8], count: usize) -> String {
    let limit = count.min(bits.len());
    let mut result = String::new();
    for (i, &bit) in bits.iter().take(limit).enumerate() {
        if bit == 0 {
            continue;
        }
        if !result.is_empty() {
            result.push_str(", ");
        }
        result.push_str(&(i + 1).to_string());
    }
    result
}

/// Matches `RankPrivate` in `engine/Poseidon/AI/VehicleAI.hpp`.
pub const RANK_PRIVATE: i32 = 0;

/// Matches `RankColonel` in `engine/Poseidon/AI/VehicleAI.hpp`.
pub const RANK_COLONEL: i32 = 6;

/// Mirrors `Poseidon::ExperienceDestroyInfo` in `engine/Poseidon/AI/AICore.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExperienceDestroyInfo {
    pub max_cost: f32,
    pub exp: f32,
}

/// Matches `AITimeRelative::AITimeRelative(AITime delta, int owner)` in
/// `engine/Poseidon/AI/AICenter.cpp`.
///
/// Bit layout (little-endian `u16`):
/// - bits `0..=6`: signed 7-bit mantissa (`-0x3f..=0x3f`)
/// - bits `7..=9`: unsigned 3-bit exponent
/// - bits `10..=15`: unsigned 6-bit owner
pub fn ai_time_relative_encode(delta: i32, owner: i32) -> u16 {
    let negative = delta < 0;
    let mut d: u32 = delta.unsigned_abs();
    let mut exponent: u32 = 0;
    while d >= 0x40 {
        d >>= 4;
        exponent += 1;
    }
    let d_signed = if negative { (d as i32).wrapping_neg() } else { d as i32 };
    let mantisa = (d_signed as u16) & 0x7f;
    let exp = ((exponent as u16) & 0x7) << 7;
    let own = ((owner as u16) & 0x3f) << 10;
    mantisa | exp | own
}

/// Matches `AITimeRelative::operator AITime() const` in
/// `engine/Poseidon/AI/AICenter.cpp`.
pub fn ai_time_relative_decode(packed: u16) -> i32 {
    let raw = (packed & 0x7f) as i8;
    let mantisa = ((raw << 1) >> 1) as i32;
    let exponent = ((packed >> 7) & 0x7) as u32;
    mantisa.wrapping_shl(exponent * 4)
}

/// Matches `AI::ExpForRank(Rank rank, bool ingame)` in `engine/Poseidon/AI/AICenter.cpp`.
///
/// In C++, `0.8` is a `double` literal, so the multiplication is evaluated in `f64`
/// before narrowing back to `f32`.
pub fn exp_for_rank(rank: i32, ingame: bool, table: &[f32]) -> f32 {
    if rank < RANK_PRIVATE {
        return 0.0_f32;
    }
    if rank > RANK_COLONEL {
        return f32::MAX;
    }
    let Some(&base) = table.get(rank as usize) else {
        return 0.0_f32;
    };
    if ingame {
        (0.8_f64 * f64::from(base)) as f32
    } else {
        base
    }
}

/// Matches `AI::RankFromExp(float exp, bool ingame)` in `engine/Poseidon/AI/AICenter.cpp`.
pub fn rank_from_exp(exp: f32, ingame: bool, table: &[f32]) -> i32 {
    for i in (RANK_PRIVATE + 1)..=RANK_COLONEL {
        if exp < exp_for_rank(i, ingame, table) {
            return i - 1;
        }
    }
    RANK_COLONEL
}

/// Matches `Poseidon::ExperienceForDestroyedCost(float cost)` in
/// `engine/Poseidon/AI/AICenter.cpp`.
pub fn experience_for_destroyed_cost(cost: f32, table: &[ExperienceDestroyInfo]) -> f32 {
    let n = table.len();
    if n == 0 {
        return 0.0_f32;
    }
    if n < 2 || cost > table[n - 2].max_cost {
        return table[n - 1].exp;
    }
    for entry in &table[..n - 1] {
        if cost <= entry.max_cost {
            return entry.exp;
        }
    }
    table[n - 1].exp
}

/// Matches the active `#else` (`USE_BAD_COST_FUNCTION == 0`) step-cost combination math
/// in `ASSCostFunction::operator()` (`engine/Poseidon/AI/Path/PathPlanner.cpp`).
///
/// Constants match C++ verbatim:
/// - `H_SQRT5 = 2.2360679775` (narrowed to `f32`)
/// - `H_SQRT5_4 = (float)(0.25 * H_SQRT5)`
/// - `H_SQRT2_2 = (float)(0.5 * H_SQRT2)`
pub fn ass_step_cost(dx: i32, dz: i32, c_from: f32, c_to: f32, c_mid1: f32, c_mid2: f32) -> f32 {
    const H_SQRT5: f32 = 2.236_067_977_5_f64 as f32;
    const H_SQRT5_4: f32 = (0.25_f64 * H_SQRT5 as f64) as f32;
    const H_SQRT2: f32 = std::f32::consts::SQRT_2;
    const H_SQRT2_2: f32 = (0.5_f64 * H_SQRT2 as f64) as f32;

    let mut result = c_from + c_to;
    match dx {
        -2 => match dz {
            -1 => {
                result += c_mid1;
                result += c_mid2;
                result *= H_SQRT5_4;
            }
            0 => {
                result = (f64::from(result) * 0.5_f64) as f32;
                result += c_mid1;
            }
            1 => {
                result += c_mid1;
                result += c_mid2;
                result *= H_SQRT5_4;
            }
            _ => {}
        },
        -1 => match dz {
            -2 => {
                result += c_mid1;
                result += c_mid2;
                result *= H_SQRT5_4;
            }
            -1 => {
                result *= H_SQRT2_2;
            }
            0 => {
                result = (f64::from(result) * 0.5_f64) as f32;
            }
            1 => {
                result *= H_SQRT2_2;
            }
            2 => {
                result += c_mid1;
                result += c_mid2;
                result *= H_SQRT5_4;
            }
            _ => {}
        },
        0 => match dz {
            -2 => {
                result = (f64::from(result) * 0.5_f64) as f32;
                result += c_mid1;
            }
            -1 => {
                result = (f64::from(result) * 0.5_f64) as f32;
            }
            1 => {
                result = (f64::from(result) * 0.5_f64) as f32;
            }
            2 => {
                result = (f64::from(result) * 0.5_f64) as f32;
                result += c_mid1;
            }
            _ => {}
        },
        1 => match dz {
            -2 => {
                result += c_mid1;
                result += c_mid2;
                result *= H_SQRT5_4;
            }
            -1 => {
                result *= H_SQRT2_2;
            }
            0 => {
                result = (f64::from(result) * 0.5_f64) as f32;
            }
            1 => {
                result *= H_SQRT2_2;
            }
            2 => {
                result += c_mid1;
                result += c_mid2;
                result *= H_SQRT5_4;
            }
            _ => {}
        },
        2 => match dz {
            -1 => {
                result += c_mid1;
                result += c_mid2;
                result *= H_SQRT5_4;
            }
            0 => {
                result = (f64::from(result) * 0.5_f64) as f32;
                result += c_mid1;
            }
            1 => {
                result += c_mid1;
                result += c_mid2;
                result *= H_SQRT5_4;
            }
            _ => {}
        },
        _ => {}
    }
    result
}

/// Matches `Heuristic(float dx, float dz)` in `engine/Poseidon/AI/Path/PathPlanner.cpp`.
///
/// In C++, `0.5` is a `double` literal, so `minD` and `maxD` are evaluated in `f64`
/// before narrowing back to `f32`.
pub fn path_planner_heuristic(dx: f32, dz: f32) -> f32 {
    const H_SQRT2: f32 = std::f32::consts::SQRT_2;
    let dx = dx.abs();
    let dz = dz.abs();
    let diff = (dx - dz).abs();
    let min_d = (f64::from((dx + dz) - diff) * 0.5_f64) as f32;
    let max_d = (f64::from((dx + dz) + diff) * 0.5_f64) as f32;
    (max_d - min_d) + H_SQRT2 * min_d
}

/// Matches `AIPathPlanner::Distance(int index, Vector3Par pos)` in
/// `engine/Poseidon/AI/Path/PathPlanner.cpp`.
///
/// Computes the XZ squared distance from `pos` to the segment `[beg, end]`, using the
/// 3D dot product `e * p` in the numerator and `e.SquareSizeXZ()` in the denominator
/// (matching C++ verbatim).
pub fn path_planner_segment_dist2(beg: [f32; 3], end: [f32; 3], pos: [f32; 3]) -> f32 {
    let e = vec(end) - vec(beg);
    let p = vec(pos) - vec(beg);
    let denom = e.x * e.x + e.z * e.z;
    let t_next = saturate(e.dot(p) / denom, 0.0_f32, 1.0_f32);
    let nearest = vec(beg) + e * t_next;
    let d = nearest - vec(pos);
    d.x * d.x + d.z * d.z
}

/// Matches `AIPathPlanner::FindBestIndex(Vector3Par pos)` in
/// `engine/Poseidon/AI/Path/PathPlanner.cpp`.
pub fn path_planner_find_best_index(positions: &[[f32; 3]], pos: [f32; 3]) -> i32 {
    let n = positions.len();
    if n == 0 {
        return -1;
    }
    let mut plan_index = -1_i32;
    let mut dist2_min = f32::MAX;
    for i in 0..n - 1 {
        let dist2 = path_planner_segment_dist2(positions[i], positions[i + 1], pos);
        if dist2 < dist2_min {
            dist2_min = dist2;
            plan_index = i as i32;
        }
    }
    plan_index += 2;
    plan_index.clamp(0, (n - 1) as i32)
}

/// Matches `RankToSkill(int rank)` in `engine/Poseidon/AI/ArcadeTemplate.cpp`.
///
/// Constants match C++ verbatim:
/// - `MinAbility = 0.2f`
/// - `MinRank = RankPrivate` (`0.0f`)
/// - `MaxAbility = 1.0f`
/// - `MaxRank = RankColonel` (`6.0f`)
pub fn rank_to_skill(rank: i32) -> f32 {
    const MIN_ABILITY: f32 = 0.2_f64 as f32;
    const MIN_RANK: f32 = RANK_PRIVATE as f32;
    const MAX_ABILITY: f32 = 1.0_f32;
    const MAX_RANK: f32 = RANK_COLONEL as f32;
    let factor = (MAX_ABILITY - MIN_ABILITY) / (MAX_RANK - MIN_RANK);
    ((rank as f32) - MIN_RANK) * factor + MIN_ABILITY
}

/// Result of [`rotate_arcade_xz`].
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcadeRotateResult {
    pub x: f32,
    pub z: f32,
    pub angle_deg: f32,
}

/// Matches the shared XZ position and degree-angle rotation in
/// `ArcadeUnitInfo::Rotate`, `ArcadeSensorInfo::Rotate`, and `ArcadeMarkerInfo::Rotate`
/// (`engine/Poseidon/AI/ArcadeTemplate.cpp`).
///
/// In C++, `(180.0 / H_PI) * alpha` is evaluated in `f64` (with `H_PI` promoted from `f32`)
/// before adding to `angle_deg` and narrowing back to `f32`.
/// `Matrix3(MRotationY, -alpha)` uses `s = sin(-alpha)`, `c = cos(-alpha)` with
/// `m[0][0] = +c, m[0][2] = -s, m[2][0] = +s, m[2][2] = +c`.
pub fn rotate_arcade_xz(
    pos_x: f32,
    pos_z: f32,
    angle_deg: f32,
    center_x: f32,
    center_z: f32,
    alpha: f32,
) -> ArcadeRotateResult {
    let h_pi = f64::from(crate::mission::H_PI);
    let new_angle = (f64::from(angle_deg) + (180.0_f64 / h_pi) * f64::from(alpha)) as f32;
    let dx = pos_x - center_x;
    let dz = pos_z - center_z;
    let rot_angle = -alpha;
    let s = rot_angle.sin();
    let c = rot_angle.cos();
    let rx = c * dx + (-s) * dz;
    let rz = s * dx + c * dz;
    ArcadeRotateResult { x: center_x + rx, z: center_z + rz, angle_deg: new_angle }
}

/// Cell decomposition `(x0, z0)` (land cell) and `(x1, z1)` (sub-cell) for
/// `AILocker::LockItem` / `AILocker::UnlockItem` in `engine/Poseidon/AI/AIUnit.cpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockerItemCell {
    pub x0: i32,
    pub z0: i32,
    pub x1: i32,
    pub z1: i32,
}

/// Matches the bounds check and `OperItemRange` cell decomposition in
/// `AILocker::LockItem` and `AILocker::UnlockItem` (`engine/Poseidon/AI/AIUnit.cpp`).
///
/// Returns `None` when `oper_item_range <= 0`, when `x`/`z` is negative, or when
/// `x >= oper_item_range * land_range` or `z >= oper_item_range * land_range`.
/// Uses `wrapping_mul` for the upper bound to match 32-bit C++ `int` multiplication.
pub fn ai_locker_item_cell(
    x: i32,
    z: i32,
    oper_item_range: i32,
    land_range: i32,
) -> Option<LockerItemCell> {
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
    Some(LockerItemCell { x0, z0, x1, z1 })
}

/// Enumerates `(cx, cz)` grid cells covered by `AILocker::LockPosition` and
/// `AILocker::UnlockPosition` in `engine/Poseidon/AI/AIUnit.cpp`.
///
/// Exact arithmetic order:
/// - `lock_range = max(0, to_int_ceil(radius * inv_oper_item_grid))`
/// - `x = to_int_floor(pos_x * inv_oper_item_grid)`
/// - `z = to_int_floor(pos_z * inv_oper_item_grid)`
/// - `xx` outer `-lock_range..=lock_range`, `zz` inner `-lock_range..=lock_range`
/// - invokes `callback(x + xx, z + zz)` when `xr * xr + zr * zr < radius * radius || (xx == 0 && zz == 0)`.
pub fn ai_locker_position_cells(
    pos_x: f32,
    pos_z: f32,
    radius: f32,
    oper_item_grid: f32,
    inv_oper_item_grid: f32,
    mut callback: impl FnMut(i32, i32),
) {
    let mut lock_range = round_up(radius * inv_oper_item_grid);
    if lock_range < 0 {
        lock_range = 0;
    }
    let x = round_down(pos_x * inv_oper_item_grid);
    let z = round_down(pos_z * inv_oper_item_grid);
    let r2 = radius * radius;
    for xx in -lock_range..=lock_range {
        for zz in -lock_range..=lock_range {
            let xr = (x.wrapping_add(xx) as f32 + 0.5_f32) * oper_item_grid - pos_x;
            let zr = (z.wrapping_add(zz) as f32 + 0.5_f32) * oper_item_grid - pos_z;
            if xr * xr + zr * zr < r2 || (xx == 0 && zz == 0) {
                callback(x.wrapping_add(xx), z.wrapping_add(zz));
            }
        }
    }
}

/// Matches `AccuracyLast` in `engine/Poseidon/AI/AICenterStats.cpp`.
pub const ACCURACY_LAST: f32 = 7200.0_f32;

/// Matches `AITargetInfo::FadingPositionAccuracy` in `engine/Poseidon/AI/AICenterStats.cpp`.
///
/// Mirrors the `NDEBUG` inline `Time` operators in `engine/Poseidon/Foundation/Time/Time.hpp`:
/// - `Time` stores signed 32-bit milliseconds (`int32_t`).
/// - `Time::operator-(float diff)` subtracts `toLargeInt(1e3f * diff)` ms.
///   For `AccuracyLast = 7200.0f` and `2.0f`, these are exact integer ms (`7_200_000` and `2_000`).
/// - `Time::operator-(TimeVal src)` returns `1e-3f * (lhs._time - rhs._time)`.
/// - `invT` is `(float)(1.0 / (double)AccuracyLast)`.
pub fn ai_target_fading_position_accuracy(glob_time_ms: i32, time_ms: i32) -> f32 {
    let cutoff_ms = glob_time_ms.wrapping_sub(7_200_000).wrapping_sub(2_000);
    if time_ms < cutoff_ms {
        return 0.0_f32;
    }
    let inv_t = (1.0_f64 / f64::from(ACCURACY_LAST)) as f32;
    let dt = 1e-3_f32 * (glob_time_ms.wrapping_sub(time_ms) as f32);
    let fade = 1.0_f32 - (dt - 2.0_f32) * inv_t;
    saturate(fade, 0.0_f32, 1.0_f32)
}

/// Matches `AITargetInfo::FadingSideAccuracy` and `AITargetInfo::FadingTypeAccuracy`
/// in `engine/Poseidon/AI/AICenterStats.cpp`.
pub fn ai_target_fading_accuracy(glob_time_ms: i32, time_ms: i32, accuracy: f32) -> f32 {
    let cutoff_ms = glob_time_ms.wrapping_sub(7_200_000).wrapping_sub(2_000);
    if time_ms < cutoff_ms {
        return 0.0_f32;
    }
    let inv_t = (1.0_f64 / f64::from(ACCURACY_LAST)) as f32;
    let dt = 1e-3_f32 * (glob_time_ms.wrapping_sub(time_ms) as f32);
    let fade = saturate(1.0_f32 - (dt - 2.0_f32) * inv_t, 0.0_f32, 1.0_f32);
    accuracy * fade
}

/// Matches the campaign score calculation in `AIStatsCampaign::Update`.
pub fn campaign_score_points(score: f32, min_score: f32, avg_score: f32, max_score: f32) -> i32 {
    if score >= avg_score {
        let mut points = round(4.0_f32 * (score - avg_score) / (max_score - avg_score));
        if points > 4 {
            points = 4;
        }
        points
    } else {
        let mut points = round(3.0_f32 * (score - avg_score) / (avg_score - min_score));
        if points < -3 {
            points = -3;
        }
        points
    }
}

/// Enumerates `(cx, cz)` dirty exposure cells for `AIMap::ProcessChange` in
/// `engine/Poseidon/AI/AICenterStats.cpp`.
///
/// Exact arithmetic and ordering:
/// - Exits early if `max_range < 0.0_f32`.
/// - `r = toIntCeil(max_range * inv_land_grid)`.
/// - Bounds-checks `[x - r, x + r]` and `[z - r, z + r]` against `[0, land_range)` using
///   32-bit wrapping `int` arithmetic.
/// - Saturates bounds to `[0, land_range_mask]`.
/// - Iterates `i = z_min..=z_max` (outer) and `j = x_min..=x_max` (inner), computing
///   `Square(j - x) + Square(i - z)` and `r * r` in 32-bit wrapping `int` before
///   converting both to `f32` for the `dist2 > r2` test.
pub fn ai_exposure_dirty_cells(
    x: i32,
    z: i32,
    max_range: f32,
    inv_land_grid: f32,
    land_range: i32,
    land_range_mask: i32,
    mut callback: impl FnMut(i32, i32),
) {
    if max_range < 0.0_f32 {
        return;
    }
    let r = round_up(max_range * inv_land_grid);
    let mut x_min = x.wrapping_sub(r);
    let mut x_max = x.wrapping_add(r);
    let mut z_min = z.wrapping_sub(r);
    let mut z_max = z.wrapping_add(r);
    if x_min >= land_range || x_max < 0 || z_min >= land_range || z_max < 0 {
        return;
    }
    if x_min < 0 {
        x_min = 0;
    }
    if x_max > land_range_mask {
        x_max = land_range_mask;
    }
    if z_min < 0 {
        z_min = 0;
    }
    if z_max > land_range_mask {
        z_max = land_range_mask;
    }
    let r2 = r.wrapping_mul(r) as f32;
    for i in z_min..=z_max {
        let dz = i.wrapping_sub(z);
        let dz2 = dz.wrapping_mul(dz);
        for j in x_min..=x_max {
            let dx = j.wrapping_sub(x);
            let dist2 = dx.wrapping_mul(dx).wrapping_add(dz2) as f32;
            if dist2 > r2 {
                continue;
            }
            callback(j, i);
        }
    }
}

/// Matches `TargetSide` enum values in `engine/Poseidon/World/Scene/Object.hpp`.
pub const TARGET_SIDE_EAST: i32 = 0;
pub const TARGET_SIDE_WEST: i32 = 1;
pub const TARGET_SIDE_GUERRILA: i32 = 2;
pub const TARGET_SIDE_CIVILIAN: i32 = 3;
pub const TARGET_SIDE_UNKNOWN: i32 = 4;
pub const TARGET_SIDE_ENEMY: i32 = 5;
pub const TARGET_SIDE_FRIENDLY: i32 = 6;
pub const TARGET_SIDE_LOGIC: i32 = 7;

/// Matches language constants in `engine/Poseidon/UI/Locale/Languages.hpp`.
pub const LANG_CZECH: i32 = 0x05;
pub const LANG_ENGLISH: i32 = 0x09;

/// Key fields of `AITargetChange` used by `AIMap::AddChange` pair cancellation
/// (`engine/Poseidon/AI/AICenterStats.cpp`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiTargetChangeKey {
    pub id_exact: u64,
    pub type_id: u64,
    pub erase: bool,
    pub enemy: bool,
}

/// Matches the backward insert-delete cancellation scan in `AIMap::AddChange`
/// (`engine/Poseidon/AI/AICenterStats.cpp`).
///
/// When `erase && id_exact != 0`, scans `queue` in reverse for the first entry with
/// `entry.id_exact == id_exact`. Returns its index if `!entry.erase && entry.enemy == enemy
/// && entry.type_id == type_id`; otherwise breaks and returns `-1`.
pub fn ai_map_find_cancel_change(
    queue: &[AiTargetChangeKey],
    erase: bool,
    enemy: bool,
    id_exact: u64,
    type_id: u64,
) -> i32 {
    if !erase || id_exact == 0 {
        return -1;
    }
    for (i, change) in queue.iter().enumerate().rev() {
        if change.id_exact == id_exact {
            if !change.erase && change.enemy == enemy && change.type_id == type_id {
                return i as i32;
            }
            break;
        }
    }
    -1
}

/// Matches `AICenter::GetLanguage()` in `engine/Poseidon/AI/AICenterStats.cpp`.
///
/// Returns `Czech` (`0x05`) for `TEast` and `English` (`0x09`) for all other sides
/// (including the default fallback without invoking `Fail`).
pub fn ai_center_get_language(side: i32) -> i32 {
    match side {
        TARGET_SIDE_EAST => LANG_CZECH,
        TARGET_SIDE_WEST | TARGET_SIDE_GUERRILA | TARGET_SIDE_CIVILIAN | TARGET_SIDE_LOGIC => {
            LANG_ENGLISH
        }
        _ => LANG_ENGLISH,
    }
}

/// Matches `AICenter::IsFriendly(TargetSide side)` in `engine/Poseidon/AI/AICenterStats.cpp`.
///
/// In C++, `0.6` is a `double` literal, so `_friends[side]` is promoted to `f64` before
/// comparison. Out-of-range sides (other than `TFriendly` / `TEnemy`) and `NaN` return `false`.
pub fn ai_center_is_friendly(friends: &[f32], side: i32) -> bool {
    if side == TARGET_SIDE_FRIENDLY {
        return true;
    }
    if side == TARGET_SIDE_ENEMY {
        return false;
    }
    if !(0..TARGET_SIDE_UNKNOWN).contains(&side) {
        return false;
    }
    match friends.get(side as usize) {
        Some(&f) => f64::from(f) >= 0.6_f64,
        None => false,
    }
}

/// Matches `AICenter::IsEnemy(TargetSide side)` in `engine/Poseidon/AI/AICenterStats.cpp`.
///
/// In C++, `0.6` is a `double` literal, so `_friends[side]` is promoted to `f64` before
/// comparison. Out-of-range sides (other than `TFriendly` / `TEnemy`) and `NaN` return `false`.
pub fn ai_center_is_enemy(friends: &[f32], side: i32) -> bool {
    if side == TARGET_SIDE_FRIENDLY {
        return false;
    }
    if side == TARGET_SIDE_ENEMY {
        return true;
    }
    if !(0..TARGET_SIDE_UNKNOWN).contains(&side) {
        return false;
    }
    match friends.get(side as usize) {
        Some(&f) => f64::from(f) < 0.6_f64,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(x: f32, y: f32, z: f32, cost: f32, in_house: bool) -> PathNode {
        PathNode { pos: [x, y, z], cost, in_house }
    }

    #[test]
    fn empty_and_single_node_paths() {
        assert_eq!(find_nearest(&[], [0.0, 0.0, 0.0]), -1);
        assert_eq!(find_next(&[], [0.0, 0.0, 0.0]), 1);
        assert_eq!(cost_at_pos(&[], [0.0, 0.0, 0.0]), 0.0);
        assert_eq!(nearest_pos(&[], [0.0, 0.0, 0.0]), [0.0, 0.0, 0.0]);
        assert_eq!(pos_at_cost(&[], 5.0), [0.0, 0.0, 0.0]);
        assert!(!in_house_at_cost(&[], 5.0));
        assert_eq!(pos_at_cost_point(&[], 5.0, [1.0, 2.0, 3.0]), [0.0, 0.0, 0.0]);
        assert_eq!(speed_at_cost(&[], 5.0, GET_UNACCESSIBLE), 0.0);

        let single = [node(3.0, 1.0, 4.0, 7.5, true)];
        assert_eq!(find_nearest(&single, [0.0, 0.0, 0.0]), 0);
        assert_eq!(find_nearest(&single, [1e6, 0.0, 0.0]), -1);
        assert_eq!(distance(&single, 0, [0.0, 0.0, 0.0]), 0.0);
        assert_eq!(find_next(&single, [0.0, 0.0, 0.0]), 1);
        assert_eq!(cost_at_pos(&single, [0.0, 0.0, 0.0]), 7.5);
        assert_eq!(nearest_pos(&single, [0.0, 0.0, 0.0]), [3.0, 1.0, 4.0]);
        assert_eq!(pos_at_cost(&single, 2.0), [3.0, 1.0, 4.0]);
        assert!(in_house_at_cost(&single, 2.0));
        assert_eq!(pos_at_cost_point(&single, 2.0, [9.0, 9.0, 9.0]), [3.0, 1.0, 4.0]);
        assert_eq!(speed_at_cost(&single, 2.0, GET_UNACCESSIBLE), 0.0);
    }

    #[test]
    fn nearest_and_next_tie_breaking() {
        let nodes = [
            node(0.0, 0.0, 0.0, 0.0, false),
            node(10.0, 0.0, 0.0, 10.0, true),
            node(20.0, 0.0, 0.0, 20.0, true),
        ];
        // Equidistant from node 0 and node 1: FindNearest uses strict >, keeps 0.
        assert_eq!(find_nearest(&nodes, [5.0, 0.0, 0.0]), 0);
        // Equidistant from segment 0 and segment 1 at x=10: FindNext uses >=, picks 1+1=2.
        assert_eq!(find_next(&nodes, [10.0, 0.0, 2.0]), 2);
        assert_eq!(distance(&nodes, 0, [5.0, 0.0, 3.0]), 9.0);
        // Clamped past segment end.
        assert_eq!(distance(&nodes, 0, [-3.0, 0.0, 4.0]), 25.0);
    }

    #[test]
    fn cost_and_pos_interpolation() {
        let nodes = [
            node(0.0, 0.0, 0.0, 0.0, false),
            node(10.0, 0.0, 0.0, 20.0, true),
            node(20.0, 5.0, 0.0, 40.0, true),
        ];
        assert_eq!(cost_at_pos(&nodes, [5.0, 0.0, 1.0]), 10.0);
        assert_eq!(nearest_pos(&nodes, [5.0, 0.0, 1.0]), [5.0, 0.0, 0.0]);
        assert_eq!(pos_at_cost(&nodes, 10.0), [5.0, 0.0, 0.0]);
        // Negative/before-start cost extrapolates from first segment (matching C++).
        assert_eq!(pos_at_cost(&nodes, -10.0), [-5.0, 0.0, 0.0]);
        // Past-end cost returns last node position.
        assert_eq!(pos_at_cost(&nodes, 100.0), [20.0, 5.0, 0.0]);

        assert!(!in_house_at_cost(&nodes, 10.0));
        assert!(in_house_at_cost(&nodes, 30.0));
        assert!(in_house_at_cost(&nodes, 100.0));
    }

    #[test]
    fn pos_at_cost_point_and_degenerate_segments() {
        // Horizontal segment along +X: vertical perpendicular is along +Y.
        let path = [node(0.0, 0.0, 0.0, 0.0, false), node(10.0, 0.0, 0.0, 10.0, false)];
        let p = pos_at_cost_point(&path, 5.0, [5.0, 3.0, 7.0]);
        assert_eq!(p[0], 5.0);
        assert!((p[1] - 3.0).abs() < 1e-6);
        assert_eq!(p[2], 0.0);

        // Coincident nodes trigger SquareSize < 1e-6 singular fallback.
        let coincident = [node(2.0, 3.0, 4.0, 0.0, false), node(2.0, 3.0, 4.0, 5.0, false)];
        assert_eq!(pos_at_cost_point(&coincident, 2.5, [9.0, 8.0, 7.0]), [2.0, 3.0, 4.0]);

        // Vertical segment produces zero plane_normal; matches C++ NaN propagation.
        let vertical = [node(0.0, 0.0, 0.0, 0.0, false), node(0.0, 10.0, 0.0, 10.0, false)];
        let vp = pos_at_cost_point(&vertical, 5.0, [1.0, 5.0, 2.0]);
        assert!(vp[0].is_nan() && vp[1].is_nan() && vp[2].is_nan());
    }

    #[test]
    fn speed_at_cost_edge_cases() {
        let normal = [node(0.0, 0.0, 0.0, 0.0, false), node(10.0, 0.0, 0.0, 5.0, false)];
        let s = speed_at_cost(&normal, 2.5, GET_UNACCESSIBLE);
        assert!((s - 2.0).abs() < 1e-5);

        let unacc_n = [node(0.0, 0.0, 0.0, 0.0, false), node(10.0, 0.0, 0.0, 2e20, false)];
        assert_eq!(speed_at_cost(&unacc_n, 1.0, GET_UNACCESSIBLE), 1.0);
        let unacc_p = [node(0.0, 0.0, 0.0, 2e20, false), node(10.0, 0.0, 0.0, 2e20 + 1.0, false)];
        assert_eq!(speed_at_cost(&unacc_p, 1.0, GET_UNACCESSIBLE), 1.0);
        // Exact threshold is NOT > GET_UNACCESSIBLE.
        let exact = [node(0.0, 0.0, 0.0, 0.0, false), node(10.0, 0.0, 0.0, 1e20, false)];
        assert!(speed_at_cost(&exact, 1.0, GET_UNACCESSIBLE) != 1.0);

        // denom <= 0 returns nom * 100.
        let zero_denom = [node(0.0, 0.0, 0.0, 5.0, false), node(10.0, 0.0, 0.0, 5.0, false)];
        assert!((speed_at_cost(&zero_denom, 5.0, GET_UNACCESSIBLE) - 1000.0).abs() < 1e-2);
        let neg_denom = [node(0.0, 0.0, 0.0, 10.0, false), node(0.0, 0.0, 0.0, 5.0, false)];
        assert_eq!(speed_at_cost(&neg_denom, 5.0, GET_UNACCESSIBLE), 0.0);
    }

    #[test]
    fn campaign_score_points_rounding_and_clamps() {
        assert_eq!(campaign_score_points(100.0, 0.0, 100.0, 200.0), 0);
        assert_eq!(campaign_score_points(200.0, 0.0, 100.0, 200.0), 4);
        assert_eq!(campaign_score_points(500.0, 0.0, 100.0, 200.0), 4);
        assert_eq!(campaign_score_points(0.0, 0.0, 100.0, 200.0), -3);
        assert_eq!(campaign_score_points(-500.0, 0.0, 100.0, 200.0), -3);
        // Halfway ties-to-even (toInt / std::nearbyint).
        assert_eq!(campaign_score_points(112.5, 0.0, 100.0, 200.0), 0); // 0.5 -> 0
        assert_eq!(campaign_score_points(137.5, 0.0, 100.0, 200.0), 2); // 1.5 -> 2
        assert_eq!(campaign_score_points(83.333336, 0.0, 100.0, 200.0), 0); // -0.5 -> 0
    }

    #[test]
    fn build_license_plate_text_frame_cases() {
        let tuning = LicensePlateTextTuning {
            width_scale: 0.8,
            horizontal_offset: -3.0,
            vertical_offset: 0.5,
            surface_offset: 0.01,
            softness: 0.0,
        };
        let frame = build_license_plate_text_frame(
            [1.0, 2.0, 3.0],
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0],
            0.25,
            tuning,
        );
        // right = up x normal = (1, 0, 0), up = normal x right = (0, 1, 0)
        assert!((frame.right[0] - 0.2).abs() < 1e-4);
        assert!(frame.right[1].abs() < 1e-4 && frame.right[2].abs() < 1e-4);
        assert!(frame.up[0].abs() < 1e-4 && (frame.up[1] - 0.25).abs() < 1e-4);
        assert!(frame.up[2].abs() < 1e-4);
        assert!((frame.origin[0] - (1.0 - 0.6)).abs() < 1e-4);
        assert!((frame.origin[1] - (2.0 + 0.125)).abs() < 1e-4);
        assert!((frame.origin[2] - (3.0 - 0.01)).abs() < 1e-4);

        // Zero normal stays zero; cross products stay zero.
        let zero_n = build_license_plate_text_frame(
            [1.0, 2.0, 3.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            1.0,
            tuning,
        );
        assert_eq!(zero_n.right, [0.0, 0.0, 0.0]);
        assert_eq!(zero_n.up, [0.0, 0.0, 0.0]);
        assert_eq!(zero_n.origin, [1.0, 2.0, 3.0]);

        // Collinear normal and model_up produce zero right and up.
        let collinear = build_license_plate_text_frame(
            [4.0, 5.0, 6.0],
            [0.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            2.0,
            tuning,
        );
        assert_eq!(collinear.right, [0.0, 0.0, 0.0]);
        assert_eq!(collinear.up, [0.0, 0.0, 0.0]);
        assert!((collinear.origin[1] - (5.0 - 0.01)).abs() < 1e-4);

        // Zero model_up produces zero right and up.
        let zero_up = build_license_plate_text_frame(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 2.0],
            [0.0, 0.0, 0.0],
            1.5,
            tuning,
        );
        assert_eq!(zero_up.right, [0.0, 0.0, 0.0]);
        assert_eq!(zero_up.up, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn join_unit_numbers_cases() {
        assert_eq!(join_unit_numbers(&[], 0), "");
        assert_eq!(join_unit_numbers(&[], 10), "");
        assert_eq!(join_unit_numbers(&[1, 1, 1], 0), "");
        assert_eq!(join_unit_numbers(&[0, 0, 0, 0], 4), "");
        assert_eq!(join_unit_numbers(&[0, 1, 1, 0, 0, 1, 1, 1], 8), "2, 3, 6, 7, 8");
        assert_eq!(join_unit_numbers(&[1], 1), "1");
        assert_eq!(join_unit_numbers(&[1, 0, 1, 1], 2), "1");
        let many = vec![1_u8; 32];
        let joined = join_unit_numbers(&many, 32);
        assert!(joined.starts_with("1, 2, 3, "));
        assert!(joined.ends_with(", 30, 31, 32"));
        assert_eq!(joined.split(", ").count(), 32);
    }

    #[test]
    fn ai_time_relative_roundtrip_and_edges() {
        let p0 = ai_time_relative_encode(0, 0);
        assert_eq!(p0, 0);
        assert_eq!(ai_time_relative_decode(p0), 0);

        // Positive and negative small deltas preserve exact value and owner.
        for &(delta, owner) in &[
            (1, 5),
            (-1, 63),
            (63, 12),
            (-63, 0),
            (0x40, 3),
            (-0x40, 7),
            (31_536_000, 15),
            (-31_536_000, 42),
            (12345, 64), // owner masked to 6 bits
            (-12345, -1),
        ] {
            let enc = ai_time_relative_encode(delta, owner);
            assert_eq!((enc >> 10) & 0x3f, (owner as u16) & 0x3f);
            let dec = ai_time_relative_decode(enc);
            if (-0x3f..=0x3f).contains(&delta) {
                assert_eq!(dec, delta);
            } else {
                assert_eq!(dec.signum(), delta.signum());
            }
        }
        // Negative full-range mantissa (-64) decodes properly.
        assert_eq!(ai_time_relative_decode(0x40), -64);
        assert_eq!(ai_time_relative_decode(0x40 | (1 << 7)), -64 << 4);
        // i32::MIN uses unsigned magnitude so exponent=7, mantisa=-8 decodes back to i32::MIN.
        let min_enc = ai_time_relative_encode(i32::MIN, 0);
        assert_eq!(min_enc, 1016);
        assert_eq!(ai_time_relative_decode(min_enc), i32::MIN);
    }

    #[test]
    fn exp_and_rank_cases() {
        let table = [0.0_f32, 500.0, 1500.0, 2500.0, 3500.0, 5000.0, 7500.0];
        assert_eq!(exp_for_rank(-1, false, &table), 0.0);
        assert_eq!(exp_for_rank(-10, true, &table), 0.0);
        assert_eq!(exp_for_rank(7, false, &table), f32::MAX);
        assert_eq!(exp_for_rank(99, true, &table), f32::MAX);
        assert_eq!(exp_for_rank(0, false, &table), 0.0);
        assert_eq!(exp_for_rank(2, false, &table), 1500.0);
        assert_eq!(
            exp_for_rank(2, true, &table).to_bits(),
            ((0.8_f64 * 1500.0_f64) as f32).to_bits()
        );
        assert_eq!(exp_for_rank(3, true, &[]), 0.0);

        assert_eq!(rank_from_exp(-100.0, false, &table), 0);
        assert_eq!(rank_from_exp(0.0, false, &table), 0);
        assert_eq!(rank_from_exp(499.9, false, &table), 0);
        assert_eq!(rank_from_exp(500.0, false, &table), 1);
        assert_eq!(rank_from_exp(400.0, true, &table), 1);
        assert_eq!(rank_from_exp(399.9, true, &table), 0);
        assert_eq!(rank_from_exp(7500.0, false, &table), 6);
        assert_eq!(rank_from_exp(100_000.0, true, &table), 6);
        assert_eq!(rank_from_exp(-1.0, false, &[]), 0);
        assert_eq!(rank_from_exp(0.0, false, &[]), 6);
    }

    #[test]
    fn experience_for_destroyed_cost_cases() {
        assert_eq!(experience_for_destroyed_cost(100.0, &[]), 0.0);
        let single = [ExperienceDestroyInfo { max_cost: 100.0, exp: 42.0 }];
        assert_eq!(experience_for_destroyed_cost(0.0, &single), 42.0);
        assert_eq!(experience_for_destroyed_cost(9999.0, &single), 42.0);

        let table = [
            ExperienceDestroyInfo { max_cost: 1000.0, exp: 1.0 },
            ExperienceDestroyInfo { max_cost: 5000.0, exp: 2.0 },
            ExperienceDestroyInfo { max_cost: 20000.0, exp: 3.0 },
            ExperienceDestroyInfo { max_cost: 100000.0, exp: 5.0 },
        ];
        assert_eq!(experience_for_destroyed_cost(-1.0, &table), 1.0);
        assert_eq!(experience_for_destroyed_cost(1000.0, &table), 1.0);
        assert_eq!(experience_for_destroyed_cost(1000.1, &table), 2.0);
        assert_eq!(experience_for_destroyed_cost(5000.0, &table), 2.0);
        assert_eq!(experience_for_destroyed_cost(20000.0, &table), 3.0);
        assert_eq!(experience_for_destroyed_cost(20000.1, &table), 5.0);
        assert_eq!(experience_for_destroyed_cost(999_999.0, &table), 5.0);
    }

    #[test]
    fn ass_step_cost_all_20_directions() {
        const H_SQRT5: f32 = 2.236_067_977_5_f64 as f32;
        const H_SQRT5_4: f32 = (0.25_f64 * H_SQRT5 as f64) as f32;
        const H_SQRT2_2: f32 = (0.5_f64 * std::f32::consts::SQRT_2 as f64) as f32;

        let (cf, ct, m1, m2) = (1.25_f32, 2.5_f32, 3.75_f32, 5.125_f32);
        let knight_expected = (((cf + ct) + m1) + m2) * H_SQRT5_4;
        let straight2_expected = ((f64::from(cf + ct) * 0.5_f64) as f32) + m1;
        let diag_expected = (cf + ct) * H_SQRT2_2;
        let straight1_expected = (f64::from(cf + ct) * 0.5_f64) as f32;

        let knights = [(-2, -1), (-2, 1), (-1, -2), (-1, 2), (1, -2), (1, 2), (2, -1), (2, 1)];
        for (dx, dz) in knights {
            assert_eq!(ass_step_cost(dx, dz, cf, ct, m1, m2).to_bits(), knight_expected.to_bits());
        }
        let straight2 = [(-2, 0), (0, -2), (0, 2), (2, 0)];
        for (dx, dz) in straight2 {
            assert_eq!(
                ass_step_cost(dx, dz, cf, ct, m1, m2).to_bits(),
                straight2_expected.to_bits()
            );
        }
        let diags = [(-1, -1), (-1, 1), (1, -1), (1, 1)];
        for (dx, dz) in diags {
            assert_eq!(ass_step_cost(dx, dz, cf, ct, m1, m2).to_bits(), diag_expected.to_bits());
        }
        let straight1 = [(-1, 0), (0, -1), (0, 1), (1, 0)];
        for (dx, dz) in straight1 {
            assert_eq!(
                ass_step_cost(dx, dz, cf, ct, m1, m2).to_bits(),
                straight1_expected.to_bits()
            );
        }
        // Unused steps leave result as c_from + c_to.
        for (dx, dz) in [(0, 0), (-2, -2), (-2, 2), (2, -2), (2, 2), (5, 5)] {
            assert_eq!(ass_step_cost(dx, dz, cf, ct, m1, m2).to_bits(), (cf + ct).to_bits());
        }
    }

    #[test]
    fn path_planner_heuristic_cases() {
        assert_eq!(path_planner_heuristic(0.0, 0.0).to_bits(), 0.0_f32.to_bits());
        assert_eq!(path_planner_heuristic(3.0, 0.0).to_bits(), 3.0_f32.to_bits());
        assert_eq!(path_planner_heuristic(-3.0, 0.0).to_bits(), 3.0_f32.to_bits());
        assert_eq!(path_planner_heuristic(0.0, -4.5).to_bits(), 4.5_f32.to_bits());
        let diag = path_planner_heuristic(2.0, 2.0);
        let expected_diag = std::f32::consts::SQRT_2 * 2.0_f32;
        assert_eq!(diag.to_bits(), expected_diag.to_bits());
        assert_eq!(
            path_planner_heuristic(1.0, 4.0).to_bits(),
            path_planner_heuristic(-4.0, 1.0).to_bits()
        );
    }

    #[test]
    fn path_planner_segment_dist2_cases() {
        // Point projecting to interior of horizontal segment.
        assert_eq!(
            path_planner_segment_dist2([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [4.0, 5.0, 3.0]),
            9.0
        );
        // Point clamped before start.
        assert_eq!(
            path_planner_segment_dist2([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [-3.0, 0.0, 4.0]),
            25.0
        );
        // Point clamped past end.
        assert_eq!(
            path_planner_segment_dist2([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [13.0, 0.0, 4.0]),
            25.0
        );
        // 3D Y component participates in numerator dot product (matches C++).
        let d = path_planner_segment_dist2([0.0, 0.0, 0.0], [10.0, 10.0, 0.0], [0.0, 5.0, 0.0]);
        // e=(10,10,0), p=(0,5,0), e*p=50, e.SquareSizeXZ=100, t=0.5, nearest=(5,5,0), d=(5,0,0)
        assert_eq!(d, 25.0);
        // Degenerate zero-XZ segment produces NaN.
        let nan_d = path_planner_segment_dist2([1.0, 0.0, 2.0], [1.0, 5.0, 2.0], [1.0, 0.0, 2.0]);
        assert!(nan_d.is_nan());
    }

    #[test]
    fn path_planner_find_best_index_cases() {
        assert_eq!(path_planner_find_best_index(&[], [0.0, 0.0, 0.0]), -1);
        assert_eq!(path_planner_find_best_index(&[[1.0, 0.0, 2.0]], [0.0, 0.0, 0.0]), 0);
        let plan = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [20.0, 0.0, 0.0], [30.0, 0.0, 0.0]];
        // Closest to segment 0 -> plan_index = 0 + 2 = 2.
        assert_eq!(path_planner_find_best_index(&plan, [2.0, 0.0, 1.0]), 2);
        // Closest to segment 1 -> plan_index = 1 + 2 = 3.
        assert_eq!(path_planner_find_best_index(&plan, [15.0, 0.0, 1.0]), 3);
        // Closest to segment 2 -> plan_index = 2 + 2 = 4 -> clamped to 3.
        assert_eq!(path_planner_find_best_index(&plan, [29.0, 0.0, 1.0]), 3);
        // All-NaN distances leave plan_index = -1 + 2 = 1.
        let degen = [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]];
        assert_eq!(path_planner_find_best_index(&degen, [0.0, 0.0, 0.0]), 1);
    }

    #[test]
    fn rank_to_skill_cases() {
        let factor = (1.0_f32 - 0.2_f32) / 6.0_f32;
        assert_eq!(rank_to_skill(RANK_PRIVATE).to_bits(), 0.2_f32.to_bits());
        assert_eq!(rank_to_skill(RANK_COLONEL).to_bits(), (6.0_f32 * factor + 0.2_f32).to_bits());
        assert_eq!(rank_to_skill(3).to_bits(), (3.0_f32 * factor + 0.2_f32).to_bits());
        // Negative and above-colonel ranks are NOT clamped in C++.
        assert_eq!(rank_to_skill(-1).to_bits(), (-factor + 0.2_f32).to_bits());
        assert_eq!(rank_to_skill(-5).to_bits(), (-5.0_f32 * factor + 0.2_f32).to_bits());
        assert_eq!(rank_to_skill(10).to_bits(), (10.0_f32 * factor + 0.2_f32).to_bits());
    }

    #[test]
    fn rotate_arcade_xz_cases() {
        // Zero rotation preserves position and heading.
        let r0 = rotate_arcade_xz(10.0, 20.0, 45.0, 5.0, 5.0, 0.0);
        assert_eq!(r0.x, 10.0);
        assert_eq!(r0.z, 20.0);
        assert_eq!(r0.angle_deg, 45.0);

        // At center, only angle changes.
        let r_center = rotate_arcade_xz(3.0, -4.0, 10.0, 3.0, -4.0, crate::mission::H_PI);
        assert_eq!(r_center.x, 3.0);
        assert_eq!(r_center.z, -4.0);
        assert_eq!(
            r_center.angle_deg.to_bits(),
            ((10.0_f64
                + (180.0_f64 / f64::from(crate::mission::H_PI)) * f64::from(crate::mission::H_PI))
                as f32)
                .to_bits()
        );

        // +90 degree rotation (alpha = H_PI / 2):
        // rot_angle = -pi/2 -> s = -1, c = 0
        // rx = c*dx + (-s)*dz = +dz, rz = s*dx + c*dz = -dx
        let r90 = rotate_arcade_xz(10.0, 0.0, 0.0, 0.0, 0.0, std::f32::consts::FRAC_PI_2);
        assert!(r90.x.abs() < 1e-5);
        assert!((r90.z - (-10.0)).abs() < 1e-5);
        assert!((r90.angle_deg - 90.0).abs() < 1e-4);

        // Out-of-range angle (e.g., > 2*pi and negative) works without clamping.
        let r_big = rotate_arcade_xz(2.0, 3.0, 350.0, 1.0, 1.0, 3.5 * std::f32::consts::PI);
        assert!(r_big.angle_deg > 900.0);
        let r_neg = rotate_arcade_xz(2.0, 3.0, -10.0, 1.0, 1.0, -2.5 * std::f32::consts::PI);
        assert!(r_neg.angle_deg < -400.0);
    }

    #[test]
    fn ai_locker_position_cells_cases() {
        let grid = 3.125_f32;
        let inv_grid = 1.0_f32 / grid;

        let collect = |px: f32, pz: f32, r: f32| {
            let mut cells = Vec::new();
            ai_locker_position_cells(px, pz, r, grid, inv_grid, |cx, cz| cells.push((cx, cz)));
            cells
        };

        // Zero and negative radii always emit the center cell only.
        let cx = round_down(10.0 * inv_grid);
        let cz = round_down(20.0 * inv_grid);
        assert_eq!(collect(10.0, 20.0, 0.0), vec![(cx, cz)]);
        assert_eq!(collect(10.0, 20.0, -5.0), vec![(cx, cz)]);

        // Centered position with radius spanning 1 cell emits center + 4 cardinal neighbors
        // (corners are at sqrt(2)*grid > grid).
        let center_x = (10.0_f32 + 0.5_f32) * grid;
        let center_z = (20.0_f32 + 0.5_f32) * grid;
        let c1 = collect(center_x, center_z, grid + 0.01);
        assert_eq!(c1, vec![(9, 20), (10, 19), (10, 20), (10, 21), (11, 20)]);

        // Negative world coordinates.
        let neg = collect(-1.0, -1.0, 0.0);
        assert_eq!(neg, vec![(round_down(-inv_grid), round_down(-inv_grid))]);

        // Larger radius preserves outer-xx, inner-zz ordering.
        let larger = collect(center_x, center_z, 2.0 * grid + 0.01);
        assert!(larger.contains(&(8, 20)));
        assert!(larger.contains(&(12, 20)));
        assert!(larger
            .windows(2)
            .all(|w| w[0].0 < w[1].0 || (w[0].0 == w[1].0 && w[0].1 < w[1].1)));
    }

    #[test]
    fn ai_locker_item_cell_cases() {
        let range = 16;
        let land = 256;
        assert_eq!(
            ai_locker_item_cell(0, 0, range, land),
            Some(LockerItemCell { x0: 0, z0: 0, x1: 0, z1: 0 })
        );
        assert_eq!(
            ai_locker_item_cell(17, 31, range, land),
            Some(LockerItemCell { x0: 1, z0: 1, x1: 1, z1: 15 })
        );
        let max_coord = range * land - 1;
        assert_eq!(
            ai_locker_item_cell(max_coord, max_coord, range, land),
            Some(LockerItemCell { x0: land - 1, z0: land - 1, x1: range - 1, z1: range - 1 })
        );
        // Out-of-bounds: negative and >= limit.
        assert_eq!(ai_locker_item_cell(-1, 0, range, land), None);
        assert_eq!(ai_locker_item_cell(0, -1, range, land), None);
        assert_eq!(ai_locker_item_cell(range * land, 0, range, land), None);
        assert_eq!(ai_locker_item_cell(0, range * land, range, land), None);
        // Degenerate ranges.
        assert_eq!(ai_locker_item_cell(0, 0, 0, land), None);
        assert_eq!(ai_locker_item_cell(0, 0, -16, land), None);
        assert_eq!(ai_locker_item_cell(0, 0, range, 0), None);
        assert_eq!(ai_locker_item_cell(0, 0, range, -1), None);
        // Wrapping multiplication overflow produces negative limit -> None.
        assert_eq!(ai_locker_item_cell(0, 0, 65536, 65536), None);
    }

    #[test]
    fn ai_target_fading_accuracy_cases() {
        let inv_t = (1.0_f64 / 7200.0_f64) as f32;
        // Cutoff is glob - 7_200_000 - 2_000 = glob - 7_202_000.
        // Strictly before cutoff returns 0.0.
        assert_eq!(ai_target_fading_position_accuracy(10_000_000, 10_000_000 - 7_202_001), 0.0);
        assert_eq!(ai_target_fading_accuracy(10_000_000, 10_000_000 - 7_202_001, 4.0), 0.0);
        // Exactly at cutoff enters calculation and saturates to 0.0.
        assert_eq!(ai_target_fading_position_accuracy(10_000_000, 10_000_000 - 7_202_000), 0.0);
        assert_eq!(ai_target_fading_accuracy(10_000_000, 10_000_000 - 7_202_000, 4.0), 0.0);
        // Within grace window (<= 2s): fade clamps to 1.0.
        assert_eq!(ai_target_fading_position_accuracy(10_000, 10_000), 1.0);
        assert_eq!(ai_target_fading_position_accuracy(10_000, 8_000), 1.0);
        assert_eq!(ai_target_fading_position_accuracy(10_000, 15_000), 1.0); // future time
        assert_eq!(ai_target_fading_accuracy(10_000, 8_000, 3.5), 3.5);
        // Halfway through 7200s window (dt = 1e-3f * 3_602_000 ms).
        let dt_mid = 1e-3_f32 * 3_602_000_f32;
        let mid_fade = saturate(1.0_f32 - (dt_mid - 2.0_f32) * inv_t, 0.0_f32, 1.0_f32);
        assert_eq!(
            ai_target_fading_position_accuracy(4_000_000, 4_000_000 - 3_602_000).to_bits(),
            mid_fade.to_bits()
        );
        assert_eq!(
            ai_target_fading_accuracy(4_000_000, 4_000_000 - 3_602_000, 2.5).to_bits(),
            (2.5_f32 * mid_fade).to_bits()
        );
        // Negative accuracy multiplies by fade.
        assert_eq!(
            ai_target_fading_accuracy(4_000_000, 4_000_000 - 3_602_000, -1.5).to_bits(),
            (-1.5_f32 * mid_fade).to_bits()
        );
        // NaN accuracy: returns 0.0 before cutoff, NaN inside window.
        assert_eq!(ai_target_fading_accuracy(10_000_000, 0, f32::NAN), 0.0);
        assert!(ai_target_fading_accuracy(10_000, 8_000, f32::NAN).is_nan());
    }

    #[test]
    fn ai_exposure_dirty_cells_cases() {
        let inv_grid = 1.0_f32 / 50.0_f32;
        let land_range = 256;
        let land_mask = 255;
        let collect = |x: i32, z: i32, max_range: f32, lr: i32, lm: i32| {
            let mut cells = Vec::new();
            ai_exposure_dirty_cells(x, z, max_range, inv_grid, lr, lm, |j, i| cells.push((j, i)));
            cells
        };

        // Negative maxRange exits early.
        assert!(collect(10, 10, -1.0, land_range, land_mask).is_empty());
        assert!(collect(10, 10, -f32::MAX, land_range, land_mask).is_empty());

        // Zero maxRange: toIntCeil(0.0) = toInt(0.5) = 0 (round-to-even) -> center cell only.
        assert_eq!(collect(10, 20, 0.0, land_range, land_mask), vec![(10, 20)]);

        // Out-of-bounds centers emit nothing.
        assert!(collect(-5, 10, 100.0, land_range, land_mask).is_empty());
        assert!(collect(260, 10, 100.0, land_range, land_mask).is_empty());
        assert!(collect(10, -5, 100.0, land_range, land_mask).is_empty());
        assert!(collect(10, 260, 100.0, land_range, land_mask).is_empty());

        // max_range = 25.0 -> 25 * (1/50) = 0.5 -> toIntCeil(0.5) = toInt(1.0) = 1 (5 cells).
        assert_eq!(
            collect(10, 20, 25.0, land_range, land_mask),
            vec![(10, 19), (9, 20), (10, 20), (11, 20), (10, 21)]
        );

        // Clipped at corner (0, 0) with r = 1.
        assert_eq!(collect(0, 0, 25.0, land_range, land_mask), vec![(0, 0), (1, 0), (0, 1)]);

        // Clipped at max corner (255, 255) with r = 1.
        assert_eq!(
            collect(255, 255, 25.0, land_range, land_mask),
            vec![(255, 254), (254, 255), (255, 255)]
        );

        // Outside grid but radius overlaps edge (x = -1, z = 0, r = 1 -> only (0, 0)).
        assert_eq!(collect(-1, 0, 25.0, land_range, land_mask), vec![(0, 0)]);

        // Verify exact row-major (i outer, j inner) ordering for r = 2 (50 * 0.02 = 1.0 -> ceil 2).
        let r2 = collect(50, 60, 50.0, land_range, land_mask);
        assert_eq!(r2.len(), 13);
        assert!(r2.windows(2).all(|w| w[0].1 < w[1].1 || (w[0].1 == w[1].1 && w[0].0 < w[1].0)));

        // max_range = 125.0 -> 2.5 -> toIntCeil(2.5) = toInt(3.0) = 3 (29 cells).
        let r3 = collect(50, 60, 125.0, land_range, land_mask);
        assert_eq!(r3.len(), 29);
        assert!(r3.windows(2).all(|w| w[0].1 < w[1].1 || (w[0].1 == w[1].1 && w[0].0 < w[1].0)));
    }

    #[test]
    fn ai_map_find_cancel_change_cases() {
        let q = [
            AiTargetChangeKey { id_exact: 10, type_id: 1, erase: false, enemy: true },
            AiTargetChangeKey { id_exact: 20, type_id: 2, erase: false, enemy: false },
            AiTargetChangeKey { id_exact: 10, type_id: 1, erase: true, enemy: true },
        ];
        // Non-erase or null id_exact never cancels.
        assert_eq!(ai_map_find_cancel_change(&q, false, true, 10, 1), -1);
        assert_eq!(ai_map_find_cancel_change(&q, true, true, 0, 1), -1);
        // Empty queue returns -1.
        assert_eq!(ai_map_find_cancel_change(&[], true, true, 10, 1), -1);
        // Matching insert at index 1.
        assert_eq!(ai_map_find_cancel_change(&q, true, false, 20, 2), 1);
        // Mismatched enemy/type stops scan and returns -1.
        assert_eq!(ai_map_find_cancel_change(&q, true, true, 20, 2), -1);
        assert_eq!(ai_map_find_cancel_change(&q, true, false, 20, 99), -1);
        // Most recent entry with id_exact=10 is erase=true -> breaks without matching index 0.
        assert_eq!(ai_map_find_cancel_change(&q, true, true, 10, 1), -1);
        // Unknown id_exact returns -1.
        assert_eq!(ai_map_find_cancel_change(&q, true, true, 999, 1), -1);
    }

    #[test]
    fn ai_center_side_helpers_cases() {
        assert_eq!(ai_center_get_language(TARGET_SIDE_EAST), LANG_CZECH);
        assert_eq!(ai_center_get_language(TARGET_SIDE_WEST), LANG_ENGLISH);
        assert_eq!(ai_center_get_language(TARGET_SIDE_GUERRILA), LANG_ENGLISH);
        assert_eq!(ai_center_get_language(TARGET_SIDE_CIVILIAN), LANG_ENGLISH);
        assert_eq!(ai_center_get_language(TARGET_SIDE_LOGIC), LANG_ENGLISH);
        assert_eq!(ai_center_get_language(TARGET_SIDE_UNKNOWN), LANG_ENGLISH);
        assert_eq!(ai_center_get_language(-1), LANG_ENGLISH);

        // Threshold around 0.6_f64:
        // 0.6_f32 (0x3f19999a) = 0.6000000238418579 >= 0.6_f64
        // next down (0x3f199999) = 0.5999999642372131 < 0.6_f64
        let below = f32::from_bits(0x3f19_9999);
        let at_or_above = 0.6_f32;
        let friends = [below, at_or_above, 0.0_f32, f32::NAN];

        assert!(!ai_center_is_friendly(&friends, TARGET_SIDE_EAST));
        assert!(ai_center_is_enemy(&friends, TARGET_SIDE_EAST));
        assert!(ai_center_is_friendly(&friends, TARGET_SIDE_WEST));
        assert!(!ai_center_is_enemy(&friends, TARGET_SIDE_WEST));
        assert!(!ai_center_is_friendly(&friends, TARGET_SIDE_GUERRILA));
        assert!(ai_center_is_enemy(&friends, TARGET_SIDE_GUERRILA));
        // NaN returns false for both.
        assert!(!ai_center_is_friendly(&friends, TARGET_SIDE_CIVILIAN));
        assert!(!ai_center_is_enemy(&friends, TARGET_SIDE_CIVILIAN));
        // Special sides.
        assert!(ai_center_is_friendly(&friends, TARGET_SIDE_FRIENDLY));
        assert!(!ai_center_is_enemy(&friends, TARGET_SIDE_FRIENDLY));
        assert!(!ai_center_is_friendly(&friends, TARGET_SIDE_ENEMY));
        assert!(ai_center_is_enemy(&friends, TARGET_SIDE_ENEMY));
        // Out-of-range sides return false for both.
        for s in [-1, TARGET_SIDE_UNKNOWN, TARGET_SIDE_LOGIC, 99] {
            assert!(!ai_center_is_friendly(&friends, s));
            assert!(!ai_center_is_enemy(&friends, s));
        }
    }
}
