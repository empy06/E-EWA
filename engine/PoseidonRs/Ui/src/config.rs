//! Settings config normalization helpers ported from:
//! - `engine/Poseidon/UI/Settings/GamepadConfig.cpp`
//! - `engine/Poseidon/UI/Settings/AudioConfig.cpp`
//! - `engine/Poseidon/UI/Settings/ViewDistance.hpp`

use crate::widgets::cpp_clamp;

pub const INPUT_DEVICE_MASK: i32 = 0x00ff_0000;
pub const INPUT_DEVICE_STICK: i32 = 0x0002_0000;
pub const INPUT_DEVICE_STICK_AXIS: i32 = 0x0003_0000;
pub const INPUT_DEVICE_STICK_POV: i32 = 0x0004_0000;

pub const K_MIN_DEADZONE: f32 = 0.0;
pub const K_MAX_DEADZONE: f32 = 0.5;
pub const K_MIN_LOOK_SENS: f32 = 0.1;
pub const K_MAX_LOOK_SENS: f32 = 5.0;

/// Mirrors `GamepadConfig::IsGamepadCode`.
pub fn is_gamepad_code(packed_code: i32) -> bool {
    if packed_code < 0 {
        return false;
    }
    let dev = packed_code & INPUT_DEVICE_MASK;
    dev == INPUT_DEVICE_STICK || dev == INPUT_DEVICE_STICK_AXIS || dev == INPUT_DEVICE_STICK_POV
}

/// Mirrors `GamepadConfig::Normalize`.
///
/// Matches C++ `std::clamp` + `if (c != v)` semantics (including NaN: `c` stays
/// `NaN` and `changed` becomes `true`).
pub fn normalize_gamepad_config(
    deadzone_stick: &mut f32,
    deadzone_trigger: &mut f32,
    look_sensitivity: &mut f32,
) -> bool {
    let mut changed = false;
    let mut clamp_f = |v: &mut f32, lo: f32, hi: f32| {
        let c = cpp_clamp(*v, lo, hi);
        if c != *v {
            *v = c;
            changed = true;
        }
    };
    clamp_f(deadzone_stick, K_MIN_DEADZONE, K_MAX_DEADZONE);
    clamp_f(deadzone_trigger, K_MIN_DEADZONE, K_MAX_DEADZONE);
    clamp_f(look_sensitivity, K_MIN_LOOK_SENS, K_MAX_LOOK_SENS);
    changed
}

/// Mirrors `ClampVolume` in `AudioConfig.cpp`.
#[inline]
pub fn clamp_audio_volume(v: i32) -> i32 {
    v.clamp(0, 100)
}

/// Mirrors the volume-clamping half of `AudioConfig::Normalize`.
pub fn normalize_audio_volumes(music: &mut i32, effects: &mut i32, speech: &mut i32) -> bool {
    let mut changed = false;
    let mut clamp_field = |v: &mut i32| {
        let c = clamp_audio_volume(*v);
        if c != *v {
            *v = c;
            changed = true;
        }
    };
    clamp_field(music);
    clamp_field(effects);
    clamp_field(speech);
    changed
}

/// The three render distances derived from a master view distance.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewDistances {
    pub view: f32,
    pub objects: f32,
    pub shadows: f32,
}

impl Default for ViewDistances {
    fn default() -> Self {
        Self { view: 900.0, objects: 600.0, shadows: 250.0 }
    }
}

/// Clamp and ratio parameters for [`ViewDistanceResolver`]-equivalent functions.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewDistanceLimits {
    pub min_view: f32,
    pub max_view: f32,
    pub min_object: f32,
    pub object_cap: f32,
    pub min_shadow: f32,
    pub shadow_cap: f32,
    pub object_ratio: f32,
    pub shadow_ratio: f32,
}

impl Default for ViewDistanceLimits {
    fn default() -> Self {
        Self {
            min_view: 100.0,
            max_view: 5000.0,
            min_object: 100.0,
            object_cap: 3000.0,
            min_shadow: 50.0,
            shadow_cap: 500.0,
            object_ratio: 600.0 / 900.0,
            shadow_ratio: 250.0 / 900.0,
        }
    }
}

#[inline]
fn view_clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// Mirrors C++ `std::min(a, b)` including NaN behavior (`b < a ? b : a`).
#[inline]
fn cpp_min(a: f32, b: f32) -> f32 {
    if b < a {
        b
    } else {
        a
    }
}

/// Mirrors C++ `std::max(a, b)` including NaN behavior (`a < b ? b : a`).
#[inline]
fn cpp_max(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// Mirrors `ViewDistanceResolver::EffectiveView`.
pub fn effective_view(
    preferred_view: f32,
    respect_mission: bool,
    mission_view: Option<f32>,
    limits: &ViewDistanceLimits,
) -> f32 {
    let v = if respect_mission { mission_view.unwrap_or(preferred_view) } else { preferred_view };
    view_clamp(v, limits.min_view, limits.max_view)
}

/// Mirrors `ViewDistanceResolver::Derive`.
pub fn derive_view_distances(view: f32, limits: &ViewDistanceLimits) -> ViewDistances {
    let view = view_clamp(view, limits.min_view, limits.max_view);
    let objects = view_clamp(view * limits.object_ratio, limits.min_object, limits.object_cap);
    let mut shadows = view * limits.shadow_ratio;
    shadows = cpp_min(shadows, limits.shadow_cap);
    shadows = cpp_max(shadows, limits.min_shadow);
    shadows = cpp_min(shadows, objects);
    ViewDistances { view, objects, shadows }
}

/// Mirrors `ViewDistanceResolver::Resolve`.
pub fn resolve_view_distances(
    preferred_view: f32,
    respect_mission: bool,
    mission_view: Option<f32>,
    limits: &ViewDistanceLimits,
) -> ViewDistances {
    derive_view_distances(
        effective_view(preferred_view, respect_mission, mission_view, limits),
        limits,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamepad_code_classification() {
        assert!(!is_gamepad_code(-1));
        assert!(!is_gamepad_code(0x0000_0001)); // keyboard
        assert!(!is_gamepad_code(0x0001_0001)); // mouse
        assert!(is_gamepad_code(INPUT_DEVICE_STICK));
        assert!(is_gamepad_code(INPUT_DEVICE_STICK_AXIS | 3));
        assert!(is_gamepad_code(INPUT_DEVICE_STICK_POV | 0x8000));
        assert!(!is_gamepad_code(0x0005_0000));
    }

    #[test]
    fn gamepad_normalize_clamps_and_handles_nan_inf() {
        let (mut ds, mut dt, mut ls) = (0.21_f32, 0.10_f32, 1.0_f32);
        assert!(!normalize_gamepad_config(&mut ds, &mut dt, &mut ls));

        let (mut ds, mut dt, mut ls) = (-0.5_f32, f32::INFINITY, 0.0_f32);
        assert!(normalize_gamepad_config(&mut ds, &mut dt, &mut ls));
        assert_eq!(ds, 0.0);
        assert_eq!(dt, 0.5);
        assert_eq!(ls, 0.1);

        let (mut ds, mut dt, mut ls) = (f32::NAN, 0.2_f32, 9.0_f32);
        assert!(normalize_gamepad_config(&mut ds, &mut dt, &mut ls));
        assert!(ds.is_nan());
        assert_eq!(dt, 0.2);
        assert_eq!(ls, 5.0);
    }

    #[test]
    fn audio_volume_normalize() {
        let (mut m, mut e, mut s) = (0, 50, 100);
        assert!(!normalize_audio_volumes(&mut m, &mut e, &mut s));

        let (mut m, mut e, mut s) = (-10, 50, 150);
        assert!(normalize_audio_volumes(&mut m, &mut e, &mut s));
        assert_eq!((m, e, s), (0, 50, 100));
    }

    #[test]
    fn view_distance_resolver_defaults_and_clamps() {
        let limits = ViewDistanceLimits::default();
        let d = resolve_view_distances(900.0, false, Some(2000.0), &limits);
        assert_eq!(d.view, 900.0);
        assert_eq!(d.objects, 900.0 * (600.0_f32 / 900.0_f32));
        assert_eq!(d.shadows, 900.0 * (250.0_f32 / 900.0_f32));

        let m = resolve_view_distances(900.0, true, Some(2000.0), &limits);
        assert_eq!(m.view, 2000.0);
        assert_eq!(m.shadows, 500.0);

        let low = derive_view_distances(10.0, &limits);
        assert_eq!(low.view, 100.0);
        assert_eq!(low.objects, 100.0);
        assert_eq!(low.shadows, 50.0);

        let high = derive_view_distances(99999.0, &limits);
        assert_eq!(high.view, 5000.0);
        assert_eq!(high.objects, 3000.0);
        assert_eq!(high.shadows, 500.0);

        let nan_v = effective_view(f32::NAN, false, None, &limits);
        assert!(nan_v.is_nan());

        // Custom limits where minShadow > objects: shadows capped by objects last.
        let tight = ViewDistanceLimits { min_shadow: 200.0, object_cap: 150.0, ..limits };
        let t = derive_view_distances(1000.0, &tight);
        assert_eq!(t.objects, 150.0);
        assert_eq!(t.shadows, 150.0);
    }
}
