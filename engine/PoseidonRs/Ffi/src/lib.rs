//! C interface to the Rust port; declared in `include/PoseidonRs/PoseidonRs.h`.
//!
//! Functions here only convert arguments. A panic aborts the process rather than unwinding
//! into C++.

use std::ffi::c_void;

use poseidon_core::{lzss, InStream, OutStream};

pub type WriteFn = unsafe extern "C" fn(context: *mut c_void, data: *const u8, size: usize);

#[repr(C)]
pub struct StreamState {
    pos: usize,
    fail: bool,
    eof: bool,
}

impl From<&InStream<'_>> for StreamState {
    fn from(stream: &InStream<'_>) -> Self {
        Self { pos: stream.tell(), fail: stream.fail(), eof: stream.eof() }
    }
}

/// `data` as a slice, allowing the null pointers C++ uses for empty buffers.
///
/// # Safety
/// `data` must point to `size` readable bytes that stay unchanged for `'a`, or `size` must be 0.
unsafe fn bytes<'a>(data: *const u8, size: usize) -> &'a [u8] {
    if size == 0 {
        &[]
    } else {
        // SAFETY: promised by the caller.
        unsafe { std::slice::from_raw_parts(data, size) }
    }
}

/// # Safety
/// `src` must be readable for `src_size` bytes, `dst` writable for `dst_size` bytes and not
/// overlapping `src`, and `state` writable.
#[no_mangle]
pub unsafe extern "C" fn prs_lzss_decode(
    dst: *mut u8,
    dst_size: usize,
    src: *const u8,
    src_size: usize,
    state: *mut StreamState,
) -> bool {
    // SAFETY: promised by the caller.
    let mut stream = InStream::new(unsafe { bytes(src, src_size) });
    let result = lzss::decode(&mut stream, dst_size);
    // SAFETY: promised by the caller.
    unsafe { state.write(StreamState::from(&stream)) };
    match result {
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
    unsafe { write(context, out.as_bytes().as_ptr(), out.as_bytes().len()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn append(context: *mut c_void, data: *const u8, size: usize) {
        // SAFETY: the test passes a Vec<u8> as context, and `data` comes from this crate.
        unsafe { (*context.cast::<Vec<u8>>()).extend_from_slice(bytes(data, size)) };
    }

    #[test]
    fn round_trip_through_the_c_interface() {
        let plain = b"hello hello hello hello";
        let mut packed: Vec<u8> = Vec::new();
        let mut plain_again = [0u8; 23];
        let mut state = StreamState { pos: 0, fail: true, eof: true };
        // SAFETY: all pointers come from live buffers of the stated sizes.
        let ok = unsafe {
            prs_lzss_encode(plain.as_ptr(), plain.len(), append, (&raw mut packed).cast());
            prs_lzss_decode(plain_again.as_mut_ptr(), 23, packed.as_ptr(), packed.len(), &mut state)
        };
        assert!(ok && !state.fail && !state.eof);
        assert_eq!((state.pos, &plain_again), (packed.len(), plain));
    }
}
