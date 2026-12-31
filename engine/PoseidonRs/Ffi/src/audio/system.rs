//! For `PoseidonOpenAL/SoundSystemOAL.cpp`.

use std::ffi::c_void;

use poseidon_audio::system::{Environment, Listener, Opened, Place, Reverb, System};
use poseidon_audio::wave::Kind;
use poseidon_audio::Vec3;

use super::openal::OpenAl;
use crate::{bytes, WriteFn};

/// `WaveKind` from C++.
pub(super) fn kind(kind: i32) -> Kind {
    match kind {
        1 => Kind::Speech,
        2 => Kind::Music,
        _ => Kind::Effect,
    }
}

#[repr(C)]
pub struct SoundInfo {
    /// By `WaveKind`.
    volumes: [f32; 3],
    volume_adjusts: [f32; 3],
    listener_gain: f32,
    listener_position: Vec3,
    listener_velocity: Vec3,
    listener_direction: Vec3,
    alloc_failures: i32,
    suspended: bool,
    has_reverb: bool,
    reverb_on: bool,
}

#[no_mangle]
pub extern "C" fn prs_sound_new() -> Box<System> {
    Box::default()
}

#[no_mangle]
pub extern "C" fn prs_sound_free(sound: Box<System>) {
    drop(sound);
}

#[no_mangle]
pub extern "C" fn prs_sound_init(sound: &mut System, al: &OpenAl) -> Opened {
    sound.init(al)
}

#[no_mangle]
pub extern "C" fn prs_sound_close(sound: &mut System, al: &OpenAl) {
    sound.close(al);
}

/// # Safety
/// `name` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_sound_open_next(
    sound: &mut System,
    al: &OpenAl,
    name: *const u8,
    size: usize,
) -> Opened {
    // SAFETY: promised by the caller.
    sound.open_next(al, unsafe { bytes(name, size) })
}

#[no_mangle]
pub extern "C" fn prs_sound_use_next(sound: &mut System, al: &OpenAl) -> bool {
    sound.use_next(al)
}

/// # Safety
/// `write` must be callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_sound_output_devices(
    al: &OpenAl,
    write: WriteFn,
    context: *mut c_void,
) {
    for name in System::output_devices(al) {
        // SAFETY: promised by the caller.
        unsafe { write(context, name.as_ptr(), name.len()) };
    }
}

/// # Safety
/// As for `prs_sound_output_devices`.
#[no_mangle]
pub unsafe extern "C" fn prs_sound_output_device(
    sound: &System,
    al: &OpenAl,
    write: WriteFn,
    context: *mut c_void,
) {
    let name = sound.output_device(al);
    // SAFETY: promised by the caller.
    unsafe { write(context, name.as_ptr(), name.len()) };
}

/// # Safety
/// As for `prs_sound_output_devices`.
#[no_mangle]
pub unsafe extern "C" fn prs_sound_selected_device(
    sound: &System,
    write: WriteFn,
    context: *mut c_void,
) {
    let name = sound.selected_device();
    // SAFETY: promised by the caller.
    unsafe { write(context, name.as_ptr(), name.len()) };
}

#[no_mangle]
pub extern "C" fn prs_sound_activate(sound: &mut System, al: &OpenAl, active: bool) {
    sound.activate(al, active);
}

#[no_mangle]
pub extern "C" fn prs_sound_set_simulation_running(sound: &mut System, al: &OpenAl, running: bool) {
    sound.set_simulation_running(al, running);
}

#[no_mangle]
pub extern "C" fn prs_sound_update_context(sound: &mut System, al: &OpenAl) {
    sound.update_context(al);
}

#[no_mangle]
pub extern "C" fn prs_sound_set_listener(
    sound: &mut System,
    al: &OpenAl,
    position: &Vec3,
    velocity: &Vec3,
    direction: &Vec3,
    up: &Vec3,
) {
    let (position, velocity) = (*position, *velocity);
    sound.set_listener(al, Listener { position, velocity, direction: *direction, up: *up });
}

#[no_mangle]
pub extern "C" fn prs_sound_set_volume(sound: &mut System, al: &OpenAl, of: i32, volume: f32) {
    sound.set_volume(al, kind(of), volume);
}

#[no_mangle]
pub extern "C" fn prs_sound_enable_reverb(sound: &mut System, al: &OpenAl) -> Reverb {
    sound.enable_reverb(al)
}

#[no_mangle]
pub extern "C" fn prs_sound_disable_reverb(sound: &mut System, al: &OpenAl) {
    sound.disable_reverb(al);
}

/// `place` is a `SoundEnvironmentType`.
#[no_mangle]
pub extern "C" fn prs_sound_set_environment(
    sound: &mut System,
    al: &OpenAl,
    place: i32,
    size: f32,
    density: f32,
) {
    let place = match place {
        0 => Place::Plain,
        1 => Place::City,
        2 => Place::Forest,
        3 => Place::Mountains,
        4 => Place::Room,
        _ => Place::Other,
    };
    sound.set_environment(al, Environment { place, size, density });
}

/// # Safety
/// `name` must be readable for `name_size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_sound_apply_reverb(
    sound: &System,
    al: &OpenAl,
    name: *const u8,
    name_size: usize,
    size: f32,
) -> bool {
    // SAFETY: promised by the caller.
    sound.apply_reverb(al, unsafe { bytes(name, name_size) }, size)
}

#[no_mangle]
pub extern "C" fn prs_sound_get_info(sound: &System) -> SoundInfo {
    let kinds = [Kind::Effect, Kind::Speech, Kind::Music];
    let listener = sound.listener();
    SoundInfo {
        volumes: kinds.map(|kind| sound.volume(kind)),
        volume_adjusts: kinds.map(|kind| sound.volume_adjust(kind)),
        listener_gain: sound.listener_gain(),
        listener_position: listener.position,
        listener_velocity: listener.velocity,
        listener_direction: listener.direction,
        alloc_failures: sound.alloc_failures,
        suspended: sound.is_suspended(),
        has_reverb: sound.has_reverb(),
        reverb_on: sound.is_reverb_on(),
    }
}
