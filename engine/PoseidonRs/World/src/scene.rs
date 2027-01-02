//! Scene leaf math: alpha sort order, surface draw order, 2D quad corner selection,
//! and indicator angle helpers.
//!
//! Exact ports of:
//! - `engine/Poseidon/World/Scene/AlphaSortOrder.hpp`
//! - `engine/Poseidon/World/Scene/SurfaceDrawOrder.hpp`
//! - `engine/Poseidon/World/Scene/Object2DMapping.hpp`
//! - `engine/Poseidon/World/Scene/Indicator.cpp`

use std::f32::consts::PI;

use poseidon_core::math::{saturate, Vector3};

/// `Poseidon::Foundation::HPi` (`H_PI`).
const H_PI: f32 = PI;

/// `Poseidon::SurfaceDraw::SurfaceOrder::Road`.
pub const SURFACE_ORDER_ROAD: i32 = 1;

/// `Poseidon::SurfaceDraw::SurfaceOrder::Decal`.
pub const SURFACE_ORDER_DECAL: i32 = 2;

/// Sort key for the on-surface draw queue, matching `Poseidon::SurfaceDraw::SurfaceDrawKey`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurfaceDrawKey {
    pub pass_order: i32,
    pub shape: u64,
    pub distance2: f32,
}

/// Selected vertex indices for a 2D quad, matching `Poseidon::Object2DQuadCorners`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Object2DQuadCorners {
    pub bottom_left: i32,
    pub bottom_right: i32,
    pub top_left: i32,
    pub top_right: i32,
}

/// Hour and minute hand rotation angles returned by [`indicator_watch_angles`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WatchAngles {
    pub hour: f32,
    pub minute: f32,
}

/// Exact port of `Poseidon::AlphaSort::AlphaObjectDepth`.
#[inline]
pub fn alpha_object_depth(centre_z: f32, radius: f32) -> f32 {
    centre_z + radius
}

/// Exact port of `Poseidon::AlphaSort::CompareAlphaDepth`.
///
/// Returns `-1` if `a` is farther than `b` (`a` is drawn first), `+1` if closer, `0` otherwise.
#[inline]
pub fn compare_alpha_depth(z_coord_a: f32, z_coord_b: f32) -> i32 {
    if z_coord_a > z_coord_b {
        -1
    } else if z_coord_a < z_coord_b {
        1
    } else {
        0
    }
}

/// Exact port of `Poseidon::SurfaceDraw::SurfacePassOrder`.
#[inline]
pub fn surface_pass_order(is_transient_decal: bool) -> i32 {
    if is_transient_decal {
        SURFACE_ORDER_DECAL
    } else {
        SURFACE_ORDER_ROAD
    }
}

/// Exact port of `Poseidon::SurfaceDraw::CompareSurfaceDraw`.
///
/// Strict-weak ordering: `pass_order` ascending, then `shape` ascending, then `distance2`
/// descending (back-to-front within a shape).
#[inline]
pub fn compare_surface_draw(a: &SurfaceDrawKey, b: &SurfaceDrawKey) -> i32 {
    if a.pass_order != b.pass_order {
        return if a.pass_order < b.pass_order { -1 } else { 1 };
    }
    if a.shape != b.shape {
        return if a.shape < b.shape { -1 } else { 1 };
    }
    if a.distance2 != b.distance2 {
        return if a.distance2 > b.distance2 { -1 } else { 1 };
    }
    0
}

fn nearest_unused_object_2d_vertex(
    target_x: f32,
    target_y: f32,
    positions: &[Vector3],
    vertices: &[i32; 4],
    used: &mut [bool; 4],
) -> i32 {
    let mut best_dist = 1e30_f32;
    let mut best_slot = 0usize;
    for slot in 0..4 {
        if used[slot] {
            continue;
        }
        let pos = positions[vertices[slot] as usize];
        let dx = pos.x - target_x;
        let dy = pos.y - target_y;
        let dist = dx * dx + dy * dy;
        if dist < best_dist {
            best_dist = dist;
            best_slot = slot;
        }
    }
    used[best_slot] = true;
    vertices[best_slot]
}

/// Exact port of `Poseidon::SelectObject2DQuadCorners`.
///
/// Returns [`Object2DQuadCorners::default()`] if any index in `vertices` is negative or out of
/// bounds for `positions`.
pub fn select_object_2d_quad_corners(
    positions: &[Vector3],
    vertices: &[i32; 4],
) -> Object2DQuadCorners {
    for &idx in vertices {
        if idx < 0 || (idx as usize) >= positions.len() {
            return Object2DQuadCorners::default();
        }
    }

    let p0 = positions[vertices[0] as usize];
    let mut min_x = p0.x;
    let mut max_x = min_x;
    let mut min_y = p0.y;
    let mut max_y = min_y;

    for &idx in &vertices[1..] {
        let pos = positions[idx as usize];
        if pos.x < min_x {
            min_x = pos.x;
        }
        if pos.x > max_x {
            max_x = pos.x;
        }
        if pos.y < min_y {
            min_y = pos.y;
        }
        if pos.y > max_y {
            max_y = pos.y;
        }
    }

    let mut used = [false; 4];
    Object2DQuadCorners {
        bottom_left: nearest_unused_object_2d_vertex(min_x, min_y, positions, vertices, &mut used),
        bottom_right: nearest_unused_object_2d_vertex(max_x, min_y, positions, vertices, &mut used),
        top_left: nearest_unused_object_2d_vertex(min_x, max_y, positions, vertices, &mut used),
        top_right: nearest_unused_object_2d_vertex(max_x, max_y, positions, vertices, &mut used),
    }
}

/// Exact port of the angle computation shared by `Indicator::SetValue` and
/// `Indicator::GetRotationForValue`.
#[inline]
pub fn indicator_angle(value: f32, min_value: f32, inv_values_range: f32, full_angle: f32) -> f32 {
    let coef = saturate((value - min_value) * inv_values_range, 0.0_f32, 1.0_f32);
    coef * full_angle
}

/// Exact port of the hour/minute angle computation in `IndicatorWatch::SetTime`.
///
/// Matches C++ `double` promotion for `4.0`, `2.0`, `24.0`, `1.0` combined with `float` `H_PI`
/// and `time_of_day`.
#[inline]
pub fn indicator_watch_angles(mut time_of_day: f32, reversed: bool) -> WatchAngles {
    if f64::from(time_of_day) >= 1.0_f64 {
        time_of_day -= 1.0_f32;
    }

    let mut hour = (4.0_f64 * f64::from(H_PI) * f64::from(time_of_day)) as f32;
    if reversed {
        hour = -hour;
    }

    let frac = ((24.0_f64 * f64::from(time_of_day)) % 1.0_f64) as f32;
    let mut minute = (2.0_f64 * f64::from(H_PI) * f64::from(frac)) as f32;
    if reversed {
        minute = -minute;
    }

    WatchAngles { hour, minute }
}

/// Read a value from the 1024-entry random lookup table, masking the index to `0..=0x3ff`.
#[inline]
fn random_table_value(random_table: &[f32; 1024], seed: i32) -> f64 {
    f64::from(random_table[(seed as usize) & 0x3ff])
}

/// Exact port of the per-vertex randomization in `Shape::MakeDestroyed` (`ObjTrash.cpp`).
///
/// Preserves the C++ operator precedence quirk where `+` binds tighter than `&`:
/// `toIntFloor(pos[0] + pos[1] + pos[2]) & (0x3ff + seed)`.
///
/// Also preserves C++ `double` promotion for the float/double literals `0.2`, `0.5`, `0.1`,
/// `0.25`, and `0.55` before narrowing back to `f32`.
#[inline]
pub fn make_destroyed_vertex(
    pos: [f32; 3],
    y_offset: f32,
    seed: i32,
    coef: f32,
    random_table: &[f32; 1024],
) -> [f32; 3] {
    let mut y_factor = pos[1] + y_offset;
    if y_factor < 0.1_f64 as f32 {
        y_factor = 0.1_f64 as f32;
    }
    let i_seed =
        crate::terrain::to_int_floor((pos[0] + pos[1]) + pos[2]) & 0x3ff_i32.wrapping_add(seed);
    let r0 = random_table_value(random_table, i_seed);
    let r1 = random_table_value(random_table, i_seed.wrapping_add(1));
    let r2 = random_table_value(random_table, i_seed.wrapping_add(2));
    let r3 = random_table_value(random_table, i_seed.wrapping_add(3));
    let yf = f64::from(y_factor);
    let cf = f64::from(coef);
    let y = (((1.0_f64 - r0 * 0.2_f64 * cf) * yf + (r1 - 0.5_f64) * 0.1_f64 * cf)
        - f64::from(y_offset)) as f32;
    let x = (f64::from(pos[0]) + (r2 - 0.5_f64) * yf * 0.25_f64 * cf) as f32;
    let z = (f64::from(pos[2]) + (r3 - 0.5_f64) * yf * 0.55_f64 * cf) as f32;
    [x, y, z]
}

/// Exact port of the per-vertex randomization in `Shape::MakeTreeDestroyed` (`ObjTrash.cpp`).
///
/// Preserves the C++ operator precedence quirk where `+` binds tighter than `&`:
/// `toIntFloor(pos[0] + pos[1] + pos[2]) & (0x3ff + seed)`.
///
/// Also preserves C++ `double` promotion for the literals `0.1`, `0.05`, `0.5`, `0.25`, `0.55`,
/// and `0.2` before narrowing back to `f32`.
#[inline]
pub fn make_tree_destroyed_vertex(
    pos: [f32; 3],
    y_offset: f32,
    seed: i32,
    coef: f32,
    random_table: &[f32; 1024],
) -> [f32; 3] {
    let mut y_factor = pos[1] + y_offset;
    if y_factor < 0.1_f64 as f32 {
        y_factor = 0.1_f64 as f32;
    }
    let i_seed =
        crate::terrain::to_int_floor((pos[0] + pos[1]) + pos[2]) & 0x3ff_i32.wrapping_add(seed);
    let r0 = random_table_value(random_table, i_seed);
    let r1 = random_table_value(random_table, i_seed.wrapping_add(1));
    let r2 = random_table_value(random_table, i_seed.wrapping_add(2));
    let r3 = random_table_value(random_table, i_seed.wrapping_add(3));
    let r4 = random_table_value(random_table, i_seed.wrapping_add(4));
    let yf = f64::from(y_factor);
    let cf = f64::from(coef);
    let y = (((r0 * 0.1_f64 + 0.05_f64) * yf + (r1 - 0.5_f64) * 0.05_f64 * cf)
        - f64::from(y_offset)) as f32;
    let mut x = (f64::from(pos[0]) + (r2 - 0.5_f64) * yf * 0.25_f64 * cf) as f32;
    let z = (f64::from(pos[2]) + (r3 - 0.5_f64) * yf * 0.55_f64 * cf) as f32;
    x = (f64::from(x) + (1.0_f64 - r4 * 0.2_f64 * cf) * yf) as f32;
    [x, y, z]
}

/// Exact port of the land-clip flag update in `Shape::MakeDestroyed` / `Shape::MakeTreeDestroyed`.
#[inline]
pub fn clip_land_keep_flags(clip: u32, land_mask: u32, land_keep: u32) -> u32 {
    (clip & !land_mask) | land_keep
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_sort_ordering() {
        assert_eq!(alpha_object_depth(10.0, 2.5), 12.5);
        assert_eq!(alpha_object_depth(-3.0, 3.0), 0.0);
        assert_eq!(compare_alpha_depth(20.0, 10.0), -1);
        assert_eq!(compare_alpha_depth(5.0, 10.0), 1);
        assert_eq!(compare_alpha_depth(10.0, 10.0), 0);
        // NaN compares equal (returns 0).
        assert_eq!(compare_alpha_depth(f32::NAN, 1.0), 0);
    }

    #[test]
    fn surface_draw_ordering() {
        assert_eq!(surface_pass_order(false), SURFACE_ORDER_ROAD);
        assert_eq!(surface_pass_order(true), SURFACE_ORDER_DECAL);

        let road_near = SurfaceDrawKey { pass_order: 1, shape: 100, distance2: 1.0 };
        let road_far = SurfaceDrawKey { pass_order: 1, shape: 100, distance2: 50.0 };
        let road_other_shape = SurfaceDrawKey { pass_order: 1, shape: 200, distance2: 1.0 };
        let decal_near = SurfaceDrawKey { pass_order: 2, shape: 50, distance2: 0.0 };

        assert_eq!(compare_surface_draw(&road_near, &decal_near), -1);
        assert_eq!(compare_surface_draw(&decal_near, &road_near), 1);
        assert_eq!(compare_surface_draw(&road_near, &road_other_shape), -1);
        assert_eq!(compare_surface_draw(&road_far, &road_near), -1);
        assert_eq!(compare_surface_draw(&road_near, &road_far), 1);
        assert_eq!(compare_surface_draw(&road_near, &road_near), 0);
    }

    #[test]
    fn quad_corners_axis_aligned_and_degenerate() {
        let positions = [
            Vector3::new(10.0, 20.0, 0.0), // 0: topRight
            Vector3::new(0.0, 20.0, 0.0),  // 1: topLeft
            Vector3::new(10.0, 0.0, 0.0),  // 2: bottomRight
            Vector3::new(0.0, 0.0, 0.0),   // 3: bottomLeft
        ];
        let verts = [0, 1, 2, 3];
        let c = select_object_2d_quad_corners(&positions, &verts);
        assert_eq!(
            c,
            Object2DQuadCorners { bottom_left: 3, bottom_right: 2, top_left: 1, top_right: 0 }
        );

        // Degenerate: all vertices identical -> picks slots 0,1,2,3 in order.
        let same = [Vector3::new(1.0, 1.0, 0.0); 4];
        let c_same = select_object_2d_quad_corners(&same, &[0, 1, 2, 3]);
        assert_eq!(
            c_same,
            Object2DQuadCorners { bottom_left: 0, bottom_right: 1, top_left: 2, top_right: 3 }
        );

        // Out-of-bounds index safely returns default.
        assert_eq!(
            select_object_2d_quad_corners(&positions, &[0, 1, 2, 9]),
            Object2DQuadCorners::default()
        );
        assert_eq!(
            select_object_2d_quad_corners(&positions, &[-1, 1, 2, 3]),
            Object2DQuadCorners::default()
        );
    }

    #[test]
    fn indicator_and_watch_angles() {
        assert_eq!(indicator_angle(0.0, 0.0, 0.01, 2.0), 0.0);
        assert_eq!(indicator_angle(50.0, 0.0, 0.01, 2.0), 1.0);
        assert_eq!(indicator_angle(200.0, 0.0, 0.01, 2.0), 2.0);
        assert_eq!(indicator_angle(-50.0, 0.0, 0.01, 2.0), 0.0);

        let w0 = indicator_watch_angles(0.0, false);
        assert_eq!(w0.hour, 0.0);
        assert_eq!(w0.minute, 0.0);

        let w1 = indicator_watch_angles(1.0, false);
        assert_eq!(w1.hour, 0.0);
        assert_eq!(w1.minute, 0.0);

        let w_rev = indicator_watch_angles(0.25, true);
        let w_fwd = indicator_watch_angles(0.25, false);
        assert_eq!(w_rev.hour, -w_fwd.hour);
        assert_eq!(w_rev.minute, -w_fwd.minute);
    }

    #[test]
    fn make_destroyed_vertex_edges() {
        let mut table = [0.5_f32; 1024];
        // With all 0.5 values: r1-0.5 == 0, r2-0.5 == 0, r3-0.5 == 0.
        let pos = [1.0_f32, 2.0_f32, 3.0_f32];
        let out = make_destroyed_vertex(pos, 0.5, 7, 1.0, &table);
        assert_eq!(out[0], 1.0);
        assert_eq!(out[2], 3.0);
        let expected_y = ((1.0_f64 - 0.5_f64 * 0.2_f64 * 1.0_f64) * 2.5_f64 - 0.5_f64) as f32;
        assert_eq!(out[1].to_bits(), expected_y.to_bits());

        // yFactor clamped to 0.1 when pos[1] + y_offset < 0.1.
        let low = make_destroyed_vertex([0.0, -5.0, 0.0], 1.0, 0, 0.0, &table);
        assert_eq!(low[1].to_bits(), (((0.1_f64 as f32 as f64) - 1.0_f64) as f32).to_bits());

        // Verify C++ precedence quirk: i_seed = toIntFloor(sum) & (0x3ff + seed).
        // For pos = [1024.0, 0.0, 0.0], sum = 1024.0, toIntFloor = 1024.
        // With seed = 1: 0x3ff + 1 = 0x400, so 1024 & 0x400 = 1024 (wraps to index 0).
        // (If & bound tighter: (1024 & 0x3ff) + 1 = 1 -> index 1.)
        table[0] = 0.25;
        table[1] = 0.75;
        let quirk = make_destroyed_vertex([1024.0, 1.0, 0.0], 0.0, 1, 1.0, &table);
        let expected_quirk_y =
            ((1.0_f64 - 0.25_f64 * 0.2_f64) * 1.0_f64 + (0.75_f64 - 0.5_f64) * 0.1_f64) as f32;
        assert_eq!(quirk[1].to_bits(), expected_quirk_y.to_bits());
    }

    #[test]
    fn make_tree_destroyed_vertex_edges() {
        let mut table = [0.5_f32; 1024];
        let pos = [1.0_f32, 2.0_f32, 3.0_f32];
        let out = make_tree_destroyed_vertex(pos, 0.0, 0, 1.0, &table);
        let expected_y = ((0.5_f64 * 0.1_f64 + 0.05_f64) * 2.0_f64) as f32;
        let expected_x = (1.0_f64 + (1.0_f64 - 0.5_f64 * 0.2_f64) * 2.0_f64) as f32;
        assert_eq!(out[1].to_bits(), expected_y.to_bits());
        assert_eq!(out[0].to_bits(), expected_x.to_bits());
        assert_eq!(out[2], 3.0);

        // Verify r4 slot (i_seed + 4) affects x.
        table.fill(0.0);
        // sum = 0.5 -> toIntFloor(0.5) = toInt(0.0) = 0, i_seed = 0.
        table[4] = 1.0;
        let out4 = make_tree_destroyed_vertex([0.5, 1.0, -1.0], 0.0, 0, 1.0, &table);
        let x1 = (0.5_f64 + (0.0_f64 - 0.5_f64) * 1.0_f64 * 0.25_f64 * 1.0_f64) as f32;
        let x2 = (f64::from(x1) + (1.0_f64 - 1.0_f64 * 0.2_f64 * 1.0_f64) * 1.0_f64) as f32;
        assert_eq!(out4[0].to_bits(), x2.to_bits());
    }

    #[test]
    fn clip_land_keep_flags_edges() {
        const MASK: u32 = 0x0f00;
        const KEEP: u32 = 0x0800;
        assert_eq!(clip_land_keep_flags(0x0000, MASK, KEEP), 0x0800);
        assert_eq!(clip_land_keep_flags(0x0300, MASK, KEEP), 0x0800);
        assert_eq!(clip_land_keep_flags(0x1f03, MASK, KEEP), 0x1803);
        assert_eq!(clip_land_keep_flags(0xffff_ffff, MASK, KEEP), 0xffff_f8ff);
    }
}
