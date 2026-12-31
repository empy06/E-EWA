//! `CreateVB` and `DestroyVB`: the buffers for what is drawn in 2D or not by the graphics card's own
//! transformation.

use super::{layout, INDEX};
use crate::gl::{names, Device};
use crate::mesh::ScreenVertex;

/// One buffer for vertices and one for indices, read in two ways. 0 is none.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueueBuffers {
    pub vertices: u32,
    pub indices: u32,
    /// Reads a [`ScreenVertex`].
    pub screen_array: u32,
    /// Reads the same bytes as a vertex of a shape. The normal is made of what is not one.
    pub mesh_array: u32,
}

impl QueueBuffers {
    pub fn new(device: &mut Device, vertex_count: usize, index_count: usize) -> Self {
        let gl = &device.gl;
        let (vertices, indices) = (gl.gen_buffer(), gl.gen_buffer());
        let (screen_array, mesh_array) = (gl.gen_vertex_array(), gl.gen_vertex_array());

        device.bind_array(screen_array);
        let gl = &device.gl;
        gl.bind_buffer(names::ARRAY_BUFFER, vertices);
        let size = vertex_count * size_of::<ScreenVertex>();
        gl.buffer_room(names::ARRAY_BUFFER, size, names::DYNAMIC_DRAW);
        gl.bind_buffer(names::ELEMENT_ARRAY_BUFFER, indices);
        gl.buffer_room(names::ELEMENT_ARRAY_BUFFER, index_count * INDEX, names::DYNAMIC_DRAW);
        layout::screen(&**gl);

        device.bind_array(mesh_array);
        let gl = &device.gl;
        gl.bind_buffer(names::ARRAY_BUFFER, vertices);
        gl.bind_buffer(names::ELEMENT_ARRAY_BUFFER, indices);
        layout::mesh(&**gl);

        device.bind_array(0);
        Self { vertices, indices, screen_array, mesh_array }
    }

    pub fn delete(self, device: &mut Device) {
        for buffer in [self.indices, self.vertices] {
            if buffer != 0 {
                device.gl.delete_buffer(buffer);
            }
        }
        for array in [self.screen_array, self.mesh_array] {
            if array != 0 {
                device.bindings.array_deleted(array);
                device.gl.delete_vertex_array(array);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_arrays_have_both_buffers() {
        let (mut device, calls) = crate::gl::fake::device();
        let buffers = QueueBuffers::new(&mut device, 10, 20);
        let expected = QueueBuffers { vertices: 1, indices: 2, screen_array: 3, mesh_array: 4 };
        assert_eq!(buffers, expected);
        let made = calls.take();
        for (call, count) in [
            ("bind_buffer 34962 1", 2),
            ("bind_buffer 34963 2", 2),
            ("buffer_room 34962 400 35048", 1),
            ("buffer_room 34963 40 35048", 1),
        ] {
            assert_eq!(made.iter().filter(|made| *made == call).count(), count, "{call}");
        }
        assert_eq!(made.last().unwrap(), "bind_vertex_array 0");

        buffers.delete(&mut device);
        let deleted = [
            "delete_buffer 2",
            "delete_buffer 1",
            "delete_vertex_array 3",
            "delete_vertex_array 4",
        ];
        assert_eq!(calls.take(), deleted);
        QueueBuffers::default().delete(&mut device);
        assert!(calls.take().is_empty());
    }
}
