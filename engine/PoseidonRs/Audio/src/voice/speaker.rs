//! Plays what one player says: `PoseidonOpenAL/Voice/VoNSpeakerOpenAL.hpp`.
//!
//! If OpenAL gives no source, the speaker still takes the frames, so that they do not pile up.

use crate::openal::{self, unqueue_all, Al};
use crate::wave::right_handed;
use crate::Vec3;

/// Samples in a frame: 20 ms.
pub const FRAME: usize = 320;
const SAMPLE_RATE: i32 = 16000;
const BUFFERS: usize = 24;
/// How many buffers it needs to start.
const START_THRESHOLD: i32 = 5;
/// After this many calls without a frame it stops: about half a second.
const DRAIN_LIMIT: i32 = 30;

/// What happened in one round, for the log. Errors are those of OpenAL, 0 if there was none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Events {
    pub recycle_error: i32,
    pub queue_error: i32,
    pub play_error: i32,
    /// In the queue when it started or resumed.
    pub queued: i32,
    pub started: bool,
    /// How often its source ran dry, if it did now.
    pub resumes: Option<u32>,
    pub drained: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opened {
    Yes,
    NoSource,
    NoBuffers,
}

/// `VoNSpeakerOpenAL`
#[derive(Default)]
pub struct Speaker {
    source: u32,
    buffers: [u32; BUFFERS],
    free: Vec<u32>,
    /// One player talks to one other, who hears where he is.
    direct: bool,
    position: Vec3,
    active: bool,
    drain_frames: i32,
    level: f32,
    resumes: u32,
    events: Events,
}

impl Speaker {
    pub fn init(&mut self, al: &dyn Al) -> Opened {
        self.source = al.gen_source();
        if al.get_error() != openal::NO_ERROR {
            self.source = 0;
            return Opened::NoSource;
        }
        al.gen_buffers(&mut self.buffers);
        if al.get_error() != openal::NO_ERROR {
            al.delete_source(self.source);
            self.source = 0;
            return Opened::NoBuffers;
        }
        self.rest();
        self.place(al);
        Opened::Yes
    }

    pub fn destroy(&mut self, al: &dyn Al) {
        if self.source == 0 {
            return;
        }
        self.empty_queue(al);
        al.delete_source(self.source);
        al.delete_buffers(&self.buffers);
        self.source = 0;
        self.active = false;
        self.level = 0.0;
    }

    fn empty_queue(&self, al: &dyn Al) {
        al.source_stop(self.source);
        unqueue_all(al, self.source, |_| ());
    }

    fn rest(&mut self) {
        self.active = false;
        self.drain_frames = 0;
        self.free = self.buffers.to_vec();
    }

    pub fn set_direct(&mut self, al: &dyn Al, direct: bool) {
        self.direct = direct;
        self.place(al);
    }

    pub fn set_position(&mut self, al: &dyn Al, position: Vec3) {
        self.position = position;
        self.place(al);
    }

    fn place(&self, al: &dyn Al) {
        let source = self.source;
        if source == 0 {
            return;
        }
        let (position, max_distance, rolloff) = if self.direct {
            (right_handed(self.position), 20.0, 1.0)
        } else {
            ([0.0; 3], 1.0, 0.0)
        };
        al.source_i(source, openal::SOURCE_RELATIVE, (!self.direct).into());
        al.source_3f(source, openal::POSITION, position);
        al.source_f(source, openal::REFERENCE_DISTANCE, 1.0);
        al.source_f(source, openal::MAX_DISTANCE, max_distance);
        al.source_f(source, openal::ROLLOFF_FACTOR, rolloff);
    }

    /// `VoNSpeakerOpenAL::stopStream`
    pub fn stop(&mut self, al: &dyn Al) {
        if self.source == 0 {
            return;
        }
        self.empty_queue(al);
        // All buffers of a stopped source count as played, also those that come later. Then
        // there would never be enough of them to start again.
        al.source_rewind(self.source);
        self.rest();
    }

    /// The first part of `VoNSpeakerOpenAL::feed`. Returns how many frames to give to
    /// [`Speaker::queue`] at most, if there are so many. [`Speaker::end_feed`] comes last.
    pub fn begin_feed(&mut self, al: &dyn Al) -> usize {
        self.events = Events::default();
        if self.source == 0 {
            return usize::MAX;
        }
        // DIVERGENCE: if OpenAL does not give a buffer back, C++ takes a random number for one.
        for _ in 0..al.get_source_i(self.source, openal::BUFFERS_PROCESSED, 0) {
            let buffer = al.source_unqueue_buffer(self.source);
            // DIVERGENCE: if OpenAL did not stop the source in `stop`, some come back that are
            // free already, and C++ writes behind the end of its list.
            if buffer != 0 && self.free.len() < BUFFERS {
                self.free.push(buffer);
            }
        }
        self.events.recycle_error = al.get_error();
        self.free.len()
    }

    pub fn queue(&mut self, al: &dyn Al, frame: &[i16; FRAME]) {
        self.level = loudness(frame);
        if self.source == 0 {
            return;
        }
        if let Some(buffer) = self.free.pop() {
            let pcm: Vec<u8> = frame.iter().flat_map(|sample| sample.to_ne_bytes()).collect();
            al.buffer_data(buffer, openal::FORMAT_MONO16, &pcm, SAMPLE_RATE);
            al.source_queue_buffer(self.source, buffer);
        }
    }

    /// Starts and stops. `fed` says whether there was a frame. Returns whether it plays one.
    pub fn end_feed(&mut self, al: &dyn Al, fed: bool) -> bool {
        if self.source == 0 {
            return self.end_silent_feed(fed);
        }
        if fed {
            self.events.queue_error = al.get_error();
        }
        if !self.active {
            let queued = al.get_source_i(self.source, openal::BUFFERS_QUEUED, 0);
            if queued >= START_THRESHOLD {
                self.play(al, queued);
                self.events.started = true;
                self.active = true;
                self.drain_frames = 0;
            }
            return false;
        }

        // DIVERGENCE: if OpenAL does not tell, C++ has a random state.
        let state = al.get_source_i(self.source, openal::SOURCE_STATE, openal::INITIAL);
        if state != openal::PLAYING {
            let queued = al.get_source_i(self.source, openal::BUFFERS_QUEUED, 0);
            if queued > 0 {
                self.play(al, queued);
                self.resumes = self.resumes.wrapping_add(1);
                self.events.resumes = Some(self.resumes);
            }
        }
        if fed {
            self.drain_frames = 0;
        } else {
            self.drain_frames += 1;
            if self.drain_frames > DRAIN_LIMIT {
                self.stop(al);
                self.level = 0.0;
                self.events.drained = true;
            }
        }
        fed
    }

    fn play(&mut self, al: &dyn Al, queued: i32) {
        al.source_play(self.source);
        self.events.play_error = al.get_error();
        self.events.queued = queued;
    }

    fn end_silent_feed(&mut self, fed: bool) -> bool {
        if fed {
            self.active = true;
            self.drain_frames = 0;
        } else if self.active {
            self.drain_frames += 1;
            if self.drain_frames > DRAIN_LIMIT {
                self.active = false;
                self.level = 0.0;
                self.drain_frames = 0;
            }
        }
        fed
    }

    /// Since [`Speaker::begin_feed`].
    pub fn events(&self) -> &Events {
        &self.events
    }
    pub fn is_active(&self) -> bool {
        self.active
    }
    /// How loud the last frame is, from 0 to 1.
    pub fn level(&self) -> f32 {
        self.level
    }
    /// 0 if there is none.
    pub fn source(&self) -> u32 {
        self.source
    }
}

fn loudness(frame: &[i16; FRAME]) -> f32 {
    let sum: f64 = frame.iter().map(|&sample| f64::from(sample) * f64::from(sample)).sum();
    ((sum / FRAME as f64).sqrt() / 32768.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeAl;

    fn feed(al: &FakeAl, speaker: &mut Speaker, frames: usize) -> bool {
        let count = speaker.begin_feed(al).min(frames);
        (0..count).for_each(|_| speaker.queue(al, &[16384; FRAME]));
        speaker.end_feed(al, count > 0)
    }

    fn opened(al: &FakeAl) -> Speaker {
        let mut speaker = Speaker::default();
        assert_eq!(speaker.init(al), Opened::Yes);
        speaker
    }

    #[test]
    fn starts_resumes_and_stops() {
        let al = FakeAl::default();
        let mut speaker = opened(&al);
        assert!(!feed(&al, &mut speaker, 4) && !speaker.is_active());
        assert!(!feed(&al, &mut speaker, 1) && speaker.is_active());
        assert!(speaker.events().started);
        assert_eq!((speaker.events().queued, speaker.level()), (5, 0.5));

        // It ran dry.
        al.advance(5, 0, 0.0);
        assert!(feed(&al, &mut speaker, 1));
        assert_eq!(speaker.events().resumes, Some(1));

        for _ in 0..DRAIN_LIMIT {
            feed(&al, &mut speaker, 0);
            assert!(speaker.is_active());
        }
        feed(&al, &mut speaker, 0);
        assert!(speaker.events().drained && !speaker.is_active());
        // And again.
        feed(&al, &mut speaker, 5);
        assert!(speaker.is_active());
    }

    #[test]
    fn takes_no_more_than_it_has_room_for() {
        let al = FakeAl::default();
        let mut speaker = opened(&al);
        feed(&al, &mut speaker, 30);
        assert_eq!(speaker.begin_feed(&al), 0);
        al.advance(3, 0, 0.0);
        assert_eq!(speaker.begin_feed(&al), 3);
        speaker.stop(&al);
        assert_eq!(speaker.begin_feed(&al), BUFFERS);
    }

    #[test]
    fn has_no_more_buffers_if_the_source_did_not_stop() {
        let al = FakeAl::default();
        let mut speaker = opened(&al);
        feed(&al, &mut speaker, 5);
        al.fail_in.set(1);
        speaker.stop(&al);
        al.advance(5, 0, 0.0);
        assert_eq!(speaker.begin_feed(&al), BUFFERS);
    }

    #[test]
    fn listens_without_a_source() {
        for (fail, expected) in [(1, Opened::NoSource), (2, Opened::NoBuffers)] {
            let al = FakeAl::default();
            al.fail_in.set(fail);
            let mut speaker = Speaker::default();
            assert_eq!(speaker.init(&al), expected);
            al.take_log();
            assert!(feed(&al, &mut speaker, 3) && speaker.is_active());
            (0..=DRAIN_LIMIT).for_each(|_| assert!(!feed(&al, &mut speaker, 0)));
            assert!(!speaker.is_active() && speaker.level() == 0.0);
            speaker.destroy(&al);
            assert!(al.take_log().is_empty());
        }
    }

    #[test]
    fn only_direct_speech_has_a_place() {
        let al = FakeAl::default();
        let mut speaker = opened(&al);
        speaker.set_position(&al, [1.0, 0.0, 0.0]);
        let place = |call: &String| call.starts_with("source_3f 1 4100 bf800000");
        assert!(!al.take_log().iter().any(place));
        speaker.set_direct(&al, true);
        assert!(al.take_log().iter().any(place));
    }
}
