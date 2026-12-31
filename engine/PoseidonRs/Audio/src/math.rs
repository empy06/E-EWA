//! Volumes, distances, pitch and positions. Replaces `Audio/Core/WaveLogic`, and from
//! `Audio/Shared/AudioMath` and `DX8Reference` what the OpenAL backend uses; the rest of the
//! latter describes DirectSound for the C++ tests.
//!
//! Also has `DevicePreviewOffsetSeconds` from `Audio/Core/WaveLifecycle`. The other functions
//! there only ask a wave for its state and stay C++.

use std::ffi::c_long;

/// `static_cast<int>`
pub fn to_int(value: f32) -> i32 {
    // DIVERGENCE: undefined in C++ if the number does not fit. x86 gives the smallest int; so
    // does this, everywhere.
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}

/// `static_cast<long>`, where a long has 64 bits.
fn to_long(value: f32) -> i64 {
    // DIVERGENCE: as in `to_int`. C++ on Windows has a 32-bit long, and gives the smallest one
    // for anything above 2^31.
    const LIMIT: f32 = 9_223_372_036_854_775_808.0;
    if (-LIMIT..LIMIT).contains(&value) {
        value as i64
    } else {
        i64::MIN
    }
}

/// `WaveLogic::TimeToPosition`: how many bytes play in `seconds`. For more than one channel this
/// is too few, as in C++.
pub fn time_to_position(seconds: f32, frequency: c_long, sample_size: i32) -> i32 {
    to_int(seconds * frequency as f32 * sample_size as f32)
}

/// `WaveLogic::ShouldTerminate`
pub fn should_terminate(position: i32, size: u32, looping: bool) -> bool {
    size != 0 && position >= 0 && position >= size as i32 && !looping
}

/// `WaveLogic::WrapPosition`
pub fn wrap_position(position: i32, size: u32, looping: bool) -> i32 {
    if position < 0 || size as i32 <= 0 || !looping {
        position
    } else {
        position % size as i32
    }
}

/// `AudioMath::Gain2D`
pub fn gain_2d(volume: f32, accommodation: Option<f32>, volume_adjust: f32) -> f32 {
    let mut gain = volume;
    if let Some(accommodation) = accommodation {
        gain *= accommodation;
    }
    gain_3d(gain * volume_adjust)
}

/// `AudioMath::Gain3D`: the volume of a 3D wave is in its reference distance instead.
#[expect(clippy::manual_clamp, reason = "clamp keeps -0.0")]
pub fn gain_3d(volume_adjust: f32) -> f32 {
    if volume_adjust <= 0.0 {
        0.0
    } else if volume_adjust >= 1.0 {
        1.0
    } else {
        volume_adjust
    }
}

/// `DX8::referenceDistance`: up to where a wave has its full volume.
pub fn reference_distance(volume: f32, accommodation: f32) -> f32 {
    let distance = (volume * accommodation).sqrt() * 30.0;
    if distance < 1e-6 {
        1e-6
    } else {
        distance
    }
}

/// `DX8::maxDistance`
pub fn max_distance(reference_distance: f32) -> f32 {
    reference_distance * 100.0
}

/// `DX8::expVol`: gain for a volume control from 0 to 10.
pub fn exponential_volume(volume: f32) -> f32 {
    if volume <= 0.0 {
        1e-10
    } else {
        ((volume - 10.0) * 0.7).exp()
    }
}

/// `DX8::mixerAdjust`: the gain of one kind of sound relative to the loudest kind.
pub fn mixer_adjust(channel: f32, mut max: f32) -> f32 {
    if max < 1e-20 {
        max = 1e-20;
    }
    channel / max
}

/// `DX8::listenerGain`
pub fn listener_gain(max_volume: f32) -> f32 {
    max_volume * 0.1
}

/// `DX8::dsoundPitchRatio`: the pitch that DirectSound gave for a ratio, which rounded the rate
/// to whole Hz and kept it between 100 and 100000.
pub fn pitch_ratio(ratio: f32, native_frequency: c_long) -> f32 {
    if native_frequency <= 0 || ratio <= 0.0 {
        return 1.0;
    }
    let native = native_frequency as f32;
    to_long((ratio * native).floor()).clamp(100, 100_000) as f32 / native
}

/// `audio::DevicePreviewOffsetSeconds`: where a sound that repeats since `anchor_ms` is now.
pub fn device_preview_offset(now_ms: u32, anchor_ms: u32, length: f32) -> f32 {
    if length <= 0.0 || anchor_ms == 0 || now_ms < anchor_ms {
        return 0.0;
    }
    ((now_ms - anchor_ms) as f32 / 1000.0) % length
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_that_do_not_fit() {
        let values = [1.9, -1.9, 3e9, -3e9, f32::NAN, f32::INFINITY, -2_147_483_648.0];
        let min = i32::MIN;
        assert_eq!(values.map(to_int), [1, -1, min, min, min, min, min]);
        assert_eq!(to_long(3e9), 3_000_000_000);
        assert_eq!(to_long(1e30), i64::MIN);
    }

    #[test]
    fn positions() {
        assert_eq!(time_to_position(0.5, 22050, 2), 22050);
        assert!(should_terminate(100, 100, false));
        assert!(!should_terminate(100, 100, true) && !should_terminate(99, 100, false));
        assert!(!should_terminate(-1, 100, false) && !should_terminate(5, 0, false));
        assert_eq!([250, 100, -5].map(|p| wrap_position(p, 100, true)), [50, 0, -5]);
        assert_eq!((wrap_position(250, 100, false), wrap_position(7, 0, true)), (250, 7));
    }

    #[test]
    fn gains() {
        assert_eq!(gain_2d(0.5, Some(0.5), 0.5), 0.125);
        assert_eq!(gain_2d(0.5, None, 0.5), 0.25);
        assert_eq!([4.0, 1.0, 0.0, -1.0].map(gain_3d), [1.0, 1.0, 0.0, 0.0]);
        assert_eq!((reference_distance(1.0, 1.0), reference_distance(0.0, 1.0)), (30.0, 1e-6));
        assert_eq!((exponential_volume(10.0), exponential_volume(0.0)), (1.0, 1e-10));
        assert_eq!((mixer_adjust(0.5, 1.0), mixer_adjust(0.0, 0.0)), (0.5, 0.0));
    }

    /// Low revs of an engine keep their deep pitch.
    #[test]
    fn pitch_is_limited_by_rate_and_not_by_ratio() {
        assert_eq!(pitch_ratio(0.2, 22050), 4410.0 / 22050.0);
        assert_eq!(pitch_ratio(0.001, 22050), 100.0 / 22050.0);
        assert_eq!(pitch_ratio(100.0, 22050), 100_000.0 / 22050.0);
        assert_eq!(
            [(0.0, 22050), (-1.0, 22050), (2.0, 0)].map(|(r, f)| pitch_ratio(r, f)),
            [1.0; 3]
        );
    }

    #[test]
    fn preview_offset_goes_round() {
        assert_eq!(device_preview_offset(5_500, 1_000, 2.0), 0.5);
        assert_eq!(device_preview_offset(5_500, 0, 2.0), 0.0);
        assert_eq!(device_preview_offset(500, 1_000, 2.0), 0.0);
        assert_eq!(device_preview_offset(5_500, 1_000, 0.0), 0.0);
    }
}
