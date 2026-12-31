use std::ffi::c_void;
use std::ptr;

use poseidon_render::image::*;

use crate::{bytes, send, Reply, WriteFn};

/// # Safety
/// `path` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_image_container(path: *const u8, size: usize) -> u8 {
    // SAFETY: promised by the caller.
    Container::by_path(unsafe { bytes(path, size) }) as u8
}

#[no_mangle]
pub extern "C" fn prs_image_data_size(width: i32, height: i32, format: u8) -> usize {
    data_size(width, height, PixelFormat::from_u8(format))
}

/// # Safety
/// `source` must be readable for `source_size` bytes, and `target` writable for as many bytes as
/// `prs_image_data_size` gives for `to`. The two must not overlap.
#[no_mangle]
pub unsafe extern "C" fn prs_image_convert(
    source: *const u8,
    source_size: usize,
    width: i32,
    height: i32,
    from: u8,
    to: u8,
    target: *mut u8,
) -> bool {
    // SAFETY: promised by the caller.
    let source = unsafe { bytes(source, source_size) };
    let side = |size: i32| usize::try_from(size).unwrap_or(0);
    let (from, to) = (PixelFormat::from_u8(from), PixelFormat::from_u8(to));
    let Some(pixels) = convert_pixels(source, side(width), side(height), from, to) else {
        return false;
    };
    // SAFETY: the result has the size that the caller promises to have room for.
    unsafe { ptr::copy_nonoverlapping(pixels.as_ptr(), target, pixels.len()) };
    true
}

/// # Safety
/// `rgb` must be readable for three bytes for each pixel, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_bmp_write(
    width: i32,
    height: i32,
    rgb: *const u8,
    top_down: bool,
    write: WriteFn,
    context: *mut c_void,
) {
    let side = |size: i32| usize::try_from(size).unwrap_or(0);
    let (width, height) = (side(width), side(height));
    // SAFETY: promised by the caller.
    let rgb = unsafe { bytes(rgb, width * height * 3) };
    let file = if top_down {
        write_bmp(width, height, &bottom_up(width, rgb))
    } else {
        write_bmp(width, height, rgb)
    };
    // SAFETY: promised by the caller.
    unsafe { send(&file, write, context) };
}

/// A `ScreenshotFiles`.
///
/// # Safety
/// `path` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_screenshot_files(path: *const u8, size: usize) -> u8 {
    // SAFETY: promised by the caller.
    screenshot_files(unsafe { bytes(path, size) }) as u8
}

/// # Safety
/// `write` must be callable with `context`.
unsafe fn send_dds(dds: &Dds, write: WriteFn, context: *mut c_void) {
    let mut reply = Reply::default();
    reply.i32(dds.format as i32);
    reply.i32(dds.width);
    reply.i32(dds.height);
    reply.list(&dds.levels, |reply, level| {
        reply.i32(level.width);
        reply.i32(level.height);
        reply.bytes(&level.data);
    });
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
}

/// # Safety
/// `data` must be readable for `size` bytes, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_dds_read(
    data: *const u8,
    size: usize,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send_dds(&read_dds(bytes(data, size)), write, context) };
}

/// # Safety
/// As for `prs_dds_read`.
#[no_mangle]
pub unsafe extern "C" fn prs_dds_from_paa(
    data: *const u8,
    size: usize,
    is_paa: bool,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send_dds(&paa_to_dds(bytes(data, size), is_paa), write, context) };
}

#[repr(C)]
pub struct RawLevel {
    width: i32,
    height: i32,
    data: *const u8,
    size: usize,
}

/// Writes nothing for a picture that is not valid.
///
/// # Safety
/// `levels` must point to `level_count` levels, their data must be readable for the sizes in them,
/// and `write` must be callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_dds_write(
    format: u8,
    width: i32,
    height: i32,
    levels: *const RawLevel,
    level_count: usize,
    write: WriteFn,
    context: *mut c_void,
) {
    let level = |i| {
        // SAFETY: promised by the caller.
        let (level, data) = unsafe {
            let level = &*levels.add(i);
            (level, bytes(level.data, level.size))
        };
        Level { width: level.width, height: level.height, data: data.to_vec() }
    };
    let levels = (0..level_count).map(level).collect();
    let dds = Dds { format: PixelFormat::from_u8(format), width, height, levels };
    // SAFETY: promised by the caller.
    unsafe { send(&write_dds(&dds).unwrap_or_default(), write, context) };
}
