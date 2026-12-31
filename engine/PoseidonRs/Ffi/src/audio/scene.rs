//! For `Audio/Core/VoiceBudget.cpp` and `Audio/SoundScene.cpp`.

use std::ffi::c_void;

use poseidon_audio::budget::{self, Frame, Voices};
use poseidon_audio::loudness::{self, LoudnessHistory};
use poseidon_audio::{math, Vec3};

/// An `IWave`.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Voice(*mut c_void);

type Ask<T> = unsafe extern "C" fn(voice: Voice) -> T;
type Tell = unsafe extern "C" fn(voice: Voice, value: f32);

/// A list of waves and what `IWave` can do. Called while the list may change.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VoiceCalls {
    list: *mut c_void,
    count: unsafe extern "C" fn(list: *mut c_void) -> usize,
    at: unsafe extern "C" fn(list: *mut c_void, index: usize) -> Voice,
    volume: Ask<f32>,
    position: unsafe extern "C" fn(voice: Voice, position: *mut Vec3),
    distance_2d: Ask<f32>,
    is_sticky: Ask<bool>,
    is_waiting: Ask<bool>,
    is_terminated: Ask<bool>,
    is_stopped: Ask<bool>,
    accommodation_enabled: Ask<bool>,
    set_accommodation: Tell,
    play: Ask<()>,
    pause: Ask<()>,
    stop: Ask<()>,
    skip: Tell,
    advance: Tell,
}

/// The functions of [`VoiceCalls`] with one argument, or with one more.
macro_rules! forward {
    ($($name:ident($($value:ident)?) -> $result:ty;)*) => {
        $(fn $name(&mut self, voice: Voice $(, $value: f32)?) -> $result {
            // SAFETY: promised by the callers of the two functions below; voices come from `at`.
            unsafe { (self.$name)(voice $(, $value)?) }
        })*
    };
}

impl Voices for VoiceCalls {
    type Voice = Voice;

    fn count(&mut self) -> usize {
        // SAFETY: as in `forward`.
        unsafe { (self.count)(self.list) }
    }

    fn at(&mut self, index: usize) -> Voice {
        // SAFETY: as in `forward`; the index is below the count.
        unsafe { (self.at)(self.list, index) }
    }

    fn position(&mut self, voice: Voice) -> Vec3 {
        let mut position = [0.0; 3];
        // SAFETY: as in `forward`.
        unsafe { (self.position)(voice, &mut position) };
        position
    }

    forward! {
        volume() -> f32;
        distance_2d() -> f32;
        is_sticky() -> bool;
        is_waiting() -> bool;
        is_terminated() -> bool;
        is_stopped() -> bool;
        accommodation_enabled() -> bool;
        set_accommodation(accommodation) -> ();
        play() -> ();
        pause() -> ();
        stop() -> ();
        skip(delta_t) -> ();
        advance(delta_t) -> ();
    }
}

#[repr(C)]
pub struct BudgetInput {
    listener: Vec3,
    ear_accommodation: f32,
    sound_volume: f32,
    delta_t: f32,
    max_audible: i32,
    game_paused: bool,
}

impl BudgetInput {
    fn frame(&self) -> Frame {
        Frame {
            ear_accommodation: self.ear_accommodation,
            sound_volume: self.sound_volume,
            game_paused: self.game_paused,
            delta_t: self.delta_t,
        }
    }
}

#[repr(C)]
pub struct BudgetResult {
    /// 2D waves: how many are active.
    audible: i32,
    evicted: i32,
    paused: i32,
    loud: i32,
    total_loudness: f32,
}

/// # Safety
/// The functions in `voices` must be callable with `list` or with what `at` returns.
#[no_mangle]
pub unsafe extern "C" fn prs_voice_budget_3d(
    voices: &VoiceCalls,
    input: &BudgetInput,
) -> BudgetResult {
    let mut voices = *voices;
    let result = budget::apply_3d(&mut voices, input.listener, input.max_audible, &input.frame());
    BudgetResult {
        audible: result.audible,
        evicted: result.evicted,
        paused: result.paused,
        loud: result.loud,
        total_loudness: result.total_loudness,
    }
}

/// # Safety
/// As for `prs_voice_budget_3d`.
#[no_mangle]
pub unsafe extern "C" fn prs_voice_budget_2d(
    voices: &VoiceCalls,
    input: &BudgetInput,
) -> BudgetResult {
    let mut voices = *voices;
    let result = budget::apply_2d(&mut voices, &input.frame());
    BudgetResult {
        audible: result.active,
        evicted: 0,
        paused: result.paused,
        loud: 0,
        total_loudness: result.total_loudness,
    }
}

/// `rest` is not looked at if the time of the target has come.
#[no_mangle]
pub extern "C" fn prs_volume_fade(
    volume: f32,
    target: f32,
    arrived: bool,
    rest: f32,
    delta_t: f32,
) -> f32 {
    loudness::fade(volume, target, (!arrived).then_some(rest), delta_t)
}

#[no_mangle]
pub extern "C" fn prs_loudness_history_new() -> Box<LoudnessHistory> {
    Box::default()
}

/// The accommodation of the ear after a frame of this loudness.
#[no_mangle]
pub extern "C" fn prs_ear_accommodate(
    history: &mut LoudnessHistory,
    accommodation: f32,
    loudness: f32,
    delta_t: f32,
) -> f32 {
    let max = history.advance(loudness, delta_t);
    loudness::accommodate(accommodation, max, delta_t)
}

#[no_mangle]
pub extern "C" fn prs_device_preview_offset(now_ms: u32, anchor_ms: u32, length: f32) -> f32 {
    math::device_preview_offset(now_ms, anchor_ms, length)
}
