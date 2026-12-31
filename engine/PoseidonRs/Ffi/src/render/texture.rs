use std::ffi::c_void;
use std::ptr;

use poseidon_render::texture::*;

use crate::{bytes, Reply, Stream, WriteFn};

/// The number of a `PacFormat`, which could be any in C++.
fn format(number: u8) -> Option<TextureFormat> {
    TextureFormat::VALUES.get(usize::from(number)).copied()
}

fn side(size: i32) -> usize {
    usize::try_from(size).unwrap_or(0)
}

#[repr(C)]
pub struct RawHeader {
    is_paa: bool,
    is_alpha: bool,
    is_transparent: bool,
    format: u8,
    average: u32,
    transparent: i32,
    level_count: i32,
    /// How many levels were looked at, also for a damaged file.
    levels_seen: i32,
    color_count: i32,
    colors: [u32; 256],
}

/// False for a damaged file; then only `levels` and `levels_seen` are set.
///
/// # Safety
/// `name` and `data` must be readable for their sizes, `levels` must point to `level_count` levels
/// and `header` to a header. Nobody else may use these two during the call.
#[no_mangle]
pub unsafe extern "C" fn prs_texture_header(
    name: *const u8,
    name_size: usize,
    data: *const u8,
    size: usize,
    levels: *mut Level,
    level_count: usize,
    header: *mut RawHeader,
) -> bool {
    // SAFETY: promised by the caller.
    let (name, data, levels, raw) = unsafe {
        let levels = std::slice::from_raw_parts_mut(levels, level_count);
        (bytes(name, name_size), bytes(data, size), levels, &mut *header)
    };
    let (header, seen) = read_header(name, data, levels);
    raw.levels_seen = seen as i32;
    let Some(header) = header else { return false };
    raw.is_paa = header.is_paa;
    raw.is_alpha = header.is_alpha;
    raw.is_transparent = header.is_transparent;
    raw.format = header.format as u8;
    raw.average = header.average;
    raw.transparent = header.transparent.map_or(-1, |index| index as i32);
    raw.level_count = header.level_count as i32;
    raw.color_count = header.colors.len() as i32;
    raw.colors[..header.colors.len()].copy_from_slice(&header.colors);
    true
}

/// A `PacLevelMem` with the palette of its file.
#[repr(C)]
pub struct RawTarget {
    width: i32,
    height: i32,
    pitch: i32,
    source: u8,
    format: u8,
    is_paa: bool,
    transparent: i32,
    colors: *const u32,
    color_count: usize,
}

/// 0, or a `LoadError`. In that case the memory is set to 0.
///
/// # Safety
/// `stream` must be a valid stream that nobody else uses during the call. `target` must be
/// readable, and its colours for their number. `memory` must be writable for `Target::size`.
#[no_mangle]
pub unsafe extern "C" fn prs_texture_load(
    stream: *mut Stream,
    target: *const RawTarget,
    memory: *mut u8,
) -> i32 {
    // SAFETY: promised by the caller.
    let raw = unsafe { &*target };
    let (Some(source), Some(format)) = (format(raw.source), format(raw.format)) else {
        return LoadError::Damaged as i32;
    };
    let (width, height, pitch) = (side(raw.width), side(raw.height), side(raw.pitch));
    let target = Target { format, width, height, pitch };
    let colors = if raw.color_count == 0 {
        &[]
    } else {
        // SAFETY: promised by the caller.
        unsafe { std::slice::from_raw_parts(raw.colors, raw.color_count) }
    };
    let palette = Palette { colors, transparent: usize::try_from(raw.transparent).ok() };
    // SAFETY: promised by the caller.
    let loaded =
        unsafe { (*stream).with(|input| load(input, raw.is_paa, source, palette, &target)) };
    match loaded {
        Ok(pixels) => {
            // SAFETY: `load` gives `Target::size` bytes, for which the caller has room.
            unsafe { ptr::copy_nonoverlapping(pixels.as_ptr(), memory, pixels.len()) };
            0
        }
        Err(error) => {
            // SAFETY: as above.
            unsafe { ptr::write_bytes(memory, 0, target.size()) };
            error as i32
        }
    }
}

/// False for a format that C++ reports, even if it gets a row length.
///
/// # Safety
/// `pitch` must point to the row length from before.
#[no_mangle]
pub unsafe extern "C" fn prs_texture_pitch(
    number: u8,
    width: i16,
    align: i32,
    pitch: *mut i16,
) -> bool {
    let Some(format) = format(number) else { return false };
    // SAFETY: promised by the caller.
    let pitch = unsafe { &mut *pitch };
    let (length, result) = format.pitch(width, align, *pitch);
    *pitch = length;
    result.is_ok()
}

/// False if the format is not supported.
///
/// # Safety
/// Both pictures must be readable, and `data` writable, for `height` rows. They must not overlap,
/// and the padding of the last row may be missing.
#[no_mangle]
pub unsafe extern "C" fn prs_texture_interpolate(
    number: u8,
    data: *mut u8,
    with: *const u8,
    width: i32,
    height: i32,
    pitch: i32,
    factor: f32,
) -> bool {
    let Some(format) = format(number).filter(|format| format.can_mix()) else { return false };
    let (width, height, pitch) = (side(width), side(height), side(pitch));
    if width == 0 || height == 0 {
        return true;
    }
    let size = (height - 1) * pitch + width * 2;
    // SAFETY: promised by the caller.
    let (data, with) = unsafe { (std::slice::from_raw_parts_mut(data, size), bytes(with, size)) };
    interpolate(format, data, with, width, pitch, factor)
}

/// A picture whose pixels can be read, or `None`.
///
/// # Safety
/// If the format is supported, `data` must hold a picture of this size that nobody changes during
/// `'a`.
unsafe fn picture<'a>(
    number: u8,
    data: *const u8,
    width: usize,
    height: usize,
) -> Option<(TextureFormat, &'a [u8])> {
    let format = format(number).filter(|format| format.has_pixels())?;
    let size = match format {
        TextureFormat::Dxt1 => width.div_ceil(4) * height.div_ceil(4) * 8,
        _ => width * height * 2,
    };
    // SAFETY: promised by the caller.
    Some((format, unsafe { bytes(data, size) }))
}

/// ARGB8888, or 0 if the format is not supported.
///
/// # Safety
/// `data` must hold a picture of this size and format.
#[no_mangle]
pub unsafe extern "C" fn prs_texture_pixel(
    number: u8,
    data: *const u8,
    width: i32,
    height: i32,
    u: f32,
    v: f32,
) -> u32 {
    let (width, height) = (side(width), side(height));
    // SAFETY: promised by the caller.
    let picture = unsafe { picture(number, data, width, height) };
    picture.and_then(|(format, data)| pixel(format, data, width, height, u, v)).unwrap_or(0)
}

/// The same for a pixel by its numbers of column and row.
///
/// # Safety
/// As for `prs_texture_pixel`.
#[no_mangle]
pub unsafe extern "C" fn prs_texture_pixel_at(
    number: u8,
    data: *const u8,
    width: i32,
    height: i32,
    x: i32,
    y: i32,
) -> u32 {
    let (width, height) = (side(width), side(height));
    // SAFETY: promised by the caller.
    let picture = unsafe { picture(number, data, width, height) };
    picture.and_then(|(format, data)| pixel_at(format, data, width, side(x), side(y))).unwrap_or(0)
}

/// A `Loader`.
///
/// # Safety
/// `path` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_texture_loader(path: *const u8, size: usize) -> u8 {
    // SAFETY: promised by the caller.
    loader(unsafe { bytes(path, size) }) as u8
}

/// # Safety
/// `name` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_texture_animated_number(name: *const u8, size: usize) -> i32 {
    // SAFETY: promised by the caller.
    animated_number(unsafe { bytes(name, size) })
}

/// False if the name has no two dots; then only `prefix` is set, to the whole name.
///
/// # Safety
/// `name` must be readable for `size` bytes, and `prefix` and `postfix` must be writable.
#[no_mangle]
pub unsafe extern "C" fn prs_texture_animated_name(
    name: *const u8,
    size: usize,
    prefix: *mut usize,
    postfix: *mut usize,
) -> bool {
    // SAFETY: promised by the caller.
    let parts = animated_name(unsafe { bytes(name, size) });
    let (before, after) = parts.map_or((size, 0), |parts| (parts.0.len(), parts.1.len()));
    // SAFETY: promised by the caller.
    unsafe { (*prefix, *postfix) = (before, after) };
    parts.is_some()
}

#[repr(C)]
pub struct RawText {
    data: *const u8,
    size: usize,
}

/// # Safety
/// `texts` must point to `count` texts, and each of these must be readable for its size, for `'a`.
pub(super) unsafe fn texts<'a>(texts: *const RawText, count: usize) -> Vec<&'a [u8]> {
    let text = |i| {
        // SAFETY: promised by the caller.
        unsafe {
            let text = &*texts.add(i);
            bytes(text.data, text.size)
        }
    };
    (0..count).map(text).collect()
}

/// The number of a pattern, or -1.
///
/// # Safety
/// `path` must be readable for `size` bytes, `patterns` for `count` texts, and each of these for
/// its size.
#[no_mangle]
pub unsafe extern "C" fn prs_texture_surface(
    path: *const u8,
    size: usize,
    patterns: *const RawText,
    count: usize,
) -> i32 {
    // SAFETY: promised by the caller.
    let patterns = unsafe { texts(patterns, count) };
    // SAFETY: promised by the caller.
    let found = find_surface(unsafe { bytes(path, size) }, &patterns);
    found.map_or(-1, |index| index as i32)
}

/// # Safety
/// `path` must be readable for `size` bytes, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_texture_loose_paths(
    path: *const u8,
    size: usize,
    write: WriteFn,
    context: *mut c_void,
) {
    let mut reply = Reply::default();
    // SAFETY: promised by the caller.
    let paths = loose_paths(unsafe { bytes(path, size) });
    reply.list(&paths, |reply, path| reply.bytes(path));
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
}

/// 0 for a picture that cannot be a texture.
#[no_mangle]
pub extern "C" fn prs_picture_level_count(width: i32, height: i32) -> i32 {
    picture_level_count(width, height).map_or(0, |count| count as i32)
}

/// # Safety
/// `rgba` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_picture_average(rgba: *const u8, size: usize) -> u32 {
    // SAFETY: promised by the caller.
    picture_average(unsafe { bytes(rgba, size) })
}

/// False if the format is not supported.
///
/// # Safety
/// `rgba` must be readable for `size` bytes, and `memory` writable for as many pixels of the format.
#[no_mangle]
pub unsafe extern "C" fn prs_picture_to_texture(
    rgba: *const u8,
    size: usize,
    number: u8,
    memory: *mut u8,
) -> bool {
    // SAFETY: promised by the caller.
    let rgba = unsafe { bytes(rgba, size) };
    let Some(pixels) = format(number).and_then(|format| picture_to_texture(rgba, format)) else {
        return false;
    };
    // SAFETY: promised by the caller.
    unsafe { ptr::copy_nonoverlapping(pixels.as_ptr(), memory, pixels.len()) };
    true
}
