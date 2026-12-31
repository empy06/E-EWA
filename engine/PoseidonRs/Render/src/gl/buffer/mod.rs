//! Buffers of vertices and indices, render targets and shadow maps: `EngineGL33_{VertexBuffer,
//! ShadowDepth,2DRendering}.cpp`, `GLVertexAttribLayouts.hpp`, `GLBufferMap.hpp` and
//! `GLIndexBuffer.hpp`.
//!
//! C++ keeps what asks the engine, the window or a texture: which maps the shaders of a frame read,
//! the list of draws, the order at the end of a frame, and writing pictures. The helpers of
//! `GLBufferMap.hpp` are [`ShapeBuffer`], the only one here that maps buffers. The check of
//! `GLIndexBuffer.hpp`, in debug builds only, is left out: who binds indices here has just bound
//! the vertex array.

mod layout;
mod queue;
mod shadow;
mod shape;
mod target;

pub use queue::QueueBuffers;
pub use shadow::{AlphaBatch, Casters, ShadowMaps};
pub use shape::{MeshRange, ShapeBuffer};
pub use target::FrameTarget;

use super::{names, Device};
use crate::color::PackedColor;
use crate::frame::Draw;

/// The part of the backend that belongs to this module. Shapes and the queue have their own buffers.
#[derive(Default)]
pub struct Buffers {
    pub target: FrameTarget,
    pub shadows: ShadowMaps,
}

/// Bytes of an index.
const INDEX: usize = size_of::<u16>();

impl Device {
    /// `EngineGL33::Clear`: the color, unless `None`, and depth and stencil.
    pub fn clear(&self, color: Option<PackedColor>, depth: bool) {
        let mut mask = 0;
        if let Some(PackedColor(color)) = color {
            let part = |shift: u32| (color >> shift & 0xff) as f32 / 255.0;
            self.gl.clear_color(part(16), part(8), part(0), part(24));
            mask |= names::COLOR_BUFFER_BIT;
        }
        if depth {
            mask |= names::DEPTH_BUFFER_BIT | names::STENCIL_BUFFER_BIT;
        }
        self.clear_buffers(mask);
    }

    /// `render::clear::WithMask`. Depth is only cleared while it may be written.
    pub fn clear_buffers(&self, mask: u32) {
        if mask & names::DEPTH_BUFFER_BIT != 0 {
            self.gl.depth_mask(true);
        }
        if mask != 0 {
            self.gl.clear(mask);
        }
    }

    /// The first half of `EngineGL33::EmitDraw`. Without a texture, 0, a unit keeps the one it has.
    /// Unit 0 is active afterwards, which other calls count on.
    pub fn bind_mesh(&mut self, array: u32, textures: [u32; 2]) {
        self.bind_array(array);
        if textures[1] != 0 {
            self.bind_texture(1, textures[1]);
        }
        if textures[0] != 0 {
            self.bind_texture(0, textures[0]);
        } else {
            self.activate_unit(0);
        }
    }

    /// The second half of `EngineGL33::EmitDraw`, after the constants for the shaders.
    pub fn draw_mesh(&self, first: i32, count: i32, instances: i32) {
        let offset = Draw::index_byte_offset(first, INDEX) as usize;
        let (mode, kind) = (names::TRIANGLES, names::UNSIGNED_SHORT);
        if instances > 1 {
            self.gl.draw_elements_instanced(mode, count, kind, offset, instances);
        } else {
            self.gl.draw_elements(mode, count, kind, offset);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::device;
    use super::*;

    #[test]
    fn clears_what_is_asked_for() {
        let (device, calls) = device();
        device.clear(Some(PackedColor(0xff00_3300)), true);
        assert_eq!(calls.take(), ["clear_color 0 0.2 0 1", "depth_mask true", "clear 17664"]);
        device.clear(None, false);
        assert!(calls.take().is_empty());
        device.clear(Some(PackedColor(0)), false);
        assert_eq!(calls.take(), ["clear_color 0 0 0 0", "clear 16384"]);
    }

    #[test]
    fn binds_and_draws_a_mesh() {
        let (mut device, calls) = device();
        device.bind_mesh(7, [0, 5]);
        assert_eq!(
            calls.take(),
            [
                "bind_vertex_array 7",
                "active_texture 33985",
                "bind_texture 3553 5",
                "active_texture 33984"
            ]
        );
        device.draw_mesh(3, 6, 1);
        device.draw_mesh(3, 6, 2);
        assert_eq!(
            calls.take(),
            ["draw_elements 4 6 5123 6", "draw_elements_instanced 4 6 5123 6 2"]
        );
    }
}
