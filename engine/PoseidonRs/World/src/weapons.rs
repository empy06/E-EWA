//! Weapons and ballistics leaf math: `RecoilFunction` and `Dammage` calculations.
//!
//! Exact bit-for-bit ports of leaf math from:
//! - `engine/Poseidon/World/Entities/Weapons/Recoil.{hpp,cpp}`
//! - `engine/Poseidon/World/Entities/Weapons/Dammage.cpp`

use poseidon_core::math::{at_most, larger, saturate, Matrix3, Matrix4, Vector3};

/// A single keyframe in a [`RecoilFunction`] queue, matching `Poseidon::RecoilItem`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RecoilItem {
    pub time: f32,
    pub mat: Matrix4,
}

/// Force-feedback ramp descriptor, matching `Poseidon::RecoilFFRamp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RecoilFFRamp {
    pub start_time: f32,
    pub duration: f32,
    pub beg_amplitude: f32,
    pub end_amplitude: f32,
}

/// Element-wise `Matrix4 * float`, matching `Matrix4P::SetMultiply(const Matrix4P&, float)`.
#[inline]
fn mat4_mul_f32(a: Matrix4, b: f32) -> Matrix4 {
    Matrix4 {
        orientation: Matrix3 {
            aside: a.orientation.aside * b,
            up: a.orientation.up * b,
            direction: a.orientation.direction * b,
        },
        position: a.position * b,
    }
}

/// Element-wise `Matrix4 + Matrix4`, matching `Matrix4P::operator+`.
#[inline]
fn mat4_add(a: Matrix4, b: Matrix4) -> Matrix4 {
    Matrix4 {
        orientation: Matrix3 {
            aside: a.orientation.aside + b.orientation.aside,
            up: a.orientation.up + b.orientation.up,
            direction: a.orientation.direction + b.orientation.direction,
        },
        position: a.position + b.position,
    }
}

/// `dst += a * b`, matching `Matrix4P::AddMultiply(const Matrix4P&, float)`.
#[inline]
fn mat4_add_mul(dst: &mut Matrix4, a: Matrix4, b: f32) {
    dst.orientation.aside += a.orientation.aside * b;
    dst.orientation.up += a.orientation.up * b;
    dst.orientation.direction += a.orientation.direction * b;
    dst.position += a.position * b;
}

/// Build a [`RecoilItem`] from `(prev_time, time, offset, angle)`,
/// matching `RecoilFunction::AddItem(float, float, float)`.
pub fn recoil_make_item(prev_time: Option<f32>, time: f32, offset: f32, angle: f32) -> RecoilItem {
    let t = match prev_time {
        Some(prev) => time + prev,
        None => time,
    };
    let mat = Matrix4 {
        orientation: Matrix3::rotation_x(-angle),
        position: Vector3::new(0.0, 0.0, -offset),
    };
    RecoilItem { time: t, mat }
}

/// `b = a * b` computed in place row-by-row, matching `Matrix4P::SetMultiply(a, b)` when `this == &b`
/// in `engine/Poseidon/Foundation/Math/Math3DP.cpp`.
#[inline]
fn mat4_set_multiply_in_place_rhs(a: Matrix4, b: &mut Matrix4) {
    let a_cols = [
        [a.orientation.aside.x, a.orientation.aside.y, a.orientation.aside.z],
        [a.orientation.up.x, a.orientation.up.y, a.orientation.up.z],
        [a.orientation.direction.x, a.orientation.direction.y, a.orientation.direction.z],
    ];
    let mut b_cols = [
        [b.orientation.aside.x, b.orientation.aside.y, b.orientation.aside.z],
        [b.orientation.up.x, b.orientation.up.y, b.orientation.up.z],
        [b.orientation.direction.x, b.orientation.direction.y, b.orientation.direction.z],
    ];
    for i in 0..3 {
        for b_col in &mut b_cols {
            b_col[i] = a_cols[0][i] * b_col[0] + a_cols[1][i] * b_col[1] + a_cols[2][i] * b_col[2];
        }
    }
    let a_pos = [a.position.x, a.position.y, a.position.z];
    let mut b_pos = [b.position.x, b.position.y, b.position.z];
    for i in 0..3 {
        b_pos[i] =
            a_cols[0][i] * b_pos[0] + a_cols[1][i] * b_pos[1] + a_cols[2][i] * b_pos[2] + a_pos[i];
    }
    b.orientation.aside = Vector3::new(b_cols[0][0], b_cols[0][1], b_cols[0][2]);
    b.orientation.up = Vector3::new(b_cols[1][0], b_cols[1][1], b_cols[1][2]);
    b.orientation.direction = Vector3::new(b_cols[2][0], b_cols[2][1], b_cols[2][2]);
    b.position = Vector3::new(b_pos[0], b_pos[1], b_pos[2]);
}

/// Apply recoil queue interpolation at `time` to `mat` with blend `factor`,
/// matching `RecoilFunction::ApplyRecoil(float, Matrix4&, float)`.
pub fn recoil_apply(queue: &[RecoilItem], time: f32, mat: &mut Matrix4, factor: f32) {
    if queue.len() <= 1 {
        return;
    }
    let mut prev = 0usize;
    while prev < queue.len() - 1 {
        if time < queue[prev + 1].time {
            break;
        }
        prev += 1;
    }
    if prev >= queue.len() - 1 {
        return;
    }
    let prev_item = &queue[prev];
    let next_item = &queue[prev + 1];
    let delta = next_item.time - prev_item.time;
    let p_factor = (time - prev_item.time) / delta;
    let mut res = mat4_mul_f32(prev_item.mat, 1.0_f32 - p_factor);
    mat4_add_mul(&mut res, next_item.mat, p_factor);
    if factor < 1.0_f32 {
        let lhs = mat4_mul_f32(res * *mat, factor);
        let rhs = mat4_mul_f32(*mat, 1.0_f32 - factor);
        *mat = mat4_add(lhs, rhs);
    } else {
        mat4_set_multiply_in_place_rhs(res, mat);
    }
}

/// Compute the X rotation angle of recoil at `time`,
/// matching `RecoilFunction::GetRecoilRotX(float)`.
pub fn recoil_get_rot_x(queue: &[RecoilItem], time: f32) -> f32 {
    let mut mat = Matrix4::IDENTITY;
    recoil_apply(queue, time, &mut mat, 1.0_f32);
    mat.orientation.direction.y.atan2(mat.orientation.direction.z)
}

/// Return `(time, amplitude)` for force-feedback edge `index`,
/// matching `RecoilFunction::GetFFEdge(int, float&, float&)`.
pub fn recoil_get_ff_edge(queue: &[RecoilItem], index: usize) -> (f32, f32) {
    if index >= queue.len() {
        let time = queue.last().map_or(0.0_f32, |item| item.time);
        return (time, 0.0_f32);
    }
    let item = &queue[index];
    let amplitude = item.mat.orientation.direction.y.atan2(item.mat.orientation.direction.z);
    (item.time, amplitude)
}

/// Fill force-feedback ramp at `index`,
/// matching `RecoilFunction::GetFFRamp(int, RecoilFFRamp&)`.
pub fn recoil_get_ff_ramp(queue: &[RecoilItem], index: usize) -> (bool, RecoilFFRamp) {
    if index >= queue.len() {
        let start_time = queue.last().map_or(0.0_f32, |item| item.time);
        return (
            false,
            RecoilFFRamp {
                start_time,
                duration: 1000.0_f32,
                beg_amplitude: 0.0_f32,
                end_amplitude: 0.0_f32,
            },
        );
    }
    let (start_time, beg_amplitude) = recoil_get_ff_edge(queue, index);
    let (end_time, end_amplitude) = recoil_get_ff_edge(queue, index + 1);
    (
        true,
        RecoilFFRamp { start_time, duration: end_time - start_time, beg_amplitude, end_amplitude },
    )
}

/// Return whether the recoil queue has terminated at `time`,
/// matching `RecoilFunction::GetTerminated(float)`.
pub fn recoil_get_terminated(queue: &[RecoilItem], time: f32) -> bool {
    if queue.len() <= 1 {
        return true;
    }
    queue[queue.len() - 1].time <= time
}

/// Distance falloff function, matching `CalcDammage(float, float)` in `Dammage.cpp`.
pub fn calc_damage(distance2: f32, val_range2: f32) -> f32 {
    if distance2 <= val_range2 {
        1.0_f32
    } else {
        (val_range2 * val_range2) / (distance2 * distance2)
    }
}

/// Direct damage effective range from `Object::DirectDammage`:
/// `float valRange = sqrt(val) * 0.27;`.
pub fn calc_direct_damage_range(val: f32) -> f32 {
    (f64::from(val.sqrt()) * 0.27_f64) as f32
}

/// Direct damage average applied to an object in `Object::DoDammage`.
/// Returns `0.0` when `avgDammage <= 1e-3`.
pub fn calc_direct_avg_damage(val: f32, val_range: f32, obj_radius: f32) -> f32 {
    let effective_range =
        if val_range == 0.0_f32 { at_most(2.0_f32 * val, obj_radius) } else { -val_range };
    let ratio = effective_range / obj_radius;
    let avg_damage = val * (ratio * ratio);
    if f64::from(avg_damage) > 1e-3_f64 {
        avg_damage
    } else {
        0.0_f32
    }
}

/// Indirect damage average applied to an object in `Object::DoDammage`.
/// Returns `0.0` when `minDammage * val <= 1e-3` or `avgDammage <= 1e-3`.
pub fn calc_indirect_avg_damage(
    val: f32,
    val_range: f32,
    obj_radius: f32,
    dist2_to_center: f32,
) -> f32 {
    let dist_to_center = dist2_to_center.sqrt();
    let min_dist = larger(dist_to_center - obj_radius, 0.0_f32);
    let val_range2 = val_range * val_range;

    let min_damage = calc_damage(min_dist * min_dist, val_range2);
    if f64::from(min_damage * val) <= 1e-3_f64 {
        return 0.0_f32;
    }
    let mid_dist = dist_to_center;
    let max_dist = dist_to_center + obj_radius;
    let mid_damage = calc_damage(mid_dist * mid_dist, val_range2);
    let max_damage = calc_damage(max_dist * max_dist, val_range2);

    let avg_damage =
        (f64::from(min_damage + mid_damage + max_damage) * (0.33_f64 * f64::from(val))) as f32;
    if f64::from(avg_damage) > 1e-3_f64 {
        avg_damage
    } else {
        0.0_f32
    }
}

/// Repair damage region total, matching `DammageRegions::Repair(float)`.
pub fn damage_regions_repair(total_damage: f32, amount: f32) -> f32 {
    saturate(total_damage - amount, 0.0_f32, 1.0_f32)
}

/// Select a sound index from probabilities, matching `RandomSound::SelectSound(float)` in
/// `engine/Poseidon/World/Entities/Weapons/Weapons.cpp`.
///
/// Returns `-1` when `probs` is empty; otherwise iterates `i` in `0..n-1`, subtracting `probs[i]`
/// from `probab` and returning `i` as soon as `probab <= 0.0`. If no earlier index triggers,
/// returns `n - 1`.
pub fn select_random_sound_index(probs: &[f32], mut probab: f32) -> i32 {
    if probs.is_empty() {
        return -1;
    }
    let last = probs.len() - 1;
    for (i, &p) in probs[..last].iter().enumerate() {
        probab -= p;
        if probab <= 0.0_f32 {
            return i as i32;
        }
    }
    last as i32
}

/// `DestructType::DestructTree` enum value from `engine/Poseidon/World/Scene/Object.hpp`.
pub const DESTRUCT_TREE: i32 = 3;
/// `DestructType::DestructTent` enum value from `engine/Poseidon/World/Scene/Object.hpp`.
pub const DESTRUCT_TENT: i32 = 4;

/// Matches `Object::HasGeometry()` in `engine/Poseidon/World/Entities/Weapons/Dammage.cpp`.
#[inline]
pub fn damage_has_geometry(is_destroyed: bool, destr_type: i32) -> bool {
    if !is_destroyed {
        return true;
    }
    destr_type != DESTRUCT_TREE && destr_type != DESTRUCT_TENT
}

/// Change-threshold and action decision for `Object::SetTotalDammage` and
/// `Object::SetTotalDammageValue` in `engine/Poseidon/World/Entities/Weapons/Dammage.cpp`.
///
/// Returns `0` (ignore), `1` (set), or `2` (clear).
#[inline]
pub fn damage_set_total_action(current: f32, val: f32) -> i32 {
    if f64::from((val - current).abs()) < 1e-6_f64 {
        0
    } else if val > 0.0_f32 {
        1
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_queue() -> Vec<RecoilItem> {
        let mut q = vec![RecoilItem { time: 0.0, mat: Matrix4::IDENTITY }];
        let a = recoil_make_item(Some(q[0].time), 0.1, 0.05, 0.2);
        q.push(a);
        let b = recoil_make_item(Some(q[1].time), 0.3, 0.0, 0.0);
        q.push(b);
        q
    }

    #[test]
    fn recoil_empty_and_single() {
        let empty: [RecoilItem; 0] = [];
        let single = [RecoilItem { time: 0.2, mat: Matrix4::IDENTITY }];

        assert!(recoil_get_terminated(&empty, -1.0));
        assert!(recoil_get_terminated(&single, 0.0));
        assert_eq!(recoil_get_ff_edge(&empty, 0), (0.0, 0.0));
        assert_eq!(recoil_get_ff_edge(&single, 1), (0.2, 0.0));

        let (ok, ramp) = recoil_get_ff_ramp(&empty, 0);
        assert!(!ok);
        assert_eq!(ramp.start_time, 0.0);
        assert_eq!(ramp.duration, 1000.0);

        let mut m = Matrix4::IDENTITY;
        recoil_apply(&single, 0.1, &mut m, 0.5);
        assert_eq!(m, Matrix4::IDENTITY);
    }

    #[test]
    fn recoil_interpolate_and_factor() {
        let q = sample_queue();
        assert!(!recoil_get_terminated(&q, 0.0));
        assert!(!recoil_get_terminated(&q, 0.399));
        assert!(recoil_get_terminated(&q, 0.4));
        assert!(recoil_get_terminated(&q, 1.0));

        let mut m_full = Matrix4::IDENTITY;
        recoil_apply(&q, 0.05, &mut m_full, 1.0);
        let mut m_half = Matrix4::IDENTITY;
        recoil_apply(&q, 0.05, &mut m_half, 0.5);
        assert_ne!(m_full, Matrix4::IDENTITY);
        assert_ne!(m_full, m_half);

        // Time past end does not modify matrix.
        let mut m_past = Matrix4::IDENTITY;
        recoil_apply(&q, 0.4, &mut m_past, 1.0);
        assert_eq!(m_past, Matrix4::IDENTITY);

        let rot_mid = recoil_get_rot_x(&q, 0.05);
        assert!(rot_mid.is_finite());

        let (ok, r0) = recoil_get_ff_ramp(&q, 0);
        assert!(ok);
        assert_eq!(r0.start_time, 0.0);
        assert_eq!(r0.duration, 0.1);
        let (ok_end, r_end) = recoil_get_ff_ramp(&q, 3);
        assert!(!ok_end);
        assert_eq!(r_end.start_time, q[2].time);
        assert_eq!(r_end.duration, 1000.0);
    }

    #[test]
    fn damage_math_edges() {
        assert_eq!(calc_damage(1.0, 2.0), 1.0);
        assert_eq!(calc_damage(2.0, 2.0), 1.0);
        assert_eq!(calc_damage(4.0, 2.0), 0.25);

        assert_eq!(calc_direct_damage_range(16.0), (4.0_f64 * 0.27_f64) as f32);

        // valRange == 0 fallback path
        assert_eq!(calc_direct_avg_damage(10.0, 0.0, 5.0), 10.0);
        // threshold cutoff
        assert_eq!(calc_direct_avg_damage(1e-4, -1.0, 1.0), 0.0);
        assert!(calc_direct_avg_damage(1.0, -0.5, 2.0) > 0.0);

        // indirect damage ignored when minDammage * val <= 1e-3
        assert_eq!(calc_indirect_avg_damage(1e-4, 1.0, 1.0, 0.0), 0.0);
        assert!(calc_indirect_avg_damage(10.0, 5.0, 1.0, 9.0) > 0.0);

        assert_eq!(damage_regions_repair(0.5, 0.2), 0.3);
        assert_eq!(damage_regions_repair(0.2, 0.5), 0.0);
        assert_eq!(damage_regions_repair(0.5, -1.0), 1.0);
    }

    #[test]
    fn select_random_sound_edges() {
        assert_eq!(select_random_sound_index(&[], 0.0), -1);
        assert_eq!(select_random_sound_index(&[0.5], 0.99), 0);
        assert_eq!(select_random_sound_index(&[0.5], -1.0), 0);

        let probs = [0.25_f32, 0.5_f32, 0.25_f32];
        assert_eq!(select_random_sound_index(&probs, -0.1), 0);
        assert_eq!(select_random_sound_index(&probs, 0.0), 0);
        assert_eq!(select_random_sound_index(&probs, 0.25), 0);
        assert_eq!(select_random_sound_index(&probs, 0.26), 1);
        assert_eq!(select_random_sound_index(&probs, 0.75), 1);
        assert_eq!(select_random_sound_index(&probs, 0.76), 2);
        assert_eq!(select_random_sound_index(&probs, 5.0), 2);
        // NaN fails `<= 0.0` comparisons and falls through to the last element.
        assert_eq!(select_random_sound_index(&probs, f32::NAN), 2);
    }

    #[test]
    fn damage_geometry_and_set_total_action() {
        for dt in 0..=6 {
            assert!(damage_has_geometry(false, dt));
        }
        assert!(damage_has_geometry(true, 0));
        assert!(damage_has_geometry(true, 1));
        assert!(damage_has_geometry(true, 2));
        assert!(!damage_has_geometry(true, DESTRUCT_TREE));
        assert!(!damage_has_geometry(true, DESTRUCT_TENT));
        assert!(damage_has_geometry(true, 5));
        assert!(damage_has_geometry(true, 6));

        assert_eq!(damage_set_total_action(0.5, 0.5), 0);
        assert_eq!(damage_set_total_action(0.5, 0.5 + 5e-7), 0);
        assert_eq!(damage_set_total_action(0.5, 0.6), 1);
        assert_eq!(damage_set_total_action(0.5, 0.0), 2);
        assert_eq!(damage_set_total_action(0.5, -0.2), 2);
        assert_eq!(damage_set_total_action(0.0, 0.0), 0);
        assert_eq!(damage_set_total_action(0.5, f32::NAN), 2);
    }
}
