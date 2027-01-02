//! Settings config normalization helpers ported from:
//! - `engine/Poseidon/UI/Settings/GamepadConfig.cpp`
//! - `engine/Poseidon/UI/Settings/AudioConfig.cpp`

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
}
