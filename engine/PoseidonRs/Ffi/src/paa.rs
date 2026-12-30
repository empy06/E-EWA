use std::ffi::c_void;

use poseidon_formats::paa::{self, AlphaKind, DecodeError, Format, Image};

use crate::{bytes, send, WriteFn};

#[repr(C)]
pub struct PaaInfo {
    magic: u16,
    width: u16,
    height: u16,
    palette_colors: u16,
    mipmap_count: i32,
    has_transparent_blocks: bool,
}

/// # Safety
/// `data` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_paa_info(data: *const u8, size: usize) -> PaaInfo {
    // SAFETY: promised by the caller.
    let info = paa::read_info(unsafe { bytes(data, size) });
    PaaInfo {
        magic: info.magic,
        width: info.width,
        height: info.height,
        palette_colors: info.palette_colors,
        mipmap_count: info.mipmap_count as i32,
        has_transparent_blocks: info.has_transparent_blocks,
    }
}

/// # Safety
/// `data` must be readable for `size` bytes, `width` and `height` writable, and `write` callable
/// with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_paa_decode(
    data: *const u8,
    size: usize,
    is_paa: bool,
    level: usize,
    width: *mut i32,
    height: *mut i32,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let (w, h, rgba) = match paa::decode_mip(unsafe { bytes(data, size) }, is_paa, level) {
        Ok(image) => (image.width, image.height, image.rgba),
        Err(DecodeError::Pixels { width, height }) => (width, height, Vec::new()),
        Err(DecodeError::Header) => (0, 0, Vec::new()),
    };
    // SAFETY: promised by the caller.
    unsafe {
        width.write(w as i32);
        height.write(h as i32);
        send(&rgba, write, context);
    }
}

/// # Safety
/// `rgba` must be readable for `size` bytes, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_paa_encode(
    rgba: *const u8,
    size: usize,
    width: usize,
    height: usize,
    magic: u16,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    let Some(format) = Format::from_magic(magic) else { return false };
    // SAFETY: promised by the caller.
    let image = Image { width, height, rgba: unsafe { bytes(rgba, size) }.to_vec() };
    let Ok(file) = paa::encode(&image, format) else { return false };
    // SAFETY: promised by the caller.
    unsafe { send(&file, write, context) };
    true
}

/// # Safety
/// `rgba` must be readable for 4 bytes for each pixel, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_dxt_compress(
    rgba: *const u8,
    width: usize,
    height: usize,
    dxt: i32,
    write: WriteFn,
    context: *mut c_void,
) {
    let compress = match dxt {
        1 => paa::compress_dxt1,
        3 => paa::compress_dxt3,
        _ => paa::compress_dxt5,
    };
    // SAFETY: promised by the caller.
    unsafe { send(&compress(bytes(rgba, width * height * 4), width, height), write, context) };
}

/// `kind` is 0 for opaque, 1 for cutout and 2 for blend.
#[repr(C)]
pub struct AlphaStats {
    kind: i32,
    min: i32,
    max: i32,
    mean: i32,
    clear: f64,
    opaque: f64,
    partial: f64,
}

/// # Safety
/// `rgba` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_alpha_classify(
    rgba: *const u8,
    size: usize,
    partial_threshold: f64,
    clear_threshold: f64,
) -> AlphaStats {
    // SAFETY: promised by the caller.
    let rgba = unsafe { bytes(rgba, size) };
    let stats = paa::classify_alpha(rgba, partial_threshold, clear_threshold);
    AlphaStats {
        kind: match stats.kind {
            AlphaKind::Opaque => 0,
            AlphaKind::Cutout => 1,
            AlphaKind::Blend => 2,
        },
        min: stats.min.into(),
        max: stats.max.into(),
        mean: stats.mean.into(),
        clear: stats.clear,
        opaque: stats.opaque,
        partial: stats.partial,
    }
}
