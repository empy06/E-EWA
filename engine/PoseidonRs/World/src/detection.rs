//! Detection leaf math: `Detector` area/containment and `Target` fading/error clamping.
//!
//! Exact ports of:
//! - `engine/Poseidon/World/Detection/Detector.cpp`
//! - `engine/Poseidon/World/Detection/Target.cpp`

use std::f32::consts::PI;

use poseidon_core::math::{saturate, Vector3};

/// `Poseidon::Foundation::HPi` (`H_PI`).
const H_PI: f32 = PI;

/// `ValidTime` from `Target.cpp`.
pub const TARGET_VALID_TIME: f32 = 5.0_f32;

/// Output of [`detector_set_area`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DetectorArea {
    pub a: f32,
    pub b: f32,
    pub e: f32,
    pub sin_angle: f32,
    pub cos_angle: f32,
    pub rectangular: bool,
}

/// `Foundation::Time::operator-` under `NDEBUG` (`RelWithDebInfo` / `Release`):
/// `1e-3f * (_time - src._time)`.
#[inline]
fn time_diff_ms(now_ms: i32, then_ms: i32) -> f32 {
    1e-3_f32 * now_ms.wrapping_sub(then_ms) as f32
}

/// Exact port of `Detector::SetArea`.
///
/// Matches C++ `HDegree(angle) = angle * coord(H_PI / 180)` and `double` promotion on
/// `radAngle += 0.5 * H_PI`.
#[inline]
pub fn detector_set_area(mut a: f32, mut b: f32, angle: f32, rectangular: bool) -> DetectorArea {
    let mut rad_angle = angle * (H_PI / 180.0_f32);
    if a < b {
        std::mem::swap(&mut a, &mut b);
        rad_angle = (f64::from(rad_angle) + 0.5_f64 * f64::from(H_PI)) as f32;
    }
    let e = (a * a - b * b).sqrt();
    let sin_angle = rad_angle.sin();
    let cos_angle = rad_angle.cos();
    DetectorArea { a, b, e, sin_angle, cos_angle, rectangular }
}

/// Exact port of `Detector::IsInside`.
#[inline]
pub fn detector_is_inside(
    origin: Vector3,
    a: f32,
    rectangular: bool,
    pos: Vector3,
    f1: Vector3,
    f2: Vector3,
) -> bool {
    if rectangular {
        let e1 = f1 - origin;
        let p = pos - origin;
        let t1 = e1.dot(p) / e1.square_size();
        if f64::from(t1) < -1.0_f64 || f64::from(t1) > 1.0_f64 {
            return false;
        }
        let e2 = f2 - origin;
        let t2 = e2.dot(p) / e2.square_size();
        f64::from(t2) >= -1.0_f64 && f64::from(t2) <= 1.0_f64
    } else {
        let p = (pos - f1).size_xz() + (pos - f2).size_xz();
        f64::from(p) <= 2.0_f64 * f64::from(a)
    }
}

/// Exact port of `Target::FadingSpotability`.
///
/// Times are raw millisecond integers from `Foundation::Time::toInt()`.
#[inline]
pub fn target_fading_spotability(now_ms: i32, spotability_time_ms: i32, spotability: f32) -> f32 {
    let old = (time_diff_ms(now_ms, spotability_time_ms) - TARGET_VALID_TIME) - 1.0_f32;
    if old < 0.0_f32 {
        return spotability;
    }
    let ret = spotability - old * (1.0_f32 / 30.0_f32);
    saturate(ret, 0.0_f32, 4.0_f32)
}

/// Exact port of `Target::FadingAccuracy` (and `Target::FadingSideAccuracy`).
///
/// Times are raw millisecond integers from `Foundation::Time::toInt()`.
#[inline]
pub fn target_fading_accuracy(now_ms: i32, accuracy_time_ms: i32, accuracy: f32) -> f32 {
    let mut fade = 1.0_f32
        - ((time_diff_ms(now_ms, accuracy_time_ms) - TARGET_VALID_TIME) - 1.0_f32)
            * (1.0_f32 / 240.0_f32);
    fade = saturate(fade, 0.0_f32, 1.0_f32);
    accuracy * fade
}

/// Exact port of `Target::LimitError`.
#[inline]
pub fn target_limit_error(pos_error: Vector3, error: f32) -> Vector3 {
    if pos_error.square_size() > error * error {
        (pos_error.normalized() * error) * 0.999_f32
    } else {
        pos_error
    }
}

/// Exact port of the extrapolated fallback branch in `Target::ExactAimingPosition`.
#[inline]
pub fn target_extrapolated_aiming_pos(
    position: [f32; 3],
    speed: [f32; 3],
    mut time_from_seen: f32,
) -> [f32; 3] {
    if time_from_seen > 10.0_f32 {
        time_from_seen = 10.0_f32;
    }
    [
        position[0] + speed[0] * time_from_seen,
        position[1] + speed[1] * time_from_seen,
        position[2] + speed[2] * time_from_seen,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detector_area_swap_and_circle() {
        let area = detector_set_area(5.0, 3.0, 0.0, false);
        assert_eq!(area.a, 5.0);
        assert_eq!(area.b, 3.0);
        assert!((area.e - 4.0).abs() < 1e-6);
        assert_eq!(area.sin_angle, 0.0);
        assert_eq!(area.cos_angle, 1.0);
        assert!(!area.rectangular);

        // When a < b, swaps and adds pi/2 to angle.
        let swapped = detector_set_area(3.0, 5.0, 0.0, true);
        assert_eq!(swapped.a, 5.0);
        assert_eq!(swapped.b, 3.0);
        assert!((swapped.e - 4.0).abs() < 1e-6);
        assert!((swapped.sin_angle - 1.0).abs() < 1e-6);
        assert!(swapped.cos_angle.abs() < 1e-6);
        assert!(swapped.rectangular);
    }

    #[test]
    fn detector_inside_rect_and_ellipse() {
        let origin = Vector3::new(10.0, 0.0, 20.0);
        let f1 = origin + Vector3::new(5.0, 0.0, 0.0);
        let f2 = origin + Vector3::new(0.0, 0.0, 3.0);
        assert!(detector_is_inside(origin, 5.0, true, origin, f1, f2));
        assert!(detector_is_inside(
            origin,
            5.0,
            true,
            origin + Vector3::new(5.0, 0.0, 3.0),
            f1,
            f2
        ));
        assert!(!detector_is_inside(
            origin,
            5.0,
            true,
            origin + Vector3::new(5.1, 0.0, 0.0),
            f1,
            f2
        ));

        // Ellipse with a=5, b=3 => e=4, foci at origin +/- (4, 0, 0).
        let ef1 = origin - Vector3::new(4.0, 0.0, 0.0);
        let ef2 = origin + Vector3::new(4.0, 0.0, 0.0);
        assert!(detector_is_inside(origin, 5.0, false, origin, ef1, ef2));
        assert!(detector_is_inside(
            origin,
            5.0,
            false,
            origin + Vector3::new(5.0, 0.0, 0.0),
            ef1,
            ef2
        ));
        assert!(!detector_is_inside(
            origin,
            5.0,
            false,
            origin + Vector3::new(5.1, 0.0, 0.0),
            ef1,
            ef2
        ));
    }

    #[test]
    fn target_fading_thresholds() {
        // Within ValidTime + 1 = 6s => unchanged.
        assert_eq!(target_fading_spotability(6000, 0, 2.5), 2.5);
        assert_eq!(target_fading_spotability(5999, 0, 9.0), 9.0);
        // After 36s (old = 30s) => loses 1.0.
        assert!((target_fading_spotability(36_000, 0, 2.5) - 1.5).abs() < 1e-6);
        // Clamped to [0, 4] once old >= 0.
        assert_eq!(target_fading_spotability(6000, 0, 9.0), 4.0);
        assert_eq!(target_fading_spotability(300_000, 0, 2.5), 0.0);

        // Accuracy fades linearly over 240s after 6s.
        assert_eq!(target_fading_accuracy(6000, 0, 4.0), 4.0);
        assert!((target_fading_accuracy(126_000, 0, 4.0) - 2.0).abs() < 1e-6);
        assert_eq!(target_fading_accuracy(246_000, 0, 4.0), 0.0);
        assert_eq!(target_fading_accuracy(300_000, 0, 4.0), 0.0);
    }

    #[test]
    fn target_limit_error_clamps_only_above_threshold() {
        let small = Vector3::new(1.0, 0.0, 0.0);
        assert_eq!(target_limit_error(small, 2.0), small);

        let big = Vector3::new(10.0, 0.0, 0.0);
        let limited = target_limit_error(big, 5.0);
        assert!((limited.x - 5.0 * 0.999_f32).abs() < 1e-5);
        assert_eq!(limited.y, 0.0);
        assert_eq!(limited.z, 0.0);
    }

    #[test]
    fn target_extrapolated_aiming_pos_edges() {
        let pos = [10.0_f32, 20.0_f32, 30.0_f32];
        let spd = [1.5_f32, -2.0_f32, 0.5_f32];
        assert_eq!(target_extrapolated_aiming_pos(pos, spd, 0.0), pos);
        assert_eq!(target_extrapolated_aiming_pos(pos, spd, 2.0), [13.0, 16.0, 31.0]);
        // Clamped at 10.0 seconds.
        assert_eq!(target_extrapolated_aiming_pos(pos, spd, 10.0), [25.0, 0.0, 35.0]);
        assert_eq!(target_extrapolated_aiming_pos(pos, spd, 99.0), [25.0, 0.0, 35.0]);
        // Negative time is not clamped.
        assert_eq!(target_extrapolated_aiming_pos(pos, spd, -2.0), [7.0, 24.0, 29.0]);
        // NaN stays NaN (matches saturateMin).
        let nan_out = target_extrapolated_aiming_pos(pos, spd, f32::NAN);
        assert!(nan_out[0].is_nan() && nan_out[1].is_nan() && nan_out[2].is_nan());
    }
}
