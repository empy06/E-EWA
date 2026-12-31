//! Shapes with several positions of every vertex, each for a time of the animation.

use poseidon_core::math::Vector3;

/// What to show: `t` is 0 for the phase `from` and 1 for the phase `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    pub from: usize,
    pub to: usize,
    pub t: f32,
}

/// `AddPhase`: where a new phase belongs among the others.
pub fn insert_at(times: &[f32], time: f32) -> usize {
    times.iter().position(|&own| own > time).unwrap_or(times.len())
}

/// `PreparePhase`. An animation that starts at 0 or later (`base`) takes one unit of time and is
/// repeated; others go from the first to the last phase.
pub fn mix(times: &[f32], time: f32, base: f32) -> Mix {
    // DIVERGENCE: C++ does not set `t` if there is nothing to choose, and mixes a phase with itself.
    let first = Mix { from: 0, to: 0, t: 1.0 };
    let looped = base >= 0.0;
    let count = times.len();
    if count < 2 {
        return first;
    }
    let (mut from, mut to, mut start) = (0, count - 1, 0);
    if looped {
        let earliest = f64::from(base) - 0.1;
        let Some(phase) = times.iter().position(|&own| f64::from(own) > earliest) else {
            return first;
        };
        (from, to, start) = (count - 1, phase, phase);
    }
    let (mut before, mut after) = (-1e10, 1e10);
    for (phase, &own) in times.iter().enumerate().skip(start) {
        if looped && own >= base + 1.0 {
            break;
        }
        if own <= time && own > before {
            (before, from) = (own, phase);
        }
        if own > time && own < after {
            (after, to) = (own, phase);
        }
    }
    if from == to {
        return Mix { from, to, t: 1.0 };
    }
    let before = times[from];
    let mut length = times[to] - before;
    if looped && length <= 0.0 {
        length += 1.0;
    }
    let mut passed = time - before;
    if looped && passed < 0.0 {
        passed += 1.0;
    }
    Mix { from, to, t: passed / length }
}

/// `SetPhase`. The arrays should have the same length; what is more in one of them is left out.
pub fn show(points: &mut [Vector3], from: &[Vector3], to: &[Vector3], t: f32) {
    for ((point, &from), &to) in points.iter_mut().zip(from).zip(to) {
        *point = from + (to - from) * t;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mix_of(times: &[f32], time: f32, base: f32) -> (usize, usize, f32) {
        let Mix { from, to, t } = mix(times, time, base);
        (from, to, t)
    }

    #[test]
    fn inserting() {
        let at = |time| insert_at(&[0.0, 0.5, 0.5, 1.0], time);
        assert_eq!([-1.0, 0.5, 2.0].map(at), [0, 3, 4]);
    }

    #[test]
    fn looped() {
        let times = [-1.0, 0.0, 0.25, 0.75];
        assert_eq!(mix_of(&times, 0.125, 0.0), (1, 2, 0.5));
        assert_eq!(mix_of(&times, 0.875, 0.0), (3, 1, 0.5));
        // Before the first phase it goes on from the last one.
        assert_eq!(mix_of(&[0.25, 0.75], 0.0, 0.0), (1, 0, 0.5));
        assert_eq!(mix_of(&[0.25, 0.25], 0.25, 0.0), (0, 0, 1.0));
        assert_eq!(mix_of(&[-2.0, -1.0], 0.0, 0.0), (0, 0, 1.0));
    }

    #[test]
    fn once() {
        assert_eq!(mix_of(&[0.0, 0.5, 1.0], 0.75, -1.0), (1, 2, 0.5));
        assert_eq!(mix_of(&[0.0, 0.5, 1.0], 3.0, -1.0), (2, 2, 1.0));
        assert_eq!(mix_of(&[], 3.0, -1.0), (0, 0, 1.0));
    }

    #[test]
    fn positions() {
        let mut points = [Vector3::ZERO; 3];
        show(&mut points, &[Vector3::ZERO, Vector3::UP], &[Vector3::UP; 2], 0.5);
        assert_eq!(points, [Vector3::UP * 0.5, Vector3::UP, Vector3::ZERO]);
    }
}
