use std::ffi::c_void;

use poseidon_core::{lzss, OutStream};

use crate::{bytes, send, Stream, WriteFn};

/// # Safety
/// `stream` must be valid, and `dst` writable for `dst_size` bytes and not overlapping its data.
#[no_mangle]
pub unsafe extern "C" fn prs_lzss_decode(
    dst: *mut u8,
    dst_size: usize,
    stream: *mut Stream,
) -> bool {
    // SAFETY: promised by the caller.
    match unsafe { (*stream).with(|stream| lzss::decode(stream, dst_size)) } {
        Ok(data) => {
            // SAFETY: `data` is `dst_size` long and `dst` is writable for that many bytes.
            unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len()) };
            true
        }
        Err(_) => false,
    }
}

/// # Safety
/// `src` must be readable for `src_size` bytes, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_lzss_encode(
    src: *const u8,
    src_size: usize,
    write: WriteFn,
    context: *mut c_void,
) {
    let mut out = OutStream::new();
    // SAFETY: promised by the caller.
    lzss::encode(&mut out, unsafe { bytes(src, src_size) });
    // SAFETY: promised by the caller; the buffer outlives the call.
    unsafe { send(out.as_bytes(), write, context) };
}
