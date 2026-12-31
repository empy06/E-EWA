//! Which waves play in a frame, and which are paused or stopped.
//! Replaces `Audio/Core/VoiceBudget`.
//!
//! The decisions depend on what the waves answer, and asking has side effects:
//! `IsTerminated` notices that a sound has ended, tells its owner and starts the next wave of a
//! queue. So the number and order of calls is part of the result, and the list is read anew in
//! each step, because an owner may add to it.

use std::cmp::Ordering;

use poseidon_core::sort::qsort;

use crate::Vec3;

/// However small the configured number of sounds is, this many 3D waves may play.
pub const MIN_AUDIBLE_BUDGET: i32 = 16;

/// A wave that is not at least this loud where the listener is does not play.
const INAUDIBLE: f32 = 1e-8;

/// The waves of a scene, with the functions of `IWave` that are needed here.
pub trait Voices {
    type Voice: Copy;

    fn count(&mut self) -> usize;
    fn at(&mut self, index: usize) -> Self::Voice;

    fn volume(&mut self, voice: Self::Voice) -> f32;
    fn position(&mut self, voice: Self::Voice) -> Vec3;
    /// The distance that stands for a 2D wave's loudness.
    fn distance_2d(&mut self, voice: Self::Voice) -> f32;
    /// Plays on while the game is paused.
    fn is_sticky(&mut self, voice: Self::Voice) -> bool;
    fn is_waiting(&mut self, voice: Self::Voice) -> bool;
    fn is_terminated(&mut self, voice: Self::Voice) -> bool;
    fn is_stopped(&mut self, voice: Self::Voice) -> bool;
    fn accommodation_enabled(&mut self, voice: Self::Voice) -> bool;

    fn set_accommodation(&mut self, voice: Self::Voice, accommodation: f32);
    fn play(&mut self, voice: Self::Voice);
    fn pause(&mut self, voice: Self::Voice);
    fn stop(&mut self, voice: Self::Voice);
    fn skip(&mut self, voice: Self::Voice, delta_t: f32);
    fn advance(&mut self, voice: Self::Voice, delta_t: f32);
}

/// What both kinds of waves need to know about the frame.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub ear_accommodation: f32,
    pub sound_volume: f32,
    pub game_paused: bool,
    pub delta_t: f32,
}

impl Frame {
    fn accommodation(&self) -> f32 {
        self.ear_accommodation * self.sound_volume
    }
}

/// `VoiceBudget3DResult`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Result3D {
    pub audible: i32,
    /// Stopped because louder ones used up the budget.
    pub evicted: i32,
    pub paused: i32,
    pub total_loudness: f32,
    /// How many waves are part of `total_loudness`.
    pub loud: i32,
}

/// `Voice2DResult`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Result2D {
    pub active: i32,
    pub paused: i32,
    pub total_loudness: f32,
}

/// A wave that may play, with what decides its rank.
struct Candidate<V> {
    voice: V,
    intensity: f32,
    distance2: f32,
}

impl<V> Candidate<V> {
    fn is_louder_than(&self, accommodation: f32, limit: f32) -> bool {
        self.intensity * accommodation >= limit * self.distance2
    }

    fn loudness(&self) -> f32 {
        if self.distance2 <= self.intensity * 100.0 {
            10.0
        } else {
            self.intensity * 1000.0 / self.distance2
        }
    }

    /// The louder one first. Not a number counts as equal.
    fn rank(&self, other: &Self) -> Ordering {
        let louder = self.intensity * other.distance2 - other.intensity * self.distance2;
        if louder > 0.0 {
            Ordering::Less
        } else if louder < 0.0 {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    }
}

fn distance2(a: Vec3, b: Vec3) -> f32 {
    let [x, y, z] = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    x * x + y * y + z * z
}

/// `ApplyVoiceBudget3D`: plays the loudest `budget` waves and stops the others.
pub fn apply_3d<W: Voices>(waves: &mut W, listener: Vec3, budget: i32, frame: &Frame) -> Result3D {
    let mut result = Result3D::default();
    let accommodation = frame.accommodation();

    let mut candidates = Vec::new();
    let mut index = 0;
    while index < waves.count() {
        let voice = waves.at(index);
        index += 1;
        let intensity = waves.volume(voice);
        let distance2 = distance2(waves.position(voice), listener);
        let candidate = Candidate { voice, intensity, distance2 };

        // All four are asked whatever the others say.
        let may_play = !frame.game_paused || waves.is_sticky(voice);
        let is_loud = candidate.is_louder_than(accommodation, INAUDIBLE);
        let has_started = !waves.is_waiting(voice);
        let is_alive = !waves.is_terminated(voice);

        if may_play && is_loud && has_started && is_alive {
            candidates.push(candidate);
        } else if !may_play {
            waves.pause(voice);
            result.paused += 1;
        } else {
            waves.stop(voice);
            waves.skip(voice, frame.delta_t);
        }
    }

    qsort(&mut candidates, Candidate::rank);

    let budget = budget.max(MIN_AUDIBLE_BUDGET) as usize;
    let (audible, evicted) = candidates.split_at(budget.min(candidates.len()));
    for candidate in evicted {
        waves.stop(candidate.voice);
        waves.skip(candidate.voice, frame.delta_t);
        result.evicted += 1;
    }
    for candidate in audible {
        let voice = candidate.voice;
        if waves.accommodation_enabled(voice) {
            waves.set_accommodation(voice, accommodation);
            result.total_loudness += candidate.loudness();
            result.loud += 1;
        }
        waves.play(voice);
        // There may have been no channel for it.
        if waves.is_stopped(voice) {
            waves.skip(voice, frame.delta_t);
        }
    }
    result.audible = audible.len() as i32;
    result
}

/// `ApplyVoice2D`: every wave plays, unless the game is paused.
pub fn apply_2d<W: Voices>(waves: &mut W, frame: &Frame) -> Result2D {
    let mut result = Result2D::default();
    let mut index = 0;
    while index < waves.count() {
        let voice = waves.at(index);
        index += 1;
        // A wave that has just ended must not be paused: it would start again from the beginning.
        if waves.is_terminated(voice) {
            continue;
        }
        if waves.accommodation_enabled(voice) {
            waves.set_accommodation(voice, frame.accommodation());
            result.total_loudness += loudness_2d(waves, voice);
        }
        if !frame.game_paused || waves.is_sticky(voice) {
            waves.play(voice);
            waves.advance(voice, frame.delta_t);
            result.active += 1;
        } else {
            waves.pause(voice);
            result.paused += 1;
        }
    }
    result
}

/// Loudness of a wave without a place.
fn loudness_2d<W: Voices>(waves: &mut W, voice: W::Voice) -> f32 {
    let volume = waves.volume(voice);
    let distance = waves.distance_2d(voice);
    volume / (distance * distance)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Wave {
        volume: f32,
        position: Vec3,
        sticky: bool,
        waiting: bool,
        terminated: bool,
        no_channel: bool,
        accommodates: bool,
        accommodation: f32,
        calls: String,
    }

    fn wave(volume: f32, distance: f32) -> Wave {
        let position = [distance, 0.0, 0.0];
        Wave { volume, position, accommodates: true, ..Wave::default() }
    }

    impl Voices for Vec<Wave> {
        type Voice = usize;

        fn count(&mut self) -> usize {
            self.len()
        }
        fn at(&mut self, index: usize) -> usize {
            index
        }
        fn volume(&mut self, voice: usize) -> f32 {
            self[voice].volume
        }
        fn position(&mut self, voice: usize) -> Vec3 {
            self[voice].position
        }
        fn distance_2d(&mut self, _: usize) -> f32 {
            2.0
        }
        fn is_sticky(&mut self, voice: usize) -> bool {
            self[voice].sticky
        }
        fn is_waiting(&mut self, voice: usize) -> bool {
            self[voice].waiting
        }
        fn is_terminated(&mut self, voice: usize) -> bool {
            self[voice].terminated
        }
        fn is_stopped(&mut self, voice: usize) -> bool {
            self[voice].no_channel
        }
        fn accommodation_enabled(&mut self, voice: usize) -> bool {
            self[voice].accommodates
        }
        fn set_accommodation(&mut self, voice: usize, accommodation: f32) {
            self[voice].accommodation = accommodation;
        }
        fn play(&mut self, voice: usize) {
            self[voice].calls.push('P');
        }
        fn pause(&mut self, voice: usize) {
            self[voice].calls.push('p');
        }
        fn stop(&mut self, voice: usize) {
            self[voice].calls.push('S');
        }
        fn skip(&mut self, voice: usize, _: f32) {
            self[voice].calls.push('k');
        }
        fn advance(&mut self, voice: usize, _: f32) {
            self[voice].calls.push('a');
        }
    }

    const FRAME: Frame =
        Frame { ear_accommodation: 0.5, sound_volume: 0.5, game_paused: false, delta_t: 0.1 };

    fn calls(waves: &[Wave]) -> Vec<&str> {
        waves.iter().map(|wave| wave.calls.as_str()).collect()
    }

    #[test]
    fn the_quietest_are_evicted() {
        let mut waves: Vec<_> = (0..20).map(|i| wave(1.0, 200.0 - i as f32)).collect();
        // The budget is never below 16.
        let result = apply_3d(&mut waves, [0.0; 3], 3, &FRAME);
        assert_eq!((result.audible, result.evicted, result.loud), (16, 4, 16));
        assert!(waves[..4].iter().all(|wave| wave.calls == "Sk"));
        assert!(waves[4..].iter().all(|wave| wave.calls == "P" && wave.accommodation == 0.25));
        waves.iter_mut().for_each(|wave| wave.calls.clear());
        assert_eq!(apply_3d(&mut waves, [0.0; 3], 18, &FRAME).audible, 18);
    }

    #[test]
    fn who_may_not_play() {
        let mut waves = vec![
            wave(1.0, 5.0),
            Wave { waiting: true, ..wave(1.0, 5.0) },
            Wave { terminated: true, ..wave(1.0, 5.0) },
            wave(1e-9, 5.0),
            Wave { no_channel: true, accommodates: false, ..wave(1.0, 5.0) },
            wave(f32::NAN, 5.0),
        ];
        let result = apply_3d(&mut waves, [0.0; 3], 16, &FRAME);
        assert_eq!(calls(&waves), ["P", "Sk", "Sk", "Sk", "Pk", "Sk"]);
        assert_eq!(result, Result3D { audible: 2, total_loudness: 10.0, loud: 1, ..result });
        assert_eq!(result.evicted, 0);
    }

    #[test]
    fn a_paused_game_pauses_all_but_the_sticky() {
        let paused = Frame { game_paused: true, ..FRAME };
        let sticky = Wave { sticky: true, ..wave(4.0, 50.0) };
        let mut waves = vec![wave(1.0, 5.0), sticky, Wave { terminated: true, ..wave(1.0, 5.0) }];
        let result = apply_3d(&mut waves, [0.0; 3], 16, &paused);
        assert_eq!(calls(&waves), ["p", "P", "p"]);
        assert_eq!((result.paused, result.total_loudness), (2, 4000.0 / 2500.0));

        waves.iter_mut().for_each(|wave| wave.calls.clear());
        let result = apply_2d(&mut waves, &paused);
        // The one that has ended is left alone.
        assert_eq!(calls(&waves), ["p", "Pa", ""]);
        assert_eq!(result, Result2D { active: 1, paused: 1, total_loudness: 1.25 });
    }
}
