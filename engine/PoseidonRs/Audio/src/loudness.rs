//! How the ear gets used to loud and quiet scenes, and fading of the volumes.
//! Replaces the arithmetic of `SoundScene::AdvanceAll`; the scene itself stays C++.

use std::collections::VecDeque;

/// For how long the loudest moment counts.
const MAX_AGE: f32 = 2.5;
const MAX_ITEMS: usize = 500;

/// One frame of a volume that moves from `volume` to `target`, which it reaches in `rest`
/// seconds, or `None` if that time has come.
pub fn fade(volume: f32, target: f32, rest: Option<f32>, delta_t: f32) -> f32 {
    match rest {
        None => target,
        Some(rest) => volume + delta_t * ((target - volume) / rest),
    }
}

/// `HistoryTracker`: how loud the last frames were.
#[derive(Debug, Default)]
pub struct LoudnessHistory {
    /// Loudness and age, oldest first.
    items: VecDeque<(f32, f32)>,
}

impl LoudnessHistory {
    /// Adds the loudness of this frame and makes everything `delta_t` older, this frame too.
    /// Returns the loudest that is not too old.
    pub fn advance(&mut self, loudness: f32, delta_t: f32) -> f32 {
        self.items.push_back((loudness, 0.0));
        self.drop_old();
        self.items.iter_mut().for_each(|(_, age)| *age += delta_t);
        self.drop_old();
        // C++ starts from FLT_MIN, which is above zero.
        let mut max = f32::MIN_POSITIVE;
        for &(loudness, age) in &self.items {
            if age < 0.0 || age > f32::MAX {
                continue;
            }
            if max < loudness {
                max = loudness;
            }
        }
        max
    }

    fn drop_old(&mut self) {
        while self.items.len() > MAX_ITEMS || self.items.front().is_some_and(|i| i.1 > MAX_AGE) {
            self.items.pop_front();
        }
    }
}

/// The accommodation of the ear after a frame in which `max_loudness` was the loudest: loud
/// scenes are turned down quickly, and quiet ones up slowly.
pub fn accommodate(accommodation: f32, max_loudness: f32, delta_t: f32) -> f32 {
    const MIN: f32 = 1.0 / 256.0;
    const MAX: f32 = 4.0;

    let compressed = if max_loudness > 1e-20 { max_loudness } else { 1e-20 };
    // Very loud must stay loud after compression, and very soft must stay soft.
    let wanted = interpolate(max_loudness, 0.01, 10.0, 0.1, 2.0);
    let loudness = (f64::from(compressed * accommodation) * (1.0 / f64::from(wanted))) as f32;
    let mut change = if loudness > 0.0 { -loudness.ln() } else { -1000.0 };
    change = saturate(change, -0.5 * delta_t, 0.1 * delta_t);
    saturate(accommodation * change.exp(), MIN, MAX)
}

/// `Interpolativ`
fn interpolate(control: f32, from: f32, to: f32, at_from: f32, at_to: f32) -> f32 {
    if control <= from {
        at_from
    } else if control >= to {
        at_to
    } else {
        (control - from) / (to - from) * (at_to - at_from) + at_from
    }
}

/// Unlike `clamp`, lets NaN through and allows limits in the wrong order, which a negative time
/// step gives.
fn saturate(value: f32, min: f32, max: f32) -> f32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_reach_their_target() {
        let mut volume = 1.0;
        for frame in 0..10 {
            volume = fade(volume, 0.0, Some(1.0 - frame as f32 * 0.1), 0.1);
        }
        assert!(volume.abs() < 1e-5);
        assert_eq!(fade(0.3, 0.7, None, 0.1), 0.7);
    }

    #[test]
    fn history_forgets() {
        let mut history = LoudnessHistory::default();
        assert_eq!(history.advance(0.0, 0.1), f32::MIN_POSITIVE);
        assert_eq!(history.advance(3.0, 1.0), 3.0);
        assert_eq!(history.advance(1.0, 1.0), 3.0);
        assert_eq!(history.advance(1.0, 0.6), 1.0);
        assert_eq!(history.advance(5.0, 3.0), f32::MIN_POSITIVE);
        (0..600).for_each(|_| _ = history.advance(1.0, 0.0));
        assert_eq!(history.items.len(), MAX_ITEMS);
    }

    #[test]
    fn the_ear_adapts_within_limits() {
        let mut ear = 1.0;
        (0..1000).for_each(|_| ear = accommodate(ear, 1000.0, 0.1));
        assert_eq!(ear, 1.0 / 256.0);
        let once = accommodate(ear, 0.0, 0.1);
        assert!(once > ear && once < ear * 1.011);
        (0..10_000).for_each(|_| ear = accommodate(ear, 0.0, 0.1));
        assert_eq!(ear, 4.0);
    }
}
