use std::ffi::c_void;
use std::slice;

use poseidon_render::gl::texture::*;
use poseidon_render::gl::{Backend, Level as LogLevel};
use poseidon_render::texture::TextureFormat;

use crate::bytes;

fn format(number: u8) -> Option<TextureFormat> {
    TextureFormat::VALUES.get(usize::from(number)).copied()
}

#[repr(C)]
#[derive(Default)]
pub struct RawFormat {
    internal: u32,
    format: u32,
    kind: u32,
    is_compressed: bool,
}

/// # Safety
/// `result` must be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_format(number: u8, result: *mut RawFormat) -> bool {
    let Some(format) = format(number) else { return false };
    let raw = match gl_format(format) {
        GlFormat::Compressed { internal } => {
            RawFormat { internal, is_compressed: true, ..RawFormat::default() }
        }
        GlFormat::Pixels { internal, format, kind } => {
            RawFormat { internal, format, kind, is_compressed: false }
        }
    };
    // SAFETY: promised by the caller.
    unsafe { *result = raw };
    true
}

#[no_mangle]
pub extern "C" fn prs_gl33_upload_format(number: u8, is_mixed: bool) -> u8 {
    format(number).map_or(number, |format| upload_format(format, is_mixed) as u8)
}

#[no_mangle]
pub extern "C" fn prs_gl33_level_size(number: u8, width: i32, height: i32) -> i32 {
    // Like C++, which takes everything else for 16 bits.
    level_size(format(number).unwrap_or(TextureFormat::Argb1555), width, height)
}

#[no_mangle]
pub extern "C" fn prs_gl33_chain_size(number: u8, width: i32, height: i32, count: i32) -> i32 {
    chain_size(format(number).unwrap_or(TextureFormat::Argb1555), width, height, count)
}

#[no_mangle]
pub extern "C" fn prs_gl33_textures_start(backend: &mut Backend) {
    backend.textures.start(&backend.device);
}

#[no_mangle]
pub extern "C" fn prs_gl33_textures_stop(backend: &mut Backend) {
    backend.textures.stop(&mut backend.device);
}

#[no_mangle]
pub extern "C" fn prs_gl33_textures_start_frame(backend: &mut Backend) {
    backend.textures.start_frame(&backend.device);
}

/// # Safety
/// `backend` must be valid, and `forget` callable with every owner of a texture.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_textures_finish_frame(
    backend: *mut Backend,
    forget: unsafe extern "C" fn(*mut c_void),
) {
    // SAFETY: promised by the caller. The borrow ends before the calls.
    let owners = unsafe { &mut *backend }.textures.finish_frame();
    for owner in owners {
        // SAFETY: promised by the caller.
        unsafe { forget(owner as *mut c_void) };
    }
}

#[no_mangle]
pub extern "C" fn prs_gl33_textures_boost(backend: &mut Backend, frames: i32) {
    backend.textures.boost(frames);
}

#[no_mangle]
pub extern "C" fn prs_gl33_textures_delete_released(backend: &mut Backend) {
    backend.textures.delete_all_released(&mut backend.device);
}

#[no_mangle]
pub extern "C" fn prs_gl33_textures_release_all(backend: &mut Backend) {
    backend.textures.release_all(&mut backend.device);
}

#[no_mangle]
pub extern "C" fn prs_gl33_textures_log(backend: &Backend) {
    backend.textures.log_surfaces(&backend.device);
}

#[no_mangle]
pub extern "C" fn prs_gl33_textures_memory(backend: &Backend) -> Memory {
    backend.textures.memory()
}

#[no_mangle]
pub extern "C" fn prs_gl33_texture_new(backend: &mut Backend, owner: *mut c_void) -> TextureId {
    backend.textures.add(owner as usize)
}

#[no_mangle]
pub extern "C" fn prs_gl33_texture_delete(backend: &mut Backend, texture: TextureId) {
    backend.textures.remove(&mut backend.device, texture);
}

#[no_mangle]
pub extern "C" fn prs_gl33_texture_handle(backend: &Backend, texture: TextureId) -> u32 {
    backend.textures.handle(texture)
}

#[no_mangle]
pub extern "C" fn prs_gl33_texture_level_count(backend: &Backend, texture: TextureId) -> i32 {
    backend.textures.level_count(texture)
}

#[no_mangle]
pub extern "C" fn prs_gl33_texture_max_size(backend: &Backend, texture: TextureId) -> i32 {
    backend.textures.max_size(texture)
}

#[no_mangle]
pub extern "C" fn prs_gl33_texture_set_unlimited(backend: &mut Backend, texture: TextureId) {
    backend.textures.set_unlimited(texture);
}

/// # Safety
/// `name` must be readable for `name_size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_texture_choose_max_size(
    backend: &mut Backend,
    texture: TextureId,
    name: *const u8,
    name_size: usize,
    for_objects: i32,
) {
    // SAFETY: promised by the caller.
    let name = unsafe { bytes(name, name_size) };
    backend.textures.choose_max_size(texture, name, for_objects);
}

#[no_mangle]
pub extern "C" fn prs_gl33_texture_limit_max_size(
    backend: &mut Backend,
    texture: TextureId,
    size: i32,
) {
    backend.textures.limit_max_size(texture, size);
}

/// # Safety
/// `name` must be readable for `name_size` bytes. `levels` must point to `count` levels that nobody
/// else uses during the call.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_texture_set_levels(
    backend: &mut Backend,
    texture: TextureId,
    levels: *mut Level,
    count: usize,
    source: u8,
    is_transparent: bool,
    name: *const u8,
    name_size: usize,
) {
    // SAFETY: promised by the caller.
    let (levels, name) =
        unsafe { (slice::from_raw_parts_mut(levels, count), bytes(name, name_size)) };
    // The files give no other numbers.
    let source = format(source).unwrap_or(TextureFormat::Argb1555);
    let Backend { device, textures, .. } = backend;
    textures.set_levels(device, texture, levels, source, is_transparent, name);
}

#[no_mangle]
pub extern "C" fn prs_gl33_texture_set_no_levels(backend: &mut Backend, texture: TextureId) {
    backend.textures.set_no_levels(texture);
}

#[no_mangle]
pub extern "C" fn prs_gl33_texture_set_level_range(
    backend: &mut Backend,
    texture: TextureId,
    min: i32,
    max: i32,
) {
    backend.textures.set_level_range(texture, min, max);
}

/// # Safety
/// `levels` must point to `size` levels.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_texture_set_level_count(
    backend: &mut Backend,
    texture: TextureId,
    count: i32,
    levels: *const Level,
    size: usize,
) {
    // SAFETY: promised by the caller.
    let levels = unsafe { slice::from_raw_parts(levels, size) };
    backend.textures.set_level_count(texture, count, levels);
}

#[no_mangle]
pub extern "C" fn prs_gl33_texture_unload(backend: &mut Backend, texture: TextureId) {
    backend.textures.unload(&mut backend.device, texture);
}

#[no_mangle]
pub extern "C" fn prs_gl33_texture_release(backend: &mut Backend, texture: TextureId) {
    backend.textures.release(&mut backend.device, texture);
}

/// # Safety
/// `rgba` must be readable for four bytes for each pixel.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_texture_paint(
    backend: &mut Backend,
    texture: TextureId,
    width: i32,
    height: i32,
    rgba: *const u8,
    has_levels: bool,
) -> bool {
    let side = |size: i32| usize::try_from(size).unwrap_or(0);
    // SAFETY: promised by the caller.
    let rgba = unsafe { bytes(rgba, side(width) * side(height) * 4) };
    backend.textures.paint(&mut backend.device, texture, (width, height), rgba, has_levels)
}

/// # Safety
/// `rgba` must be readable for four bytes for each pixel of what the texture has.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_texture_repaint(
    backend: &mut Backend,
    texture: TextureId,
    rgba: *const u8,
) {
    // SAFETY: promised by the caller.
    let rgba = unsafe { bytes(rgba, backend.textures.painted_size(texture)) };
    backend.textures.repaint(&mut backend.device, texture, rgba);
}

type ReadFn = unsafe extern "C" fn(*mut c_void, Part, i32, *const Level, *mut u8) -> bool;

#[repr(C)]
pub struct RawUse {
    texture: TextureId,
    level: i32,
    top: i32,
    levels: *const Level,
    level_count: usize,
    mix: TextureId,
    mix_levels: *const Level,
    mix_level_count: usize,
    mix_factor: f32,
    has_file: bool,
    read: ReadFn,
    report: unsafe extern "C" fn(*mut c_void, *const u8, usize),
    context: *mut c_void,
}

#[repr(C)]
pub struct Used {
    level: i32,
    dropped_current: bool,
}

/// # Safety
/// `backend` and `raw` must be valid. The levels must be readable for their numbers, and nobody may
/// change them during the call. `read` and `report` must be callable with `context` and memory for
/// the level.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_texture_use(backend: *mut Backend, raw: *const RawUse) -> Used {
    // SAFETY: promised by the caller.
    let raw = unsafe { &*raw };
    // SAFETY: promised by the caller.
    let levels = unsafe { slice::from_raw_parts(raw.levels, raw.level_count) };
    let mix = (!raw.mix_levels.is_null()).then(|| Mix {
        texture: raw.mix,
        factor: raw.mix_factor,
        // SAFETY: promised by the caller.
        levels: unsafe { slice::from_raw_parts(raw.mix_levels, raw.mix_level_count) },
    });
    let request = Request {
        texture: raw.texture,
        level: raw.level,
        top: raw.top,
        has_file: raw.has_file,
        levels,
        mix,
    };
    let mut read = |part, index: usize, level: &Level, memory: &mut [u8]| {
        // SAFETY: promised by the caller.
        unsafe { (raw.read)(raw.context, part, index as i32, level, memory.as_mut_ptr()) }
    };
    // SAFETY: promised by the caller. Here and below, the borrow ends before the next call to C++,
    // which can use the backend.
    let mut step = unsafe { &mut *backend }.use_texture(&request);
    let level = loop {
        match step {
            Step::Done(level) => break level,
            Step::Read(mut load) => {
                load.read(&request, &mut read);
                // SAFETY: as above.
                step = unsafe { &mut *backend }.upload(&request, load);
            }
        }
    };
    // SAFETY: as above.
    let (problems, dropped_current) = unsafe { &mut *backend }.textures.take_problems();
    for text in problems {
        // SAFETY: promised by the caller.
        unsafe { (raw.report)(raw.context, text.as_ptr(), text.len()) };
    }
    Used { level, dropped_current }
}

/// # Safety
/// `backend` and `level` must be valid, and `read` callable with `context` and memory for the level.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_level_pixel(
    backend: *const Backend,
    level: *const Level,
    u: f32,
    v: f32,
    read: ReadFn,
    context: *mut c_void,
    index: i32,
) -> u32 {
    // SAFETY: promised by the caller.
    let level = unsafe { *level };
    let color = read_pixel(&level, (u, v), &mut |level, memory| {
        // SAFETY: promised by the caller.
        unsafe { read(context, Part::Texture, index, level, memory.as_mut_ptr()) }
    });
    color.unwrap_or_else(|| {
        // SAFETY: promised by the caller. Nothing calls C++ any more, except for the message.
        let device = &unsafe { &*backend }.device;
        device.log(LogLevel::Error, format_args!("Bad texture format."));
        0
    })
}
