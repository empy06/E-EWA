use std::ffi::c_void;
use std::io::{BufReader, Read};

use poseidon_core::{InStream, OutStream};
use poseidon_formats::pbo::{Cipher, Headers, Xor1024};

use crate::fs::borrow;
use crate::{bytes, send, Reply, WriteFn};

pub type DecodeFn = unsafe extern "C" fn(
    context: *mut c_void,
    cipher: *const u8,
    cipher_size: usize,
    data: *const u8,
    size: usize,
    plain: *mut u8,
    plain_size: usize,
) -> bool;

/// A cipher of the C++ registry.
struct Registered {
    name: Vec<u8>,
    decode: DecodeFn,
    context: *mut c_void,
}

impl Cipher for Registered {
    fn decode(&self, input: &mut InStream<'_>, len: usize) -> Option<Vec<u8>> {
        let data = input.remaining_bytes();
        let mut plain = vec![0; len];
        // SAFETY: `prs_pbo_headers`, which made this, is still running, and its caller promised
        // that `decode` can be called. The buffers have the stated sizes.
        let ok = unsafe {
            (self.decode)(
                self.context,
                self.name.as_ptr(),
                self.name.len(),
                data.as_ptr(),
                data.len(),
                plain.as_mut_ptr(),
                len,
            )
        };
        ok.then_some(plain)
    }

    fn encode(&self, _: &mut OutStream, _: &[u8]) {
        unreachable!("only made for reading");
    }
}

/// # Safety
/// `handle` must be an open file, or 0 for an empty one. `decode` must be callable with
/// `decode_context`, and `write` with `write_context`.
#[no_mangle]
pub unsafe extern "C" fn prs_pbo_headers(
    handle: isize,
    decode: DecodeFn,
    decode_context: *mut c_void,
    write: WriteFn,
    write_context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    let file = (handle != 0).then(|| unsafe { borrow(handle) });
    let bank: Box<dyn Read + '_> = match &file {
        Some(file) => Box::new(&**file),
        None => Box::new(std::io::empty()),
    };
    let headers = Headers::read(BufReader::new(bank), &|name| {
        Some(Box::new(Registered { name: name.to_vec(), decode, context: decode_context }))
    });
    let Ok(headers) = headers else { return false };
    let mut reply = Reply::default();
    reply.list(&headers.properties, |reply, property| {
        reply.bytes(&property.name);
        reply.bytes(&property.value);
    });
    reply.list(&headers.entries, |reply, entry| {
        reply.bytes(&entry.name);
        for value in [entry.magic, entry.uncompressed_size, entry.offset, entry.time, entry.length]
        {
            reply.i32(value);
        }
    });
    reply.u64(headers.size);
    reply.u64(headers.end as u64);
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, write_context) };
    true
}

/// # Safety
/// `data` must be readable for `size` bytes, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_xor1024_decode(
    data: *const u8,
    size: usize,
    plain_size: usize,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    let mut data = InStream::new(unsafe { bytes(data, size) });
    let plain = Xor1024::default().decode(&mut data, plain_size);
    if let Some(plain) = &plain {
        // SAFETY: promised by the caller.
        unsafe { send(plain, write, context) };
    }
    plain.is_some()
}

/// # Safety
/// `data` must be readable for `size` bytes, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_xor1024_encode(
    data: *const u8,
    size: usize,
    write: WriteFn,
    context: *mut c_void,
) {
    let mut out = OutStream::new();
    // SAFETY: promised by the caller.
    Xor1024::default().encode(&mut out, unsafe { bytes(data, size) });
    // SAFETY: promised by the caller.
    unsafe { send(out.as_bytes(), write, context) };
}
