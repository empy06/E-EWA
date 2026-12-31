//! C interface of the OpenGL backend, `poseidon_render::gl`; declared in `include/PoseidonRs/GL33.h`.

mod buffer;
mod draw;
mod opengl;
mod shader;
mod texture;

use poseidon_render::gl::{Backend, BindCounts, Device, Level};

pub use buffer::*;
pub use draw::*;
use opengl::OpenGl;

type Log = extern "C" fn(level: Level, text: *const u8, size: usize);

/// # Safety
/// `functions` must point to a table that stays, as described in the header.
#[no_mangle]
pub unsafe extern "C" fn prs_gl33_new(functions: *const opengl::Table, to: Log) -> Box<Backend> {
    // SAFETY: promised by the caller.
    let gl = OpenGl::new(unsafe { &*functions });
    Box::new(Backend::new(Device::new(Box::new(gl), move |level, text| {
        to(level, text.as_ptr(), text.len());
    })))
}

#[no_mangle]
pub extern "C" fn prs_gl33_bind_array(backend: &mut Backend, array: u32) {
    backend.device.bind_array(array);
}

#[no_mangle]
pub extern "C" fn prs_gl33_bind_texture(backend: &mut Backend, unit: i32, texture: u32) {
    backend.device.bind_texture(unit, texture);
}

#[no_mangle]
pub extern "C" fn prs_gl33_activate_unit(backend: &mut Backend, unit: i32) {
    backend.device.activate_unit(unit);
}

#[no_mangle]
pub extern "C" fn prs_gl33_array_deleted(backend: &mut Backend, array: u32) {
    backend.device.bindings.array_deleted(array);
}

#[no_mangle]
pub extern "C" fn prs_gl33_texture_deleted(backend: &mut Backend, texture: u32) {
    backend.device.bindings.texture_deleted(texture);
}

#[no_mangle]
pub extern "C" fn prs_gl33_invalidate_bindings(backend: &mut Backend) {
    backend.device.bindings.invalidate();
}

#[no_mangle]
pub extern "C" fn prs_gl33_is_texture_bound(backend: &Backend, unit: i32, texture: u32) -> bool {
    backend.device.bindings.is_texture_bound(unit, texture)
}

#[no_mangle]
pub extern "C" fn prs_gl33_bind_counts(backend: &Backend) -> BindCounts {
    backend.device.bindings.counts()
}
