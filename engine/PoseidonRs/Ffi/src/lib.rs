//! C interface to the Rust port; declared in `include/PoseidonRs/PoseidonRs.h`.
//!
//! Functions here only convert arguments. A panic aborts the process rather than unwinding
//! into C++.
//!
//! Results made of several values travel as one block of bytes, see [`Reply`].

use std::ffi::c_void;

use poseidon_core::InStream;

pub mod audio;
pub mod gl33;
pub mod input;
pub mod net;
pub mod render;
pub mod ui_leaf;

mod addon_fs;
mod fs;
mod game_ai;
mod game_mission;
mod lzss;
mod p3d;
mod paa;
mod paramfile;
mod pbo;
mod preproc;
mod random;
mod rtm;
mod stringtable;
mod text;
mod wave;
mod world_entities;
mod world_scene;
mod world_sim;
mod world_terrain;
mod world_weapons;
mod wrp;

pub use addon_fs::*;
pub use fs::*;
pub use game_ai::*;
pub use game_mission::*;
pub use lzss::*;
pub use p3d::*;
pub use paa::*;
pub use paramfile::*;
pub use pbo::*;
pub use preproc::*;
pub use random::*;
pub use rtm::*;
pub use stringtable::*;
pub use text::*;
pub use wave::*;
pub use world_entities::*;
pub use world_scene::*;
pub use world_sim::*;
pub use world_terrain::*;
pub use world_weapons::*;
pub use wrp::*;

pub type WriteFn = unsafe extern "C" fn(context: *mut c_void, data: *const u8, size: usize);

/// A C++ `QIStream`: its whole buffer and its state, which is updated by the call.
#[repr(C)]
pub struct Stream {
    data: *const u8,
    size: usize,
    pos: usize,
    fail: bool,
    eof: bool,
}

impl Stream {
    /// # Safety
    /// `data` must be readable for `size` bytes, and `pos` not above `size`.
    unsafe fn with<T>(&mut self, read: impl FnOnce(&mut InStream<'_>) -> T) -> T {
        // SAFETY: promised by the caller.
        let data = unsafe { bytes(self.data, self.size) };
        let mut stream = InStream::resume(data, self.pos, self.fail, self.eof);
        let result = read(&mut stream);
        (self.pos, self.fail, self.eof) = (stream.tell(), stream.fail(), stream.eof());
        result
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

/// A [`WriteFn`] whose context is a `Vec<u8>`.
unsafe extern "C" fn append(context: *mut c_void, data: *const u8, size: usize) {
    // SAFETY: the functions here that pass it on also pass a live Vec<u8>, and the caller of a
    // WriteFn promises `size` readable bytes.
    unsafe { (*context.cast::<Vec<u8>>()).extend_from_slice(bytes(data, size)) };
}

/// # Safety
/// `write` must be callable with `context`.
unsafe fn send(data: &[u8], write: WriteFn, context: *mut c_void) {
    // SAFETY: promised by the caller; `data` outlives the call.
    unsafe { write(context, data.as_ptr(), data.len()) };
}

/// Values for `Poseidon::Rust::Reply` in `Bridge.hpp`, which takes them in the same order.
/// Everything is little-endian and unaligned.
#[derive(Default)]
struct Reply(Vec<u8>);

impl Reply {
    fn u32(&mut self, value: u32) {
        self.0.extend(value.to_le_bytes());
    }

    fn i32(&mut self, value: i32) {
        self.0.extend(value.to_le_bytes());
    }

    fn u64(&mut self, value: u64) {
        self.0.extend(value.to_le_bytes());
    }

    fn count(&mut self, count: usize) {
        self.u32(u32::try_from(count).expect("list too long for C++"));
    }

    fn u32s(&mut self, values: &[u32]) {
        values.iter().for_each(|&value| self.u32(value));
    }

    fn floats(&mut self, values: &[f32]) {
        self.0.extend(values.iter().flat_map(|value| value.to_le_bytes()));
    }

    /// Bytes with their number, also for text.
    fn bytes(&mut self, bytes: &[u8]) {
        self.count(bytes.len());
        self.0.extend_from_slice(bytes);
    }

    fn list<T>(&mut self, items: &[T], mut item: impl FnMut(&mut Self, &T)) {
        self.count(items.len());
        items.iter().for_each(|i| item(self, i));
    }

    /// # Safety
    /// `write` must be callable with `context`.
    unsafe fn send(&self, write: WriteFn, context: *mut c_void) {
        // SAFETY: promised by the caller.
        unsafe { send(&self.0, write, context) };
    }
}

#[cfg(test)]
mod tests;
