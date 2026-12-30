use std::ffi::c_void;

use poseidon_formats::preproc;

use crate::{append, bytes, send, WriteFn};

pub type OpenFn = unsafe extern "C" fn(
    context: *mut c_void,
    name: *const u8,
    name_size: usize,
    reply: WriteFn,
    reply_context: *mut c_void,
) -> bool;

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
    unsafe { send(&output, write, write_context) };
    error
}
