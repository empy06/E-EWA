//! Widget leaf math ported from `ProgressBarWidget.hpp` and `MeterWidget.hpp`.

/// Matches C++ `std::clamp(v, lo, hi)`: preserves NaN instead of panicking.
#[inline]
pub fn cpp_clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// Fill rectangle `(x, y, w, h)` for a progress bar fraction in `[0, 1]`.
pub fn progress_fill_rect(
    track_x: f32,
    track_y: f32,
    track_w: f32,
    track_h: f32,
    fraction01: f32,
) -> (f32, f32, f32, f32) {
    let f = cpp_clamp(fraction01, 0.0_f32, 1.0_f32);
    (track_x, track_y, track_w * f, track_h)
}

/// Integer percent `0..=100` matching `FormatProgressPercent`.
/// Matches x86_64 `static_cast<int>(NaN)` (`i32::MIN`).
pub fn progress_percent(fraction01: f32) -> i32 {
    let v = cpp_clamp(fraction01, 0.0_f32, 1.0_f32) * 100.0_f32 + 0.5_f32;
    if v.is_nan() {
        i32::MIN
    } else {
        v as i32
    }
}

/// Advances VU meter `level` and `peak` in `[0, 100]`, matching `AdvanceMeterBar`.
pub fn advance_meter_bar(target01: f32, level: f32, peak: f32) -> (f32, f32) {
    let target = cpp_clamp(target01, 0.0_f32, 1.0_f32) * 100.0_f32;
    let mut lvl = level + (target - level) * 0.25_f32;
    lvl = cpp_clamp(lvl, 0.0_f32, 100.0_f32);
    let pk = if lvl > peak {
        lvl
    } else if peak - 0.6_f32 > 0.0_f32 {
        peak - 0.6_f32
    } else {
        0.0_f32
    };
    (lvl, pk)
}

/// Computes `(fill_w, peak_x)` for `RenderMeterBar`.
pub fn meter_bar_geom(
    track_x: f32,
    track_w: f32,
    peak_w: f32,
    level01: f32,
    peak01: f32,
) -> (f32, f32) {
    let level = cpp_clamp(level01, 0.0_f32, 1.0_f32);
    let peak = cpp_clamp(peak01, 0.0_f32, 1.0_f32);
    let fill_w = track_w * level;
    let peak_x =
        cpp_clamp(track_x + peak * track_w - peak_w * 0.5_f32, track_x, track_x + track_w - peak_w);
    (fill_w, peak_x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpp_clamp_preserves_nan() {
        assert!(cpp_clamp(f32::NAN, 0.0, 1.0).is_nan());
        assert_eq!(cpp_clamp(-5.0, 0.0, 1.0), 0.0);
        assert_eq!(cpp_clamp(5.0, 0.0, 1.0), 1.0);
        assert_eq!(cpp_clamp(0.4, 0.0, 1.0), 0.4);
    }

    #[test]
    fn progress_bar_clamps_out_of_range() {
        assert_eq!(progress_fill_rect(0.1, 0.2, 0.5, 0.05, -0.5), (0.1, 0.2, 0.0, 0.05));
        assert_eq!(progress_fill_rect(0.1, 0.2, 0.5, 0.05, 1.5), (0.1, 0.2, 0.5, 0.05));
        assert_eq!(progress_fill_rect(0.1, 0.2, 0.5, 0.05, 0.5), (0.1, 0.2, 0.25, 0.05));
        assert_eq!(progress_percent(-1.0), 0);
        assert_eq!(progress_percent(0.0), 0);
        assert_eq!(progress_percent(0.504), 50);
        assert_eq!(progress_percent(0.505), 51);
        assert_eq!(progress_percent(1.0), 100);
        assert_eq!(progress_percent(2.0), 100);
    }

    #[test]
    fn meter_bar_smoothing_and_peak_decay() {
        let (lvl, pk) = advance_meter_bar(1.0, 0.0, 0.0);
        assert_eq!(lvl, 25.0);
        assert_eq!(pk, 25.0);

        let (lvl2, pk2) = advance_meter_bar(0.0, 20.0, 50.0);
        assert_eq!(lvl2, 15.0);
        assert_eq!(pk2, 49.4);

        // Peak decays to exact 0.0 instead of negative.
        let (_, pk_zero) = advance_meter_bar(0.0, 0.0, 0.3);
        assert_eq!(pk_zero, 0.0);

        // Clamps out-of-range level and peak.
        let (lvl_hi, pk_hi) = advance_meter_bar(2.0, 120.0, 10.0);
        assert_eq!(lvl_hi, 100.0);
        assert_eq!(pk_hi, 100.0);
    }

    #[test]
    fn meter_bar_geom_clamps_peak_within_track() {
        assert_eq!(meter_bar_geom(0.1, 0.8, 0.02, -0.5, -0.5), (0.0, 0.1));
        assert_eq!(meter_bar_geom(0.1, 0.8, 0.02, 1.5, 1.5), (0.8, 0.1_f32 + 0.8_f32 - 0.02_f32));
        let (fill_w, peak_x) = meter_bar_geom(0.1, 0.8, 0.02, 0.5, 0.5);
        assert_eq!(fill_w, 0.4);
        assert_eq!(peak_x, 0.1_f32 + 0.5_f32 * 0.8_f32 - 0.02_f32 * 0.5_f32);
    }
}
