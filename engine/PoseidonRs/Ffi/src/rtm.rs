use std::ffi::c_void;

use poseidon_core::InStream;
use poseidon_formats::rtm::{Animation, Input, Phase, RtmError, StdStream, Version};

use crate::{Reply, Stream, WriteFn};

/// The C++ reader leaves different values behind after a short read from a `std::istream`,
/// which `standard` asks for.
fn read_from(
    stream: &mut InStream<'_>,
    standard: bool,
    read: impl FnOnce(&mut dyn Input) -> Result<(), RtmError>,
) -> bool {
    if !standard {
        return read(stream).is_ok();
    }
    let before = stream.rest();
    let mut input = StdStream::new(stream.remaining_bytes());
    let ok = read(&mut input).is_ok();
    let used = before - input.rest();
    let _ = stream.take(used);
    ok
}

/// # Safety
/// `stream` must be valid, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_rtm_header(
    stream: *mut Stream,
    standard: bool,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    let mut animation = Animation::default();
    let mut read = |mut input: &mut dyn Input| animation.read_header(&mut input);
    // SAFETY: promised by the caller.
    let ok = unsafe { (*stream).with(|stream| read_from(stream, standard, &mut read)) };
    let mut reply = Reply::default();
    reply.u32(match animation.version {
        Version::Unknown => 0,
        Version::V100 => 1,
        Version::V101 => 2,
    });
    reply.floats(&animation.step);
    reply.count(animation.phases.len());
    reply.list(&animation.bone_names, |reply, name| reply.bytes(name));
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
    ok
}

/// # Safety
/// `stream` must be valid, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_rtm_phases(
    stream: *mut Stream,
    standard: bool,
    bones: usize,
    phases: usize,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    let mut animation = Animation {
        bone_names: vec![Vec::new(); bones],
        phases: vec![Phase::default(); phases],
        ..Animation::default()
    };
    let mut read = |mut input: &mut dyn Input| animation.read_phases(&mut input);
    // SAFETY: promised by the caller.
    let ok = unsafe { (*stream).with(|stream| read_from(stream, standard, &mut read)) };
    let mut reply = Reply::default();
    for phase in &animation.phases {
        reply.floats(&[phase.time]);
        reply.list(&phase.transforms, |reply, transform| reply.floats(transform));
    }
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
    ok
}
