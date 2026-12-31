//! A sound that can be played: `PoseidonOpenAL/WaveOAL.cpp`.
//!
//! The C++ class keeps the lock, the threads, the chain of waves that follow each other and the
//! callbacks. Where one of those is needed, a function here returns what has to be done.
//! Everything here runs on the main thread; the rest is in [`Shared`].
//!
//! Left out: `WaveOAL::Load`, which nothing calls.

use std::ffi::c_long;
use std::sync::atomic::Ordering::{AcqRel, Acquire, Release};
use std::sync::Arc;

use poseidon_formats::wave::WaveFormat;

use crate::math;
use crate::openal::{self, unqueue_all, Al};
use crate::pcm_cache::PcmCache;
use crate::stream::{buffer_format, byte_rate, LoadState, Pumped, Ring, Samples, Shared};
use crate::system::System;
use crate::Vec3;

/// `WaveKind`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    #[default]
    Effect,
    Speech,
    Music,
}

/// `WaveState`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum WaveState {
    Created,
    WaitingDeferred,
    Playing,
    Paused,
    StoppedReplayable,
    Terminal,
}

/// What [`Wave::start`] leaves to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Step {
    Nothing,
    /// It plays now: call the `OnPlay` callback.
    Started,
    /// It is over: call the `OnTerminate` callback.
    Ended,
    /// Call [`Shared::decode_pcm`], on any thread, and then [`Wave::start`] again.
    Decode,
    /// Call [`Shared::decode_chunk`] without the lock, and then [`Wave::start_stream`].
    DecodeChunk,
    /// These are about errors; see [`Wave::error`].
    BufferFailed,
    SourceFailed,
    StreamBuffersFailed,
    StreamSourceFailed,
    StreamUploadFailed,
}

/// Volume changes that the game logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VolumeLog {
    pub changed: bool,
    /// A 3D wave is played as 2D, louder.
    pub boosted: bool,
}

/// An opened sound file.
pub struct File {
    pub samples: Box<dyn Samples>,
    pub format: WaveFormat,
    /// Of all samples together, in bytes.
    pub size: i32,
}

/// Bytes per second, and per sample, of a pause: one per millisecond.
const PAUSE_CLOCK: (c_long, i32) = (1000, 1);

const NO_FORMAT: WaveFormat = WaveFormat {
    tag: 0,
    channels: 0,
    samples_per_sec: 0,
    avg_bytes_per_sec: 0,
    block_align: 0,
    bits_per_sample: 0,
    extra_size: 0,
};

pub struct Wave {
    shared: Arc<Shared>,
    buffer: u32,

    playing: bool,
    want_playing: bool,
    paused: bool,
    ever_played: bool,
    terminated: bool,
    loaded: bool,
    /// A streamed wave should be playing, even if its source ran out of samples.
    stream_intent: bool,

    /// In bytes. Below 0 while it waits.
    position_bytes: i32,
    /// As wide as in C++, which matters for broken files with a rate above 2^31.
    frequency: c_long,
    channels: i32,
    sample_size: i32,
    file_max_volume: f32,

    is_3d: bool,
    created_as_3d: bool,
    position_valid: bool,
    // DIVERGENCE: in C++ these two are whatever was in memory until they are set.
    position: Vec3,
    velocity: Vec3,

    kind: Kind,
    volume: f32,
    accommodation: f32,
    accommodation_enabled: bool,
    volume_adjust: f32,
    /// What the source was told last.
    gain: f32,
    pitch: f32,
    preview_mute: bool,
    stop_threshold: f32,
    /// Where to start, once.
    seek_seconds: f32,

    error: i32,
    log: VolumeLog,
}

impl Wave {
    /// A wave of the samples in a file. Without a file, or if its size makes no sense, it is a
    /// wave that cannot be played.
    pub fn new(
        name: &[u8],
        streamed: bool,
        is_3d: bool,
        file: Option<File>,
        cache: Arc<PcmCache>,
        system: &System,
    ) -> Self {
        let Some(File { samples, format, size: size @ 1.. }) = file else {
            let wave = Self::with(Shared::new(name, streamed, NO_FORMAT, 0, None, cache), system);
            wave.shared.load_error.store(true, Release);
            return Self { is_3d, created_as_3d: is_3d, ..wave };
        };
        let (frequency, channels) = (format.samples_per_sec as c_long, format.channels.into());
        let sample_size = (format.bits_per_sample / 8).into();
        let file_max_volume = if format.avg_bytes_per_sec > 0 { 1.0 } else { 0.0 };
        let shared = Shared::new(name, streamed, format, size as u32, Some(samples), cache);
        Self {
            frequency,
            channels,
            sample_size,
            file_max_volume,
            is_3d,
            created_as_3d: is_3d,
            ..Self::with(shared, system)
        }
    }

    /// Like [`Wave::new`], for a file in memory. If it cannot be played it still counts time,
    /// like a pause.
    pub fn from_memory(
        is_3d: bool,
        file: Option<File>,
        cache: Arc<PcmCache>,
        system: &System,
    ) -> Self {
        let mut wave = Self::new(b"", false, is_3d, file, cache, system);
        if wave.load_error() {
            (wave.frequency, wave.sample_size) = PAUSE_CLOCK;
        }
        wave
    }

    /// Silence of this many seconds.
    pub fn pause(delay: f32, cache: Arc<PcmCache>, system: &System) -> Self {
        let mut wave = Self::with(Shared::new(b"", false, NO_FORMAT, 0, None, cache), system);
        (wave.frequency, wave.sample_size) = PAUSE_CLOCK;
        if delay > 0.0 {
            wave.position_bytes = math::to_int(delay * -1000.0);
        }
        wave
    }

    fn with(shared: Shared, system: &System) -> Self {
        Self {
            shared: Arc::new(shared),
            buffer: 0,
            playing: false,
            want_playing: false,
            paused: false,
            ever_played: false,
            terminated: false,
            loaded: false,
            stream_intent: false,
            position_bytes: 0,
            frequency: 0,
            channels: 0,
            sample_size: 0,
            file_max_volume: 0.0,
            is_3d: false,
            created_as_3d: false,
            position_valid: false,
            position: [0.0; 3],
            velocity: [0.0; 3],
            kind: Kind::Effect,
            volume: 1.0,
            accommodation: 1.0,
            accommodation_enabled: true,
            volume_adjust: system.volume_adjust(Kind::Effect),
            gain: 0.0,
            pitch: 1.0,
            preview_mute: false,
            stop_threshold: f32::MAX,
            seek_seconds: 0.0,
            error: openal::NO_ERROR,
            log: VolumeLog::default(),
        }
    }

    /// For the streaming thread and for decoding.
    pub fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }

    fn source(&self) -> u32 {
        self.shared.source.load(Acquire)
    }

    fn set_source(&self, source: u32) {
        self.shared.source.store(source, Release);
    }

    pub fn looping(&self) -> bool {
        self.shared.looping.load(Acquire)
    }

    pub fn has_source(&self) -> bool {
        self.source() != 0
    }

    pub fn load_error(&self) -> bool {
        self.shared.load_error.load(Acquire)
    }

    fn fail(&self) {
        self.shared.load_error.store(true, Release);
        self.shared.set_load_state(LoadState::Failed);
    }

    /// `WaveOAL::UploadAlBuffer`: from [`Shared::pending`] to an OpenAL buffer with a source.
    fn upload(&mut self, al: &dyn Al, system: &mut System) -> Result<(), Step> {
        let shared = Arc::clone(&self.shared);
        let pcm = std::mem::take(&mut *shared.pending.lock().unwrap_or_else(|e| e.into_inner()));
        al.get_error();
        let mut buffer = [0];
        al.gen_buffers(&mut buffer);
        let frequency = shared.format.samples_per_sec as i32;
        al.buffer_data(buffer[0], buffer_format(&shared.format), &pcm, frequency);
        self.error = al.get_error();
        if self.error != openal::NO_ERROR {
            al.delete_buffers(&buffer);
            self.fail();
            system.alloc_failures += 1;
            return Err(Step::BufferFailed);
        }

        let source = al.gen_source();
        self.error = al.get_error();
        if self.error != openal::NO_ERROR || source == 0 {
            al.delete_buffers(&buffer);
            self.fail();
            system.alloc_failures += 1;
            return Err(Step::SourceFailed);
        }
        self.buffer = buffer[0];
        self.set_source(source);
        al.source_i(source, openal::BUFFER, self.buffer as i32);
        self.apply_3d(al);
        self.apply_volume(al);
        self.loaded = true;
        shared.set_load_state(LoadState::Resident);
        Ok(())
    }

    /// `WaveOAL::OpenStreaming`: gets buffers and a source, and starts at the beginning.
    pub fn open_streaming(&mut self, al: &dyn Al) -> Result<(), Step> {
        let shared = &self.shared;
        if self.load_error() {
            return Ok(());
        }
        let Some(chunk_bytes) = shared.chunk_size() else {
            shared.load_error.store(true, Release);
            return Ok(());
        };
        shared.chunk_bytes.store(chunk_bytes, Release);
        shared.rewind();
        shared.set_decoding(false);
        shared.aborted.store(false, Release);
        let mut ring = shared.ring();
        ring.in_flight = 0;
        ring.free.clear();
        if ring.buffers[0] == 0 {
            al.get_error();
            al.gen_buffers(&mut ring.buffers);
            if al.get_error() != openal::NO_ERROR {
                self.fail();
                return Err(Step::StreamBuffersFailed);
            }
            ring.free = ring.buffers.to_vec();
        }
        if !self.has_source() {
            al.get_error();
            let source = al.gen_source();
            let error = al.get_error();
            self.set_source(source);
            if error != openal::NO_ERROR || source == 0 {
                self.fail();
                return Err(Step::StreamSourceFailed);
            }
        }
        Ok(())
    }

    /// `WaveOAL::DoPlay`: plays it, or gets it one step closer to that.
    pub fn start(&mut self, al: &dyn Al, system: &mut System) -> Step {
        if self.terminated
            || self.playing
            || (self.is_3d && !self.position_valid)
            || self.position_bytes < 0
            || self.load_error()
        {
            return Step::Nothing;
        }

        if !self.loaded {
            if self.shared.streamed {
                self.stream_intent = true;
                if self.shared.ring().buffers[0] == 0 {
                    if let Err(step) = self.open_streaming(al) {
                        return step;
                    }
                    if self.load_error() {
                        return Step::Nothing;
                    }
                }
                self.loaded = true;
                self.shared.set_load_state(LoadState::Resident);
                if self.kind == Kind::Speech
                    && self.shared.ring().in_flight == 0
                    && self.shared.queued_chunks() == 0
                    && !self.shared.is_decoding()
                {
                    self.shared.set_decoding(true);
                    return Step::DecodeChunk;
                }
                self.start_first_chunk(al);
                return Step::Nothing;
            }
            if self.shared.begin_load() {
                return Step::Decode;
            }
            if self.shared.load_state() == LoadState::UploadPending {
                if let Err(step) = self.upload(al, system) {
                    return step;
                }
            }
            if !self.loaded {
                return Step::Nothing;
            }
        }
        if !self.has_source() {
            return Step::Nothing;
        }

        if self.shared.streamed {
            self.stream_intent = true;
            self.keep_streaming(al);
            self.apply_all(al);
            self.attach_reverb(al, system);
            self.play_stream(al);
            return Step::Nothing;
        }

        let size = self.shared.size;
        if self.position_bytes >= size as i32 && size > 0 {
            if math::should_terminate(self.position_bytes, size, self.looping()) {
                self.finish();
                return Step::Ended;
            }
            self.position_bytes = math::wrap_position(self.position_bytes, size, self.looping());
        }

        let source = self.source();
        self.apply_all(al);
        self.attach_reverb(al, system);
        al.source_i(source, openal::LOOPING, self.looping().into());
        al.source_play(source);
        // Only a source that plays can be told where to be.
        if self.position_bytes > 0 && size > 0 {
            al.get_error();
            al.source_i(source, openal::BYTE_OFFSET, self.position_bytes);
            al.get_error();
        }
        if self.seek_seconds > 0.0 {
            let length = self.length();
            let seek = if length > 0.0 { self.seek_seconds % length } else { 0.0 };
            if seek > 0.0 {
                al.get_error();
                al.source_f(source, openal::SEC_OFFSET, seek);
                al.get_error();
            }
            self.seek_seconds = 0.0;
        }
        self.paused = false;
        self.playing = true;
        self.terminated = false;
        Step::Started
    }

    /// Goes on after [`Step::DecodeChunk`].
    pub fn start_stream(&mut self, al: &dyn Al) -> Step {
        self.shared.set_decoding(false);
        let pumped = self.shared.pump(al, false);
        self.start_first_chunk(al);
        if pumped == Pumped::UploadFailed {
            Step::StreamUploadFailed
        } else {
            Step::Nothing
        }
    }

    fn start_first_chunk(&mut self, al: &dyn Al) {
        self.keep_streaming(al);
        // It starts here even if it just did, and without reverb.
        if self.shared.ring().in_flight > 0 {
            self.apply_all(al);
            self.play_stream(al);
        }
    }

    fn play_stream(&mut self, al: &dyn Al) {
        // Decoding goes round, not the source.
        al.source_i(self.source(), openal::LOOPING, false.into());
        self.play_source(al);
    }

    fn play_source(&mut self, al: &dyn Al) {
        al.source_play(self.source());
        self.playing = true;
        self.ever_played = true;
        self.terminated = false;
    }

    /// `WaveOAL::UpdateStreamingPlayback`: starts a streamed wave again if it should play and
    /// its source had nothing left, or nothing yet.
    pub fn keep_streaming(&mut self, al: &dyn Al) {
        let shared = &self.shared;
        let source = self.source();
        if !shared.streamed
            || source == 0
            || self.load_error()
            || shared.aborted.load(Acquire)
            || !self.stream_intent
            || self.paused
            || self.terminated
            || shared.eof.load(Acquire)
        {
            return;
        }
        let state = al.get_source_i(source, openal::SOURCE_STATE, openal::INITIAL);
        if state != openal::PLAYING
            && state != openal::PAUSED
            && al.get_source_i(source, openal::BUFFERS_QUEUED, 0) > 0
        {
            self.play_source(al);
        }
    }

    /// `WaveOAL::DoStop`: it can go on from here; a streamed one only from the beginning.
    pub fn stop(&mut self, al: &dyn Al) {
        self.want_playing = false;
        self.stream_intent = false;
        self.paused = false;
        if !self.playing {
            return;
        }
        let source = self.source();
        if source != 0 {
            if self.shared.streamed {
                al.source_stop(source);
                let mut ring = self.shared.ring();
                unqueue_all(al, source, |buffer| {
                    if buffer != 0 {
                        ring.free.push(buffer);
                    }
                });
                ring.in_flight = 0;
                self.shared.rewind();
            } else {
                self.store_position(al);
                al.source_stop(source);
            }
        }
        self.playing = false;
    }

    /// Whether [`Wave::unload`] has to be preceded by [`Shared::abort`].
    pub fn unload_waits(&self) -> bool {
        self.loaded && self.shared.streamed
    }

    /// `WaveOAL::Unload`: gives everything back to OpenAL. It loads again when it has to.
    pub fn unload(&mut self, al: &dyn Al) {
        if !self.loaded {
            return;
        }
        self.release(al);
        self.loaded = false;
        self.shared.set_load_state(LoadState::NotStarted);
    }

    /// For the end of the wave: deletes what it has in OpenAL.
    pub fn release(&mut self, al: &dyn Al) {
        let source = self.source();
        if source != 0 {
            al.source_stop(source);
            if self.shared.streamed {
                unqueue_all(al, source, |_| ());
            }
            al.delete_source(source);
            self.set_source(0);
        }
        if self.buffer != 0 {
            al.delete_buffers(&[self.buffer]);
            self.buffer = 0;
        }
        let mut ring = self.shared.ring();
        if ring.buffers[0] != 0 {
            al.delete_buffers(&ring.buffers);
            *ring = Ring::default();
            self.shared.rewind();
        }
    }

    /// `WaveOAL::Pause`
    pub fn pause_playing(&mut self, al: &dyn Al) {
        if !self.playing {
            return;
        }
        let source = self.source();
        if source != 0 {
            if !self.shared.streamed {
                self.store_position(al);
            }
            al.source_pause(source);
        }
        self.playing = false;
        self.paused = true;
        self.want_playing = false;
    }

    /// `WaveOAL::Play`: it starts with the next [`Wave::start`].
    pub fn play(&mut self) {
        if !self.terminated && !self.playing {
            self.want_playing = true;
            self.ever_played = true;
        }
    }

    pub fn resume(&mut self) {
        if !self.terminated && !self.load_error() && !self.playing {
            self.paused = false;
            self.want_playing = true;
        }
    }

    pub fn clear_want_playing(&mut self) {
        self.want_playing = false;
    }

    /// The rest of `WaveOAL::Restart`, once it is stopped and unloaded.
    pub fn restart(&mut self) {
        self.terminated = false;
        self.position_bytes = 0;
        self.ever_played = true;
        self.seek_seconds = 0.0;
    }

    fn store_position(&mut self, al: &dyn Al) {
        al.get_error();
        let position = al.get_source_i(self.source(), openal::BYTE_OFFSET, 0);
        if al.get_error() == openal::NO_ERROR && position >= 0 {
            self.position_bytes = position;
        }
    }

    /// `WaveOAL::GetCurrentOffsetSeconds`
    pub fn offset_seconds(&self, al: &dyn Al) -> f32 {
        let source = self.source();
        if source != 0 && self.shared.streamed {
            al.get_error();
            let mut in_buffer = al.get_source_i(source, openal::BYTE_OFFSET, 0);
            if al.get_error() != openal::NO_ERROR || in_buffer < 0 {
                in_buffer = 0;
            }
            // C++ has the format from when it got the source.
            let (_, bytes_per_second) = byte_rate(&self.shared.format);
            if bytes_per_second <= 0 {
                return 0.0;
            }
            let bytes = self.shared.consumed.load(Acquire) + i64::from(in_buffer);
            return bytes as f32 / bytes_per_second as f32;
        }
        if source != 0 {
            al.get_error();
            let seconds = al.get_source_f(source, openal::SEC_OFFSET, 0.0);
            if al.get_error() == openal::NO_ERROR {
                return seconds;
            }
        }
        self.seconds(self.position_bytes as f32)
    }

    /// In seconds.
    pub fn length(&self) -> f32 {
        self.seconds(self.shared.size as f32)
    }

    fn seconds(&self, bytes: f32) -> f32 {
        if self.frequency <= 0 || self.channels <= 0 || self.sample_size <= 0 {
            return 0.0;
        }
        // DIVERGENCE: undefined in C++ if the rate does not fit.
        let per_second =
            (self.frequency as i32).wrapping_mul(self.channels).wrapping_mul(self.sample_size);
        if per_second > 0 {
            bytes / per_second as f32
        } else {
            0.0
        }
    }

    /// The first half of `WaveOAL::Repeat`. If this returns true, stop it and start it before
    /// [`Wave::apply_looping`].
    pub fn repeat(&mut self, times: i32) -> bool {
        let looping = times >= 2;
        self.shared.looping.store(looping, Release);
        looping && self.playing && self.has_source()
    }

    pub fn apply_looping(&self, al: &dyn Al) {
        if self.has_source() && !self.shared.streamed {
            al.source_i(self.source(), openal::LOOPING, self.looping().into());
        }
    }

    pub fn last_loop(&mut self, al: &dyn Al) {
        if self.shared.looping.swap(false, AcqRel) {
            self.apply_looping(al);
        }
    }

    pub fn play_until(&mut self, al: &dyn Al, threshold: f32) {
        self.stop_threshold = threshold;
        self.shared.looping.store(true, Release);
        self.apply_looping(al);
    }

    /// `WaveOAL::SetStopValue`. If this returns true, stop and unload it.
    pub fn stop_value_reached(&mut self, time: f32) -> bool {
        let reached = time > self.stop_threshold;
        self.terminated |= reached;
        reached
    }

    /// `WaveOAL::Skip`: moves a wave that does not play. If this returns true, stop and unload
    /// it, then call [`Wave::finish`].
    pub fn skip(&mut self, delta_t: f32) -> bool {
        if self.frequency <= 0 || self.sample_size <= 0 {
            return false;
        }
        let skip = math::time_to_position(delta_t, self.frequency, self.sample_size);
        // DIVERGENCE: undefined in C++ if the position does not fit.
        self.position_bytes = self.position_bytes.wrapping_add(skip);
        let size = self.shared.size;
        if self.position_bytes < size as i32 {
            return false;
        }
        if size == 0 || !self.looping() {
            return true;
        }
        self.position_bytes = math::wrap_position(self.position_bytes, size, true);
        false
    }

    /// `WaveOAL::Advance`, like [`Wave::skip`].
    pub fn advance(&mut self, delta_t: f32) -> bool {
        let moves = !self.playing && !(self.want_playing && self.position_bytes >= 0);
        moves && self.skip(delta_t)
    }

    /// It is at its end.
    pub fn finish(&mut self) {
        self.terminated = true;
        self.position_bytes = self.shared.size as i32;
    }

    /// `WaveOAL::IsStreamingUnderrun`: the source may stop, but there is more to come.
    fn is_underrun(&self) -> bool {
        let ended = self.shared.eof.load(Acquire) && self.shared.ring().in_flight == 0;
        self.shared.streamed && !ended
    }

    /// Whether the source came to its end by itself since the last time.
    fn ends(&mut self, al: &dyn Al) -> bool {
        let state = al.get_source_i(self.source(), openal::SOURCE_STATE, openal::STOPPED);
        let ends = state == openal::STOPPED && self.playing && !self.is_underrun();
        if ends {
            self.playing = false;
            self.terminated = true;
            self.stream_intent = false;
        }
        ends
    }

    /// The first half of `WaveOAL::IsStopped`. If this returns true, call the `OnTerminate`
    /// callback. In any case then [`Wave::is_playing`] tells.
    pub fn poll_stopped(&mut self, al: &dyn Al) -> bool {
        !self.want_playing && self.has_source() && self.ends(al)
    }

    /// The same for `WaveOAL::IsTerminated`, where [`Wave::is_terminated`] tells.
    pub fn poll_terminated(&mut self, al: &dyn Al) -> bool {
        let playing = self.playing && !self.want_playing && !self.terminated;
        playing && self.has_source() && self.ends(al)
    }

    pub fn is_terminated(&mut self) -> bool {
        self.terminated |= self.load_error();
        self.terminated
    }

    pub fn is_waiting(&self) -> bool {
        self.position_bytes < 0
    }

    pub fn state(&self) -> WaveState {
        if self.terminated || self.load_error() {
            WaveState::Terminal
        } else if self.paused {
            WaveState::Paused
        } else if self.playing {
            WaveState::Playing
        } else if self.want_playing {
            WaveState::WaitingDeferred
        } else if self.ever_played {
            WaveState::StoppedReplayable
        } else {
            WaveState::Created
        }
    }

    fn apply_all(&mut self, al: &dyn Al) {
        self.apply_3d(al);
        self.apply_volume(al);
        self.apply_pitch(al);
    }

    fn accommodation_used(&self) -> f32 {
        if self.accommodation_enabled {
            self.accommodation
        } else {
            1.0
        }
    }

    /// `WaveOAL::ApplyVolume`
    fn apply_volume(&mut self, al: &dyn Al) {
        let source = self.source();
        if source == 0 {
            return;
        }
        if self.preview_mute {
            if self.gain != 0.0 {
                al.source_f(source, openal::GAIN, 0.0);
                self.gain = 0.0;
            }
            return;
        }
        let gain = if self.is_3d {
            math::gain_3d(self.volume_adjust)
        } else if self.created_as_3d {
            self.log.boosted = true;
            let gain = self.volume * self.accommodation_used() * self.volume_adjust * 100.0;
            if gain > 1.0 {
                1.0
            } else {
                gain
            }
        } else {
            let accommodation = self.accommodation_enabled.then_some(self.accommodation);
            math::gain_2d(self.volume, accommodation, self.volume_adjust)
        };
        if !self.playing {
            al.source_f(source, openal::GAIN, gain);
        } else if (gain - self.gain).abs() > 1e-2 * gain {
            al.source_f(source, openal::GAIN, gain);
            self.log.changed = true;
        }
        self.gain = gain;
    }

    fn apply_3d(&self, al: &dyn Al) {
        let source = self.source();
        if source == 0 {
            return;
        }
        al.source_i(source, openal::SOURCE_RELATIVE, (!self.is_3d).into());
        if !self.is_3d {
            al.source_3f(source, openal::POSITION, [0.0; 3]);
            al.source_3f(source, openal::VELOCITY, [0.0; 3]);
            return;
        }
        al.source_3f(source, openal::POSITION, right_handed(self.position));
        al.source_3f(source, openal::VELOCITY, right_handed(self.velocity));
        let reference = math::reference_distance(self.volume, self.accommodation_used());
        al.source_f(source, openal::REFERENCE_DISTANCE, reference);
        al.source_f(source, openal::MAX_DISTANCE, math::max_distance(reference));
        al.source_f(source, openal::ROLLOFF_FACTOR, 1.0);
    }

    fn apply_pitch(&self, al: &dyn Al) {
        if self.has_source() && self.frequency > 0 && self.pitch > 0.0 {
            let pitch = math::pitch_ratio(self.pitch, self.frequency);
            al.source_f(self.source(), openal::PITCH, pitch);
        }
    }

    fn send_to_reverb(&self, al: &dyn Al, slot: i32) {
        if self.has_source() {
            let send = [slot, 0, openal::FILTER_NULL];
            al.source_3i(self.source(), openal::AUXILIARY_SEND_FILTER, send);
        }
    }

    fn attach_reverb(&self, al: &dyn Al, system: &System) {
        if let Some(slot) = system.reverb_slot() {
            self.send_to_reverb(al, slot as i32);
        }
    }

    pub fn detach_reverb(&self, al: &dyn Al) {
        self.send_to_reverb(al, openal::EFFECTSLOT_NULL);
    }

    /// `frequency` is relative to that of the file; if it is not above 0 it stays as it was.
    pub fn set_volume(&mut self, al: &dyn Al, volume: f32, frequency: f32) {
        self.volume = volume;
        if frequency > 0.0 {
            self.pitch = frequency;
        }
        self.apply_pitch(al);
        self.apply_volume(al);
        if self.is_3d {
            self.apply_3d(al);
        }
    }

    /// After the volume controls have moved.
    pub fn update_volume_adjust(&mut self, al: &dyn Al, system: &System) {
        self.volume_adjust = system.volume_adjust(self.kind);
        self.apply_volume(al);
    }

    pub fn set_kind(&mut self, al: &dyn Al, system: &System, kind: Kind) {
        self.kind = kind;
        self.update_volume_adjust(al, system);
    }

    pub fn set_position(&mut self, al: &dyn Al, position: Vec3, velocity: Vec3) {
        self.position = position;
        self.velocity = velocity;
        self.position_valid = true;
        self.apply_3d(al);
    }

    pub fn set_3d(&mut self, al: &dyn Al, is_3d: bool) {
        self.is_3d = is_3d;
        self.apply_3d(al);
        self.apply_volume(al);
    }

    pub fn set_accommodation(&mut self, al: &dyn Al, accommodation: f32) {
        self.accommodation = accommodation;
        self.apply_volume(al);
    }

    pub fn enable_accommodation(&mut self, enable: bool) {
        self.accommodation_enabled = enable;
    }

    /// Silences it while the sound settings are open, whatever else sets its volume.
    pub fn set_preview_mute(&mut self, al: &dyn Al, mute: bool) {
        self.preview_mute = mute;
        self.apply_volume(al);
    }

    /// Where to start next time, in seconds.
    pub fn set_seek(&mut self, seconds: f32) {
        self.seek_seconds = seconds;
    }

    /// What happened to the volume since the last time.
    pub fn take_log(&mut self) -> VolumeLog {
        std::mem::take(&mut self.log)
    }

    /// The pitch OpenAL has now, for tests.
    pub fn applied_pitch(&self, al: &dyn Al) -> f32 {
        if self.has_source() {
            al.get_source_f(self.source(), openal::PITCH, 1.0)
        } else {
            1.0
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }
    pub fn wants_playing(&self) -> bool {
        self.want_playing
    }
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }
    pub fn is_3d(&self) -> bool {
        self.is_3d
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn position(&self) -> Vec3 {
        self.position
    }
    pub fn volume(&self) -> f32 {
        self.volume
    }
    pub fn volume_adjust(&self) -> f32 {
        self.volume_adjust
    }
    pub fn gain(&self) -> f32 {
        self.gain
    }
    pub fn accommodation(&self) -> f32 {
        self.accommodation
    }
    pub fn accommodation_enabled(&self) -> bool {
        self.accommodation_enabled
    }
    pub fn file_max_volume(&self) -> f32 {
        self.file_max_volume
    }
    pub fn stop_threshold(&self) -> f32 {
        self.stop_threshold
    }
    pub fn frequency(&self) -> c_long {
        self.frequency
    }
    pub fn channels(&self) -> i32 {
        self.channels
    }
    pub fn size(&self) -> u32 {
        self.shared.size
    }
    /// What OpenAL said when it did not take the samples.
    pub fn error(&self) -> i32 {
        self.error
    }
}

/// From the left-handed coordinates of the game to those of OpenAL.
pub(crate) fn right_handed([x, y, z]: Vec3) -> Vec3 {
    [-x, y, z]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{Counting, FakeAl};

    /// One second is 2000 bytes.
    const FORMAT: WaveFormat = WaveFormat {
        tag: 1,
        channels: 1,
        samples_per_sec: 1000,
        avg_bytes_per_sec: 2000,
        block_align: 2,
        bits_per_sample: 16,
        extra_size: 0,
    };

    struct Test {
        al: FakeAl,
        system: System,
        wave: Wave,
    }

    impl Test {
        fn new(streamed: bool, is_3d: bool, size: i32) -> Self {
            let system = System::default();
            let file = File { samples: Box::new(Counting(size)), format: FORMAT, size };
            let wave = Wave::new(b"a", streamed, is_3d, Some(file), Arc::default(), &system);
            Self { al: FakeAl::default(), system, wave }
        }

        fn start(&mut self) -> Step {
            self.wave.start(&self.al, &mut self.system)
        }

        /// Until it plays; what a frame of the game does.
        fn play(&mut self) -> Step {
            self.wave.play();
            let mut step = self.start();
            if step == Step::Decode {
                self.wave.shared().decode_pcm();
                step = self.start();
            }
            self.wave.clear_want_playing();
            step
        }

        fn called(&self, name: &str) -> Vec<String> {
            let mut calls = self.al.take_log();
            calls.retain(|call| call.starts_with(name));
            calls
        }
    }

    #[test]
    fn plays_until_its_end() {
        let mut test = Test::new(false, false, 4000);
        assert_eq!((test.wave.length(), test.wave.state()), (2.0, WaveState::Created));
        test.wave.repeat(1);
        assert_eq!(test.play(), Step::Started);
        assert_eq!(test.wave.state(), WaveState::Playing);
        assert_eq!(test.start(), Step::Nothing);
        assert!(!test.wave.poll_terminated(&test.al));
        test.al.advance(1, 0, 0.0);
        assert!(test.wave.poll_terminated(&test.al));
        assert!(!test.wave.poll_terminated(&test.al));
        assert_eq!(test.wave.state(), WaveState::Terminal);
        assert_eq!(test.play(), Step::Nothing);
    }

    #[test]
    fn goes_on_where_it_was() {
        let mut test = Test::new(false, false, 4000);
        test.play();
        test.al.advance(0, 1234, 0.0);
        test.wave.pause_playing(&test.al);
        assert_eq!(test.wave.state(), WaveState::Paused);
        test.wave.resume();
        test.al.take_log();
        assert_eq!(test.start(), Step::Started);
        let call = format!("source_i 2 {} 1234", openal::BYTE_OFFSET);
        assert!(test.al.take_log().contains(&call));

        test.wave.stop(&test.al);
        test.wave.unload(&test.al);
        assert_eq!(test.wave.state(), WaveState::StoppedReplayable);
        assert_eq!(test.called("delete"), ["delete_source 2", "delete_buffers 1"]);
        test.wave.restart();
        assert_eq!(test.play(), Step::Started);
    }

    #[test]
    fn waits_for_a_position() {
        let mut test = Test::new(false, true, 4000);
        assert_eq!(test.play(), Step::Nothing);
        test.wave.set_position(&test.al, [1.0, 2.0, 3.0], [0.0; 3]);
        assert_eq!(test.play(), Step::Started);
        // Left is right for OpenAL.
        let call = format!("source_3f 2 {} bf800000 40000000 40400000", openal::POSITION);
        assert!(test.al.take_log().contains(&call));
    }

    #[test]
    fn a_pause_only_counts_time() {
        let mut wave = Wave::pause(1.5, Arc::default(), &System::default());
        assert!(wave.is_waiting());
        assert!(!wave.skip(1.0) && wave.is_waiting());
        assert!(wave.skip(0.5) && !wave.is_waiting());
    }

    #[test]
    fn skipping_goes_round_or_ends() {
        let mut test = Test::new(false, false, 4000);
        assert!(!test.wave.skip(2.5));
        assert_eq!(test.wave.offset_seconds(&test.al), 0.5);
        test.wave.repeat(1);
        assert!(!test.wave.advance(1.0));
        assert!(test.wave.advance(1.0));
        test.wave.finish();
        assert!(test.wave.is_terminated());
    }

    #[test]
    fn what_openal_refuses_cannot_play() {
        for (fail, step) in [(1, Step::BufferFailed), (3, Step::SourceFailed)] {
            let mut test = Test::new(false, false, 4000);
            test.al.fail_in.set(fail);
            assert_eq!(test.play(), step);
            assert_ne!(test.wave.error(), openal::NO_ERROR);
            assert_eq!(test.wave.state(), WaveState::Terminal);
            assert_eq!(test.system.alloc_failures, 1);
        }
        let none = Wave::new(b"a", false, true, None, Arc::default(), &System::default());
        assert!(none.load_error() && none.is_3d() && none.length() == 0.0);
    }

    #[test]
    fn music_starts_when_a_chunk_is_there() {
        let mut test = Test::new(true, false, 4000);
        assert_eq!(test.play(), Step::Nothing);
        assert_eq!(test.wave.state(), WaveState::StoppedReplayable);
        for _ in 0..2 {
            assert_eq!(test.wave.shared().pump(&test.al, true), Pumped::Decode);
            test.wave.shared().decode_queued_chunk();
        }
        test.wave.keep_streaming(&test.al);
        assert_eq!(test.wave.state(), WaveState::Playing);
        // The source has no more, but the file has.
        test.al.advance(4, 0, 0.0);
        assert!(!test.wave.poll_terminated(&test.al));
        test.wave.shared().pump(&test.al, false);
        test.al.take_log();
        test.wave.keep_streaming(&test.al);
        assert_eq!(test.called("source_play").len(), 1);
        assert_eq!(test.wave.offset_seconds(&test.al), 0.1);
        test.wave.stop(&test.al);
        assert_eq!(test.wave.offset_seconds(&test.al), 0.0);
    }

    #[test]
    fn speech_starts_at_once() {
        let mut test = Test::new(true, false, 4000);
        test.wave.set_kind(&test.al, &test.system, Kind::Speech);
        assert_eq!(test.play(), Step::DecodeChunk);
        test.wave.shared().decode_chunk();
        assert_eq!(test.wave.start_stream(&test.al), Step::Nothing);
        assert_eq!(test.wave.state(), WaveState::Playing);
    }

    #[test]
    fn muted_for_the_settings() {
        let mut test = Test::new(false, false, 4000);
        test.play();
        assert!(test.wave.gain() > 0.0);
        test.wave.set_preview_mute(&test.al, true);
        test.wave.set_volume(&test.al, 0.7, 1.0);
        assert_eq!(test.wave.gain(), 0.0);
        test.wave.set_preview_mute(&test.al, false);
        assert!(test.wave.gain() > 0.0);
    }
}
