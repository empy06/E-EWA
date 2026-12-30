//! C interface to the Rust port; declared in `include/PoseidonRs/PoseidonRs.h`.
//!
//! Functions here only convert arguments. A panic aborts the process rather than unwinding
//! into C++.

use std::ffi::c_void;

use poseidon_core::{lzss, InStream, OutStream};
use poseidon_formats::preproc;

pub type WriteFn = unsafe extern "C" fn(context: *mut c_void, data: *const u8, size: usize);

pub type OpenFn = unsafe extern "C" fn(
    context: *mut c_void,
    name: *const u8,
    name_size: usize,
    reply: WriteFn,
    reply_context: *mut c_void,
) -> bool;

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

/// A [`WriteFn`] whose context is a `Vec<u8>`.
unsafe extern "C" fn append(context: *mut c_void, data: *const u8, size: usize) {
    // SAFETY: the functions here that pass it on also pass a live Vec<u8>, and the caller of a
    // WriteFn promises `size` readable bytes.
    unsafe { (*context.cast::<Vec<u8>>()).extend_from_slice(bytes(data, size)) };
}

/// # Safety
/// `name` and `data` must be readable for their sizes, `open` callable with `open_context`, and
/// `write` with `write_context`.
#[no_mangle]
pub unsafe extern "C" fn prs_preprocess(
    name: *const u8,
    name_size: usize,
    data: *const u8,
    size: usize,
    relative_includes: bool,
    open: OpenFn,
    open_context: *mut c_void,
    write: WriteFn,
    write_context: *mut c_void,
) -> i32 {
    // SAFETY: promised by the caller.
    let (name, data) = unsafe { (bytes(name, name_size), bytes(data, size)) };
    let mut source = |name: &[u8]| {
        let mut file: Vec<u8> = Vec::new();
        let reply = (&raw mut file).cast();
        // SAFETY: promised by the caller; `file` outlives the call.
        unsafe { open(open_context, name.as_ptr(), name.len(), append, reply) }.then_some(file)
    };
    let result = if relative_includes {
        preproc::preprocess(name, data, &mut source)
    } else {
        preproc::preprocess_script(name, data, &mut source)
    };
    let (output, error) = match result {
        Ok(output) => (output, 0),
        Err(error) => match error.kind.code() {
            Some(0) => (error.output, -2),
            code => (error.output, code.unwrap_or(-1)),
        },
    };
    // SAFETY: promised by the caller; the buffer outlives the call.
    unsafe { write(write_context, output.as_ptr(), output.len()) };
    error
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn open(
        _: *mut c_void,
        name: *const u8,
        name_size: usize,
        reply: WriteFn,
        reply_context: *mut c_void,
    ) -> bool {
        // SAFETY: called by prs_preprocess.
        let found = unsafe { bytes(name, name_size) } == b"cfg/a.hpp";
        if found {
            let text = b"#define A 1";
            // SAFETY: as above.
            unsafe { reply(reply_context, text.as_ptr(), text.len()) };
        }
        found
    }

    #[test]
    fn preprocess_through_the_c_interface() {
        let run = |text: &[u8], relative| {
            let name = b"cfg/main.cpp";
            let mut out: Vec<u8> = Vec::new();
            // SAFETY: all pointers come from live buffers of the stated sizes.
            let error = unsafe {
                prs_preprocess(
                    name.as_ptr(),
                    name.len(),
                    text.as_ptr(),
                    text.len(),
                    relative,
                    open,
                    std::ptr::null_mut(),
                    append,
                    (&raw mut out).cast(),
                )
            };
            (error, out)
        };
        let include = b"#include \"a.hpp\"\nx = A;";
        assert_eq!(run(include, true), (0, b"\nx = 1;".to_vec()));
        assert_eq!(run(include, false).0, 1);
        assert_eq!(run(b"#ifdef B\n", true).0, -2);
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
