use std::ffi::c_void;

use poseidon_formats::codepage::{self, Codepage};
use poseidon_formats::csv;
use poseidon_formats::font::{self, FontData};

use crate::{bytes, send, Reply, Stream, WriteFn};

/// By the values of the C++ enum, whose converter takes anything else for CP1252.
const CODEPAGES: [Codepage; 4] =
    [Codepage::Utf8, Codepage::Cp1252, Codepage::Cp1250, Codepage::Cp1251];

pub(crate) fn codepage(index: i32) -> Codepage {
    usize::try_from(index).ok().and_then(|i| CODEPAGES.get(i).copied()).unwrap_or(Codepage::Cp1252)
}

fn index(codepage: Codepage) -> i32 {
    CODEPAGES.iter().position(|&c| c == codepage).map_or(1, |i| i as i32)
}

/// # Safety
/// `name` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_codepage_of_unlisted_language(name: *const u8, size: usize) -> i32 {
    // SAFETY: promised by the caller.
    index(Codepage::of_unlisted_language(unsafe { bytes(name, size) }))
}

/// # Safety
/// `text` must be readable for `size` bytes, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_codepage_transcode(
    text: *const u8,
    size: usize,
    from: i32,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send(&codepage::transcode(bytes(text, size), codepage(from)), write, context) };
}

/// # Safety
/// `text` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_codepage_select(text: *const u8, size: usize, preferred: i32) -> i32 {
    // SAFETY: promised by the caller.
    index(codepage::select(unsafe { bytes(text, size) }, codepage(preferred)))
}

/// # Safety
/// `text` must be readable for `size` bytes, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_codepage_decode(
    text: *const u8,
    size: usize,
    preferred: i32,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    unsafe { send(&codepage::decode(bytes(text, size), codepage(preferred)), write, context) };
}

/// # Safety
/// `stream` must be valid, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_csv_cell(stream: *mut Stream, write: WriteFn, context: *mut c_void) {
    // SAFETY: promised by the caller.
    unsafe { send(&(*stream).with(csv::read_cell), write, context) };
}

/// # Safety
/// `stream` must be valid, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_csv_row(
    stream: *mut Stream,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    let row = unsafe { (*stream).with(csv::read_row) };
    let mut reply = Reply::default();
    reply.list(row.as_deref().unwrap_or_default(), |reply, cell| reply.bytes(cell));
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
    row.is_some()
}

/// # Safety
/// `stream` must be valid, `name` readable for `name_size` bytes, and `write` callable with
/// `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_font_parse(
    stream: *mut Stream,
    name: *const u8,
    name_size: usize,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let name = unsafe { bytes(name, name_size) };
    // SAFETY: promised by the caller.
    let font = unsafe { (*stream).with(|stream| FontData::parse(stream, name)) };
    let mut reply = Reply::default();
    reply.bytes(&font.name);
    reply.i32(font.max_width);
    reply.i32(font.max_height);
    reply.count(font.texture_numbers.len());
    font.texture_numbers.iter().for_each(|&number| reply.i32(number));
    reply.list(&font.glyphs, |reply, glyph| {
        for value in [
            glyph.char_code,
            glyph.texture_number,
            glyph.x,
            glyph.y,
            glyph.width,
            glyph.height,
            glyph.texture_width,
            glyph.texture_height,
        ] {
            reply.i32(value);
        }
        reply.bytes(&glyph.texture_name);
    });
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
}

#[no_mangle]
pub extern "C" fn prs_font_bucket_pixel_size(ideal: f32) -> i32 {
    font::bucket_pixel_size(ideal)
}
