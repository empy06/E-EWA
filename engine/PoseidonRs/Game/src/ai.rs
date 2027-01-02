//! AI leaf math: `Path` steering queries and `AIStatsCampaign` score calculation.
//!
//! Exact bit-for-bit ports of:
//! - `engine/Poseidon/AI/Path/PathSteer.cpp`
//! - `engine/Poseidon/AI/AICenterStats.cpp` (`AIStatsCampaign::Update`)

use poseidon_core::math::{round, saturate, Vector3};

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
}
