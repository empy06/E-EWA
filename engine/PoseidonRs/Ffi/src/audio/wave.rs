//! For `PoseidonOpenAL/WaveOAL.cpp`.
//!
//! C++ uses a [`Wave`] on the main thread only. Its [`Shared`] part can be used from other
//! threads while the wave exists.

use std::ffi::c_void;
use std::sync::Arc;

use poseidon_audio::pcm_cache::PcmCache;
use poseidon_audio::stream::{Decoded, LoadState, Pumped, Samples, Shared};
use poseidon_audio::system::System;
use poseidon_audio::wave::{File, Step, VolumeLog, Wave, WaveState};
use poseidon_audio::Vec3;
use poseidon_core::Wire;

use super::openal::OpenAl;
use super::system::kind;
use crate::{bytes, WriteFn};

/// A C++ `WaveStream`.
#[repr(C)]
pub struct SoundFile {
    context: *mut c_void,
    read: unsafe extern "C" fn(context: *mut c_void, to: *mut u8, offset: i32, size: i32) -> i32,
    /// A `WAVEFORMATEX`.
    format: [u8; 18],
    size: i32,
}

struct Stream {
    context: *mut c_void,
    read: unsafe extern "C" fn(context: *mut c_void, to: *mut u8, offset: i32, size: i32) -> i32,
}

// SAFETY: C++ promises that `read` can be called from any thread, by one at a time.
unsafe impl Send for Stream {}

impl Samples for Stream {
    fn read(&mut self, offset: i32, to: &mut [u8]) -> i32 {
        // SAFETY: promised by the callers of `prs_wave_new` and `prs_wave_from_memory`; `to`
        // can hold what is asked for.
        unsafe { (self.read)(self.context, to.as_mut_ptr(), offset, to.len() as i32) }
    }
}

impl From<&SoundFile> for File {
    fn from(file: &SoundFile) -> Self {
        Self {
            samples: Box::new(Stream { context: file.context, read: file.read }),
            format: Wire::from_wire(&file.format),
            size: file.size,
        }
    }
}

/// # Safety
/// `cache` must come from `prs_pcm_cache_new` and still exist.
unsafe fn shared_cache(cache: *const PcmCache) -> Arc<PcmCache> {
    // SAFETY: promised by the caller; `from_raw` takes the reference just made.
    unsafe {
        Arc::increment_strong_count(cache);
        Arc::from_raw(cache)
    }
}

/// # Safety
/// `name` must be readable for `size` bytes, `cache` as for `shared_cache`, and `read` of
/// `file` callable with its context, from any thread, for as long as the wave exists.
#[no_mangle]
pub unsafe extern "C" fn prs_wave_new(
    name: *const u8,
    size: usize,
    streamed: bool,
    is_3d: bool,
    file: Option<&SoundFile>,
    cache: *const PcmCache,
    sound: &System,
) -> Box<Wave> {
    // SAFETY: promised by the caller.
    let (name, cache) = unsafe { (bytes(name, size), shared_cache(cache)) };
    Box::new(Wave::new(name, streamed, is_3d, file.map(File::from), cache, sound))
}

/// # Safety
/// As for `prs_wave_new`.
#[no_mangle]
pub unsafe extern "C" fn prs_wave_from_memory(
    is_3d: bool,
    file: &SoundFile,
    cache: *const PcmCache,
    sound: &System,
) -> Box<Wave> {
    // SAFETY: promised by the caller.
    let cache = unsafe { shared_cache(cache) };
    Box::new(Wave::from_memory(is_3d, Some(file.into()), cache, sound))
}

/// # Safety
/// As for `prs_wave_new`.
#[no_mangle]
pub unsafe extern "C" fn prs_wave_pause(
    delay: f32,
    cache: *const PcmCache,
    sound: &System,
) -> Box<Wave> {
    // SAFETY: promised by the caller.
    let cache = unsafe { shared_cache(cache) };
    Box::new(Wave::pause(delay, cache, sound))
}

#[no_mangle]
pub extern "C" fn prs_wave_free(wave: Box<Wave>) {
    drop(wave);
}

/// Lives as long as the wave.
#[no_mangle]
pub extern "C" fn prs_wave_shared(wave: &Wave) -> *const Shared {
    Arc::as_ptr(wave.shared())
}

#[no_mangle]
pub extern "C" fn prs_wave_load_state(shared: &Shared) -> LoadState {
    shared.load_state()
}

#[no_mangle]
pub extern "C" fn prs_wave_decode_pcm(shared: &Shared) -> Decoded {
    shared.decode_pcm()
}

#[no_mangle]
pub extern "C" fn prs_wave_decode_chunk(shared: &Shared) {
    shared.decode_chunk();
}

#[no_mangle]
pub extern "C" fn prs_wave_decode_queued_chunk(shared: &Shared) {
    shared.decode_queued_chunk();
}

#[no_mangle]
pub extern "C" fn prs_wave_pump(shared: &Shared, al: &OpenAl) -> Pumped {
    shared.pump(al, true)
}

#[no_mangle]
pub extern "C" fn prs_wave_abort(shared: &Shared) {
    shared.abort();
}

/// `StreamingBuffers`, for tests.
#[repr(C)]
pub struct StreamInfo {
    decode_offset: i64,
    chunk_bytes: i32,
    in_flight: i32,
    queued: usize,
    eof: bool,
}

#[no_mangle]
pub extern "C" fn prs_wave_stream_info(shared: &Shared) -> StreamInfo {
    let progress = shared.progress();
    StreamInfo {
        decode_offset: progress.decode_offset,
        chunk_bytes: progress.chunk_bytes as i32,
        in_flight: progress.in_flight,
        queued: shared.queued_chunks(),
        eof: progress.eof,
    }
}

/// Passes the samples of the next chunk to `write`.
///
/// # Safety
/// `write` must be callable with `context`, and `offset` and `is_last` be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_wave_next_chunk(
    shared: &Shared,
    offset: &mut i64,
    is_last: &mut bool,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    let Some(chunk) = shared.next_chunk() else { return false };
    (*offset, *is_last) = (chunk.stream_offset, chunk.is_last);
    // SAFETY: promised by the caller.
    unsafe { write(context, chunk.pcm.as_ptr(), chunk.pcm.len()) };
    true
}

#[no_mangle]
pub extern "C" fn prs_wave_open_streaming(wave: &mut Wave, al: &OpenAl) -> Step {
    wave.open_streaming(al).err().unwrap_or(Step::Nothing)
}

#[no_mangle]
pub extern "C" fn prs_wave_start(wave: &mut Wave, al: &OpenAl, sound: &mut System) -> Step {
    wave.start(al, sound)
}

#[no_mangle]
pub extern "C" fn prs_wave_start_stream(wave: &mut Wave, al: &OpenAl) -> Step {
    wave.start_stream(al)
}

#[no_mangle]
pub extern "C" fn prs_wave_keep_streaming(wave: &mut Wave, al: &OpenAl) {
    wave.keep_streaming(al);
}

#[no_mangle]
pub extern "C" fn prs_wave_stop(wave: &mut Wave, al: &OpenAl) {
    wave.stop(al);
}

#[no_mangle]
pub extern "C" fn prs_wave_unload_waits(wave: &Wave) -> bool {
    wave.unload_waits()
}

#[no_mangle]
pub extern "C" fn prs_wave_unload(wave: &mut Wave, al: &OpenAl) {
    wave.unload(al);
}

#[no_mangle]
pub extern "C" fn prs_wave_release(wave: &mut Wave, al: &OpenAl) {
    wave.release(al);
}

#[no_mangle]
pub extern "C" fn prs_wave_pause_playing(wave: &mut Wave, al: &OpenAl) {
    wave.pause_playing(al);
}

#[no_mangle]
pub extern "C" fn prs_wave_play(wave: &mut Wave) {
    wave.play();
}

#[no_mangle]
pub extern "C" fn prs_wave_resume(wave: &mut Wave) {
    wave.resume();
}

#[no_mangle]
pub extern "C" fn prs_wave_wants_playing(wave: &Wave) -> bool {
    wave.wants_playing()
}

#[no_mangle]
pub extern "C" fn prs_wave_clear_want_playing(wave: &mut Wave) {
    wave.clear_want_playing();
}

#[no_mangle]
pub extern "C" fn prs_wave_restart(wave: &mut Wave) {
    wave.restart();
}

#[no_mangle]
pub extern "C" fn prs_wave_repeat(wave: &mut Wave, times: i32) -> bool {
    wave.repeat(times)
}

#[no_mangle]
pub extern "C" fn prs_wave_apply_looping(wave: &Wave, al: &OpenAl) {
    wave.apply_looping(al);
}

#[no_mangle]
pub extern "C" fn prs_wave_last_loop(wave: &mut Wave, al: &OpenAl) {
    wave.last_loop(al);
}

#[no_mangle]
pub extern "C" fn prs_wave_play_until(wave: &mut Wave, al: &OpenAl, threshold: f32) {
    wave.play_until(al, threshold);
}

#[no_mangle]
pub extern "C" fn prs_wave_stop_value_reached(wave: &mut Wave, time: f32) -> bool {
    wave.stop_value_reached(time)
}

#[no_mangle]
pub extern "C" fn prs_wave_skip(wave: &mut Wave, delta_t: f32) -> bool {
    wave.skip(delta_t)
}

#[no_mangle]
pub extern "C" fn prs_wave_advance(wave: &mut Wave, delta_t: f32) -> bool {
    wave.advance(delta_t)
}

#[no_mangle]
pub extern "C" fn prs_wave_finish(wave: &mut Wave) {
    wave.finish();
}

#[no_mangle]
pub extern "C" fn prs_wave_poll_stopped(wave: &mut Wave, al: &OpenAl) -> bool {
    wave.poll_stopped(al)
}

#[no_mangle]
pub extern "C" fn prs_wave_poll_terminated(wave: &mut Wave, al: &OpenAl) -> bool {
    wave.poll_terminated(al)
}

#[no_mangle]
pub extern "C" fn prs_wave_is_terminated(wave: &mut Wave) -> bool {
    wave.is_terminated()
}

#[no_mangle]
pub extern "C" fn prs_wave_is_waiting(wave: &Wave) -> bool {
    wave.is_waiting()
}

#[no_mangle]
pub extern "C" fn prs_wave_state(wave: &Wave) -> WaveState {
    wave.state()
}

#[no_mangle]
pub extern "C" fn prs_wave_offset_seconds(wave: &Wave, al: &OpenAl) -> f32 {
    wave.offset_seconds(al)
}

#[no_mangle]
pub extern "C" fn prs_wave_detach_reverb(wave: &Wave, al: &OpenAl) {
    wave.detach_reverb(al);
}

#[no_mangle]
pub extern "C" fn prs_wave_set_volume(wave: &mut Wave, al: &OpenAl, volume: f32, frequency: f32) {
    wave.set_volume(al, volume, frequency);
}

#[no_mangle]
pub extern "C" fn prs_wave_update_volume_adjust(wave: &mut Wave, al: &OpenAl, sound: &System) {
    wave.update_volume_adjust(al, sound);
}

#[no_mangle]
pub extern "C" fn prs_wave_set_kind(wave: &mut Wave, al: &OpenAl, sound: &System, to: i32) {
    wave.set_kind(al, sound, kind(to));
}

#[no_mangle]
pub extern "C" fn prs_wave_set_position(
    wave: &mut Wave,
    al: &OpenAl,
    position: &Vec3,
    velocity: &Vec3,
) {
    wave.set_position(al, *position, *velocity);
}

#[no_mangle]
pub extern "C" fn prs_wave_set_3d(wave: &mut Wave, al: &OpenAl, is_3d: bool) {
    wave.set_3d(al, is_3d);
}

#[no_mangle]
pub extern "C" fn prs_wave_set_accommodation(wave: &mut Wave, al: &OpenAl, accommodation: f32) {
    wave.set_accommodation(al, accommodation);
}

#[no_mangle]
pub extern "C" fn prs_wave_enable_accommodation(wave: &mut Wave, enable: bool) {
    wave.enable_accommodation(enable);
}

#[no_mangle]
pub extern "C" fn prs_wave_set_preview_mute(wave: &mut Wave, al: &OpenAl, mute: bool) {
    wave.set_preview_mute(al, mute);
}

#[no_mangle]
pub extern "C" fn prs_wave_set_seek(wave: &mut Wave, seconds: f32) {
    wave.set_seek(seconds);
}

/// 1: the volume changed, 2: it is louder because the wave is not 3D now.
#[no_mangle]
pub extern "C" fn prs_wave_take_volume_log(wave: &mut Wave) -> u32 {
    let VolumeLog { changed, boosted } = wave.take_log();
    u32::from(changed) | u32::from(boosted) << 1
}

#[no_mangle]
pub extern "C" fn prs_wave_applied_pitch(wave: &Wave, al: &OpenAl) -> f32 {
    wave.applied_pitch(al)
}

#[repr(C)]
pub struct WaveInfo {
    position: Vec3,
    volume: f32,
    volume_adjust: f32,
    gain: f32,
    accommodation: f32,
    file_max_volume: f32,
    stop_threshold: f32,
    length: f32,
    size: u32,
    frequency: i32,
    channels: i32,
    kind: i32,
    error: i32,
    is_3d: bool,
    accommodation_enabled: bool,
    playing: bool,
    loaded: bool,
    looping: bool,
}

#[no_mangle]
pub extern "C" fn prs_wave_get_info(wave: &Wave) -> WaveInfo {
    WaveInfo {
        position: wave.position(),
        volume: wave.volume(),
        volume_adjust: wave.volume_adjust(),
        gain: wave.gain(),
        accommodation: wave.accommodation(),
        file_max_volume: wave.file_max_volume(),
        stop_threshold: wave.stop_threshold(),
        length: wave.length(),
        size: wave.size(),
        frequency: wave.frequency() as i32,
        channels: wave.channels(),
        kind: wave.kind() as i32,
        error: wave.error(),
        is_3d: wave.is_3d(),
        accommodation_enabled: wave.accommodation_enabled(),
        playing: wave.is_playing(),
        loaded: wave.is_loaded(),
        looping: wave.looping(),
    }
}
