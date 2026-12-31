use std::ffi::c_void;
use std::slice;

use poseidon_render::text::*;

use super::texture::{texts, RawText};
use crate::{bytes, Reply, WriteFn};

/// # Safety
/// `data` must point to `count` elements that stay unchanged for `'a`, or `count` must be 0.
unsafe fn elements<'a, T>(data: *const T, count: usize) -> &'a [T] {
    match count {
        0 => &[],
        // SAFETY: promised by the caller.
        _ => unsafe { slice::from_raw_parts(data, count) },
    }
}

/// The number of a prefix, or -1.
///
/// # Safety
/// `name` must be readable for `size` bytes, `prefixes` for `count` texts, and each of these for
/// its size.
#[no_mangle]
pub unsafe extern "C" fn prs_text_font(
    name: *const u8,
    size: usize,
    prefixes: *const RawText,
    count: usize,
) -> i32 {
    // SAFETY: promised by the caller.
    let (name, prefixes) = unsafe { (bytes(name, size), texts(prefixes, count)) };
    find_font(name, &prefixes).map_or(-1, |index| index as i32)
}

/// # Safety
/// `path` must be readable for `size` bytes, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_text_font_paths(
    path: *const u8,
    size: usize,
    write: WriteFn,
    context: *mut c_void,
) {
    let mut reply = Reply::default();
    // SAFETY: promised by the caller.
    let paths = font_paths(unsafe { bytes(path, size) });
    reply.list(&paths, |reply, path| reply.bytes(path));
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
}

/// # Safety
/// `glyphs` must be readable for `count` glyphs and `text` for `size` bytes, and `write` must be
/// callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_text_layout(
    glyphs: *const Glyph,
    count: usize,
    text: *const u8,
    size: usize,
    screen: &TextScreen,
    font_height: f32,
    text_size: f32,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let (glyphs, text) = unsafe { (elements(glyphs, count), bytes(text, size)) };
    let letters = layout_flat(glyphs, text, text_scale(screen, font_height, text_size));
    let mut reply = Reply::default();
    reply.list(&letters, |reply, letter| {
        reply.i32(letter.glyph);
        reply.floats(&[letter.advance, letter.width, letter.height]);
        reply.floats(&letter.texture);
    });
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
}

/// # Safety
/// `glyphs` must be readable for `count` glyphs and `text` for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_text_width(
    glyphs: *const Glyph,
    count: usize,
    text: *const u8,
    size: usize,
    scale: f32,
) -> f32 {
    // SAFETY: promised by the caller.
    unsafe { flat_width(elements(glyphs, count), bytes(text, size), scale) }
}

fn space_reply(letters: &[SpaceLetter]) -> Reply {
    let mut reply = Reply::default();
    reply.list(letters, |reply, letter| {
        reply.i32(letter.index);
        reply.floats(&letter.position);
        letter.corners.iter().for_each(|corner| reply.floats(corner));
        reply.floats(&letter.texture);
    });
    reply
}

/// # Safety
/// `glyphs` must be readable for `count` glyphs and `text` for `size` bytes, and `write` must be
/// callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_text_space_layout(
    glyphs: *const Glyph,
    count: usize,
    max_height: i32,
    text: *const u8,
    size: usize,
    start: &[f32; 3],
    plane: &TextPlane,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let (glyphs, text) = unsafe { (elements(glyphs, count), bytes(text, size)) };
    let letters = layout_in_space(glyphs, max_height, text, *start, plane);
    // SAFETY: promised by the caller.
    unsafe { space_reply(&letters).send(write, context) };
}

/// # Safety
/// `glyphs` must be readable for `count` glyphs and `text` for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_text_space_width(
    glyphs: *const Glyph,
    count: usize,
    max_height: i32,
    text: *const u8,
    size: usize,
) -> f32 {
    // SAFETY: promised by the caller.
    unsafe { width_in_space(elements(glyphs, count), max_height, bytes(text, size)) }
}

#[no_mangle]
pub extern "C" fn prs_text_space_scale(
    view: &TextView,
    distance: f32,
    up: f32,
    max_height: i32,
) -> f32 {
    space_scale(view, distance, up, max_height)
}

#[no_mangle]
pub extern "C" fn prs_text_snap(view: &TextView, position: &mut [f32; 3]) {
    *position = snap_to_pixel(view, *position);
}

/// # Safety
/// `quads` must be readable for `count` quads, and `write` must be callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_text_clip(
    quads: *const TextQuad,
    count: usize,
    scale: f32,
    plane: &TextPlane,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let letters = clip_quads(unsafe { elements(quads, count) }, scale, plane);
    // SAFETY: promised by the caller.
    unsafe { space_reply(&letters).send(write, context) };
}
