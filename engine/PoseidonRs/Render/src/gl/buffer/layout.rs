//! `GLVertexAttribLayouts.hpp`: how the shaders read vertices. The vertex array and the buffer have
//! to be bound.

use std::mem::offset_of;

use poseidon_core::math::Vector3;

use crate::gl::{names, Gl};
use crate::mesh::{ScreenVertex, Uv};

/// A vertex of a shape as the graphics card has it: `SVertex`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshVertex {
    pub position: Vector3,
    /// Points inwards.
    pub normal: Vector3,
    pub uv: Uv,
}

impl MeshVertex {
    pub const SIZE: usize = size_of::<Self>();

    pub fn write(&self, to: &mut [u8]) {
        let Self { position: p, normal: n, uv } = *self;
        let numbers = [p.x, p.y, p.z, n.x, n.y, n.z, uv.u, uv.v];
        for (to, number) in to.chunks_exact_mut(4).zip(numbers) {
            to.copy_from_slice(&number.to_ne_bytes());
        }
    }
}

/// Numbers from `offset` to attribute `index`.
pub fn floats(gl: &dyn Gl, index: u32, count: i32, stride: usize, offset: usize) {
    gl.enable_vertex_attrib_array(index);
    gl.vertex_attrib_pointer(index, count, names::FLOAT, false, stride as i32, offset);
}

/// `SetupTLVertexLayout`, for the shader `vsScreen`.
pub fn screen(gl: &dyn Gl) {
    let stride = size_of::<ScreenVertex>();
    let color = |index, offset| {
        gl.enable_vertex_attrib_array(index);
        let (count, kind) = (names::BGRA as i32, names::UNSIGNED_BYTE);
        gl.vertex_attrib_pointer(index, count, kind, true, stride as i32, offset);
    };
    floats(gl, 0, 3, stride, offset_of!(ScreenVertex, position));
    floats(gl, 1, 1, stride, offset_of!(ScreenVertex, rhw));
    color(2, offset_of!(ScreenVertex, color));
    color(3, offset_of!(ScreenVertex, specular));
    floats(gl, 4, 2, stride, offset_of!(ScreenVertex, t0));
    floats(gl, 5, 2, stride, offset_of!(ScreenVertex, t1));
}

/// `SetupSVertexLayout`, for the shaders `vsTransform` and `vsShadow`.
pub fn mesh(gl: &dyn Gl) {
    floats(gl, 0, 3, MeshVertex::SIZE, offset_of!(MeshVertex, position));
    floats(gl, 1, 3, MeshVertex::SIZE, offset_of!(MeshVertex, normal));
    floats(gl, 2, 2, MeshVertex::SIZE, offset_of!(MeshVertex, uv));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_read_as_blue_green_red_alpha() {
        let (device, calls) = crate::gl::fake::device();
        screen(&*device.gl);
        let calls = calls.take();
        assert_eq!(calls.len(), 12);
        assert_eq!(calls[3], "vertex_attrib_pointer 1 1 5126 false 40 12");
        assert_eq!(calls[5], "vertex_attrib_pointer 2 32993 5121 true 40 16");
        assert_eq!(calls[11], "vertex_attrib_pointer 5 2 5126 false 40 32");
    }

    #[test]
    fn a_vertex_is_written_as_it_is_read() {
        let position = Vector3 { x: 1.0, y: 2.0, z: 3.0 };
        let normal = Vector3 { x: 4.0, y: 5.0, z: 6.0 };
        let mut bytes = [0; MeshVertex::SIZE];
        MeshVertex { position, normal, uv: Uv { u: 7.0, v: 8.0 } }.write(&mut bytes);
        let at = |offset: usize| f32::from_ne_bytes(bytes[offset..offset + 4].try_into().unwrap());
        assert_eq!(at(offset_of!(MeshVertex, position)), 1.0);
        assert_eq!(at(offset_of!(MeshVertex, normal)), 4.0);
        assert_eq!(at(offset_of!(MeshVertex, uv)), 7.0);
    }
}
