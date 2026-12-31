//! For `Poseidon/Audio/Voice/VonBuffer.cpp` and `PoseidonOpenAL/Voice`.

use std::ffi::{c_char, c_void, CStr};
use std::slice::{from_raw_parts, from_raw_parts_mut};

use poseidon_audio::voice::jitter::{JitterBuffer, Pull};
use poseidon_audio::voice::microphone::{self, capture_devices, Capture, Loopback};
use poseidon_audio::voice::speaker::{self, Speaker, FRAME};
use poseidon_audio::Vec3;

use super::openal::OpenAl;
use crate::{send, WriteFn};

#[no_mangle]
pub extern "C" fn prs_jitter_new(capacity: i32, frame_samples: i32) -> Box<JitterBuffer> {
    Box::new(JitterBuffer::new(capacity, frame_samples))
}

#[no_mangle]
pub extern "C" fn prs_jitter_free(buffer: Box<JitterBuffer>) {
    drop(buffer);
}

/// # Safety
/// `pcm` must point to so many samples.
#[no_mangle]
pub unsafe extern "C" fn prs_jitter_push(
    buffer: &mut JitterBuffer,
    origin: u64,
    pcm: *const i16,
    samples: i32,
) -> u8 {
    let pcm = if samples > 0 {
        // SAFETY: promised by the caller.
        unsafe { from_raw_parts(pcm, samples as usize) }
    } else {
        &[]
    };
    buffer.push(origin, pcm) as u8
}

/// Returns how many samples it has written.
///
/// # Safety
/// `out` must have room for `max_samples`.
#[no_mangle]
pub unsafe extern "C" fn prs_jitter_pull(
    buffer: &mut JitterBuffer,
    out: *mut i16,
    max_samples: i32,
) -> i32 {
    if max_samples <= 0 {
        return 0;
    }
    // SAFETY: promised by the caller, except that the samples may not have been initialised;
    // they are only written to.
    let out = unsafe { from_raw_parts_mut(out, max_samples as usize) };
    match buffer.pull(out) {
        Pull::Nothing => 0,
        Pull::Frame | Pull::Silence => buffer.frame_size() as i32,
    }
}

#[no_mangle]
pub extern "C" fn prs_jitter_reset(buffer: &mut JitterBuffer) {
    buffer.reset();
}

#[repr(C)]
pub struct JitterInfo {
    next_origin: u64,
    buffered: i32,
    gaps: i32,
    started: bool,
}

#[no_mangle]
pub extern "C" fn prs_jitter_get_info(buffer: &JitterBuffer) -> JitterInfo {
    JitterInfo {
        next_origin: buffer.next_origin(),
        buffered: buffer.buffered() as i32,
        gaps: buffer.gaps(),
        started: buffer.started(),
    }
}

#[no_mangle]
pub extern "C" fn prs_speaker_new() -> Box<Speaker> {
    Box::default()
}

#[no_mangle]
pub extern "C" fn prs_speaker_free(speaker: Box<Speaker>) {
    drop(speaker);
}

/// 1 if there is no source, 2 if there are no buffers.
#[no_mangle]
pub extern "C" fn prs_speaker_init(speaker: &mut Speaker, al: &OpenAl) -> u8 {
    match speaker.init(al) {
        speaker::Opened::Yes => 0,
        speaker::Opened::NoSource => 1,
        speaker::Opened::NoBuffers => 2,
    }
}

#[no_mangle]
pub extern "C" fn prs_speaker_destroy(speaker: &mut Speaker, al: &OpenAl) {
    speaker.destroy(al);
}

#[no_mangle]
pub extern "C" fn prs_speaker_set_direct(speaker: &mut Speaker, al: &OpenAl, direct: bool) {
    speaker.set_direct(al, direct);
}

#[no_mangle]
pub extern "C" fn prs_speaker_set_position(speaker: &mut Speaker, al: &OpenAl, position: &Vec3) {
    speaker.set_position(al, *position);
}

#[no_mangle]
pub extern "C" fn prs_speaker_stop(speaker: &mut Speaker, al: &OpenAl) {
    speaker.stop(al);
}

#[no_mangle]
pub extern "C" fn prs_speaker_begin_feed(speaker: &mut Speaker, al: &OpenAl) -> usize {
    speaker.begin_feed(al)
}

#[no_mangle]
pub extern "C" fn prs_speaker_queue(speaker: &mut Speaker, al: &OpenAl, frame: &[i16; FRAME]) {
    speaker.queue(al, frame);
}

#[repr(C)]
pub struct SpeakerEvents {
    recycle_error: i32,
    queue_error: i32,
    play_error: i32,
    queued: i32,
    /// 0 if it did not have to resume.
    resumes: u32,
    started: bool,
    drained: bool,
    plays: bool,
}

#[no_mangle]
pub extern "C" fn prs_speaker_end_feed(
    speaker: &mut Speaker,
    al: &OpenAl,
    fed: bool,
) -> SpeakerEvents {
    let plays = speaker.end_feed(al, fed);
    let events = speaker.events();
    SpeakerEvents {
        recycle_error: events.recycle_error,
        queue_error: events.queue_error,
        play_error: events.play_error,
        queued: events.queued,
        resumes: events.resumes.unwrap_or(0),
        started: events.started,
        drained: events.drained,
        plays,
    }
}

#[no_mangle]
pub extern "C" fn prs_speaker_is_active(speaker: &Speaker) -> bool {
    speaker.is_active()
}

#[no_mangle]
pub extern "C" fn prs_speaker_level(speaker: &Speaker) -> f32 {
    speaker.level()
}

#[no_mangle]
pub extern "C" fn prs_speaker_source(speaker: &Speaker) -> u32 {
    speaker.source()
}

#[no_mangle]
pub extern "C" fn prs_capture_new() -> Box<Capture> {
    Box::default()
}

#[no_mangle]
pub extern "C" fn prs_capture_free(capture: Box<Capture>) {
    drop(capture);
}

/// # Safety
/// `name` must be null or end with a 0.
#[no_mangle]
pub unsafe extern "C" fn prs_capture_open(
    capture: &mut Capture,
    al: &OpenAl,
    name: *const c_char,
    sample_rate: i32,
    buffer_samples: i32,
) -> bool {
    // SAFETY: promised by the caller.
    let name = (!name.is_null()).then(|| unsafe { CStr::from_ptr(name) }.to_bytes());
    capture.open(al, name, sample_rate, buffer_samples)
}

#[no_mangle]
pub extern "C" fn prs_capture_close(capture: &mut Capture, al: &OpenAl) {
    capture.close(al);
}

#[no_mangle]
pub extern "C" fn prs_capture_start(capture: &mut Capture, al: &OpenAl) {
    capture.start(al);
}

#[no_mangle]
pub extern "C" fn prs_capture_stop(capture: &mut Capture, al: &OpenAl) {
    capture.stop(al);
}

#[no_mangle]
pub extern "C" fn prs_capture_available(capture: &Capture, al: &OpenAl) -> i32 {
    capture.available(al)
}

/// # Safety
/// `to` must have room for `max_samples`.
#[no_mangle]
pub unsafe extern "C" fn prs_capture_read(
    capture: &mut Capture,
    al: &OpenAl,
    to: *mut i16,
    max_samples: i32,
) -> i32 {
    let to = if max_samples > 0 {
        // SAFETY: promised by the caller; as in `prs_jitter_pull`, OpenAL writes them first.
        unsafe { from_raw_parts_mut(to, max_samples as usize) }
    } else {
        &mut []
    };
    capture.read(al, to) as i32
}

#[repr(C)]
pub struct CaptureInfo {
    sample_rate: i32,
    peak: f32,
    open: bool,
    capturing: bool,
}

#[no_mangle]
pub extern "C" fn prs_capture_get_info(capture: &Capture) -> CaptureInfo {
    CaptureInfo {
        sample_rate: capture.sample_rate(),
        peak: capture.peak(),
        open: capture.is_open(),
        capturing: capture.is_capturing(),
    }
}

/// # Safety
/// `write` must be callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_capture_devices(al: &OpenAl, write: WriteFn, context: *mut c_void) {
    for name in capture_devices(al) {
        // SAFETY: promised by the caller.
        unsafe { send(&name, write, context) };
    }
}

#[no_mangle]
pub extern "C" fn prs_loopback_new() -> Box<Loopback> {
    Box::default()
}

#[no_mangle]
pub extern "C" fn prs_loopback_free(loopback: Box<Loopback>) {
    drop(loopback);
}

/// 1 if there is no source, 2 if there are no buffers.
#[no_mangle]
pub extern "C" fn prs_loopback_open(loopback: &mut Loopback, al: &OpenAl, rate: i32) -> u8 {
    match loopback.open(al, rate) {
        microphone::Opened::Yes => 0,
        microphone::Opened::NoSource => 1,
        microphone::Opened::NoBuffers => 2,
    }
}

#[no_mangle]
pub extern "C" fn prs_loopback_close(loopback: &mut Loopback, al: &OpenAl) {
    loopback.close(al);
}

#[no_mangle]
pub extern "C" fn prs_loopback_is_open(loopback: &Loopback) -> bool {
    loopback.is_open()
}

#[no_mangle]
pub extern "C" fn prs_loopback_begin_tick(loopback: &mut Loopback, al: &OpenAl) -> usize {
    loopback.begin_tick(al)
}

/// # Safety
/// `samples` must point to `count` samples.
#[no_mangle]
pub unsafe extern "C" fn prs_loopback_queue(
    loopback: &mut Loopback,
    al: &OpenAl,
    samples: *const i16,
    count: usize,
) {
    // SAFETY: promised by the caller.
    loopback.queue(al, unsafe { from_raw_parts(samples, count) });
}

#[no_mangle]
pub extern "C" fn prs_loopback_end_tick(loopback: &mut Loopback, al: &OpenAl) {
    loopback.end_tick(al);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn works_while_openal_is_not_loaded() {
        // SAFETY: null is `None` for all fields.
        let al: OpenAl = unsafe { std::mem::zeroed() };
        let mut speaker = prs_speaker_new();
        prs_speaker_set_direct(&mut speaker, &al, true);
        prs_speaker_set_position(&mut speaker, &al, &[1.0; 3]);
        prs_speaker_stop(&mut speaker, &al);
        assert_eq!(prs_speaker_begin_feed(&mut speaker, &al), usize::MAX);
        prs_speaker_queue(&mut speaker, &al, &[100; FRAME]);
        assert!(prs_speaker_end_feed(&mut speaker, &al, true).plays);
        prs_speaker_destroy(&mut speaker, &al);

        let mut capture = prs_capture_new();
        prs_capture_start(&mut capture, &al);
        // SAFETY: there is room for one sample.
        assert_eq!(unsafe { prs_capture_read(&mut capture, &al, &mut 0, 1) }, 0);
        prs_capture_stop(&mut capture, &al);
        prs_capture_close(&mut capture, &al);
        let mut loopback = prs_loopback_new();
        prs_loopback_close(&mut loopback, &al);
        assert!(!prs_loopback_is_open(&loopback));
    }
}
