//! `VertexBufferGL33`: the vertices and triangles of a shape on the graphics card.

use std::ops::Range;

use super::layout::{self, MeshVertex};
use super::INDEX;
use crate::gl::{names, Device, Level};
use crate::mesh::Vertices;
use crate::shape::faces::Faces;

pub struct ShapeBuffer {
    array: u32,
    vertices: u32,
    /// 0 if there are no triangles.
    indices: u32,
    /// Vertices may change.
    dynamic: bool,
    vertex_count: usize,
    /// The indices of each section, one after the other.
    sections: Vec<Range<i32>>,
}

/// What to draw for some sections.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MeshRange {
    pub array: u32,
    pub first: i32,
    pub count: i32,
}

/// Of a face with `corners` corners, whose triangles all start at the first one.
fn index_count(corners: usize) -> i32 {
    (corners as i32 - 2) * 3
}

fn triangles(corners: &[i16]) -> impl Iterator<Item = i16> + '_ {
    corners.windows(2).skip(1).flat_map(|pair| [corners[0], pair[0], pair[1]])
}

impl ShapeBuffer {
    /// `sections` are places in `faces`. `None` for a shape without vertices, or if OpenGL has no
    /// room for the indices.
    pub fn new(
        device: &mut Device,
        vertices: &Vertices,
        faces: &Faces,
        sections: impl Iterator<Item = Range<usize>>,
        dynamic: bool,
    ) -> Option<Self> {
        let vertex_count = vertices.positions.len();
        if vertex_count == 0 {
            device.log(Level::Debug, format_args!("GL33: Empty vertices."));
            // C++ deletes an array that it has not made, which does nothing.
            device.gl.delete_vertex_array(0);
            return None;
        }
        let array = device.gl.gen_vertex_array();
        device.bind_array(array);
        let gl = &device.gl;
        let mut buffer = Self {
            array,
            vertices: gl.gen_buffer(),
            indices: 0,
            dynamic,
            vertex_count,
            sections: Vec::new(),
        };
        gl.bind_buffer(names::ARRAY_BUFFER, buffer.vertices);
        let usage = if dynamic { names::DYNAMIC_DRAW } else { names::STATIC_DRAW };
        gl.buffer_room(names::ARRAY_BUFFER, vertex_count * MeshVertex::SIZE, usage);
        buffer.copy_vertices(device, vertices);

        let count: i32 = faces.iter().map(|face| index_count(face.corners.len())).sum();
        if count > 0 {
            if !buffer.make_indices(device, faces, count as usize) {
                device.log(Level::Error, format_args!("GL33: IBO map failed"));
                buffer.delete(device);
                return None;
            }
            let mut start = 0;
            for section in sections {
                let faces = faces.range(section);
                let count: i32 = faces.map(|face| index_count(face.corners.len())).sum();
                buffer.sections.push(start..start + count);
                start += count;
            }
        }
        layout::mesh(&*device.gl);
        device.bind_array(0);
        Some(buffer)
    }

    pub fn delete(self, device: &mut Device) {
        device.bindings.array_deleted(self.array);
        device.gl.delete_vertex_array(self.array);
        device.gl.delete_buffer(self.vertices);
        if self.indices != 0 {
            device.gl.delete_buffer(self.indices);
        }
    }

    /// `Update`, which copies the vertices of buffers that are not made to change only if `changed`.
    /// Returns whether it did.
    pub fn update(&self, device: &Device, vertices: &Vertices, changed: bool) -> bool {
        let copy = self.dynamic || changed;
        if copy {
            self.copy_vertices(device, vertices);
        }
        copy
    }

    /// Drivers move static buffers to slower memory if they are mapped with
    /// `MAP_INVALIDATE_BUFFER_BIT`, and wait for the last frame without it for the others.
    fn copy_vertices(&self, device: &Device, vertices: &Vertices) {
        let gl = &device.gl;
        gl.bind_buffer(names::ARRAY_BUFFER, self.vertices);
        // DIVERGENCE: C++ writes past the end of the buffer if there are more vertices than before.
        let mut write = |memory: &mut [u8]| {
            let vertices = vertices.positions.iter().zip(vertices.normals).zip(vertices.uvs);
            for (to, ((&position, &normal), &uv)) in
                memory.chunks_exact_mut(MeshVertex::SIZE).zip(vertices)
            {
                MeshVertex { position, normal: -normal, uv }.write(to);
            }
        };
        let size = self.vertex_count * MeshVertex::SIZE;
        let mapped = if self.dynamic {
            let access = names::MAP_WRITE_BIT | names::MAP_INVALIDATE_BUFFER_BIT;
            gl.map_buffer_range(names::ARRAY_BUFFER, 0, size, access, &mut write)
        } else {
            gl.map_buffer(names::ARRAY_BUFFER, size, &mut write)
        };
        if mapped {
            gl.unmap_buffer(names::ARRAY_BUFFER);
        } else {
            device.log(Level::Error, format_args!("GL33: VBO map failed"));
        }
    }

    /// The vertex array has to be bound, because it keeps the buffer. False if mapping fails.
    fn make_indices(&mut self, device: &Device, faces: &Faces, count: usize) -> bool {
        let gl = &device.gl;
        self.indices = gl.gen_buffer();
        gl.bind_buffer(names::ELEMENT_ARRAY_BUFFER, self.indices);
        // DIVERGENCE: a face with one corner takes three indices away, and C++ writes past the end of
        // the buffer. This leaves out what has no room.
        let mut write = |memory: &mut [u8]| {
            let indices = faces.iter().flat_map(|face| triangles(face.corners));
            for (to, index) in memory.chunks_exact_mut(INDEX).zip(indices) {
                to.copy_from_slice(&index.to_ne_bytes());
            }
        };
        let (target, usage) = (names::ELEMENT_ARRAY_BUFFER, names::STATIC_DRAW);
        if !gl.buffer_filled(target, count * INDEX, usage, &mut write) {
            return false;
        }
        gl.unmap_buffer(target);
        true
    }

    /// The indices from section `begin` to the one before `end`, unless there are none.
    pub fn range(&self, begin: i32, end: i32) -> Option<MeshRange> {
        // DIVERGENCE: C++ reads outside of the list for sections that do not exist.
        let section = |i: i32| self.sections.get(usize::try_from(i).ok()?);
        let first = section(begin)?.start;
        let count = section(end.checked_sub(1)?)?.end - first;
        (count > 0).then_some(MeshRange { array: self.array, first, count })
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use poseidon_core::math::Vector3;

    use super::*;
    use crate::gl::fake::{device, Calls};
    use crate::mesh::Uv;
    use crate::shape::faces::{Layout, NewFaces};

    const POINT: Vector3 = Vector3 { x: 1.0, y: 2.0, z: 3.0 };

    /// Two sections: a square, and a triangle with a line.
    fn make(dynamic: bool, map_fails: bool) -> (Device, Rc<Calls>, Option<ShapeBuffer>) {
        let (mut device, calls) = device();
        calls.map_fails.set(map_fails);
        let mut faces = NewFaces::with_capacity(0, Layout::ITANIUM);
        faces.push(0, 0, [0, 1, 2, 3].into_iter());
        let middle = faces.words().len();
        faces.push(0, 1, [3, 2, 1].into_iter());
        faces.push(0, 1, [3, 2].into_iter());
        let sections = [0..middle, middle..faces.words().len()];
        let vertices = Vertices {
            positions: &[POINT; 4],
            normals: &[POINT; 4],
            uvs: &[Uv { u: 4.0, v: 5.0 }; 4],
            ..Default::default()
        };
        let sections = sections.into_iter();
        let buffer = ShapeBuffer::new(&mut device, &vertices, &faces.as_faces(), sections, dynamic);
        (device, calls, buffer)
    }

    #[test]
    fn faces_become_fans() {
        let (_, calls, buffer) = make(false, false);
        let calls = calls.take();
        let indices: Vec<u8> =
            [0i16, 1, 2, 0, 2, 3, 3, 2, 1].iter().flat_map(|index| index.to_ne_bytes()).collect();
        assert!(calls.contains(&format!("map_buffer 34963 0 35001 {indices:?}")), "{calls:?}");
        let vertex: Vec<u8> =
            [1f32, 2., 3., -1., -2., -3., 4., 5.].iter().flat_map(|x| x.to_ne_bytes()).collect();
        assert!(calls.contains(&format!("map_buffer 34962 0 35001 {:?}", vertex.repeat(4))));
        assert_eq!(calls.last().unwrap(), "bind_vertex_array 0");

        let buffer = buffer.unwrap();
        let range = |first, count| Some(MeshRange { array: 1, first, count });
        assert_eq!(buffer.range(0, 1), range(0, 6));
        assert_eq!(buffer.range(1, 2), range(6, 3));
        assert_eq!(buffer.range(0, 2), range(0, 9));
        assert_eq!([buffer.range(0, 0), buffer.range(1, 1), buffer.range(0, 3)], [None; 3]);
    }

    #[test]
    fn only_changed_or_dynamic_vertices_are_copied() {
        for dynamic in [false, true] {
            let (device, calls, buffer) = make(dynamic, false);
            let buffer = buffer.unwrap();
            calls.take();
            assert_eq!(buffer.update(&device, &Vertices::default(), false), dynamic);
            assert_eq!(calls.take().len(), if dynamic { 3 } else { 0 });
            assert!(buffer.update(&device, &Vertices::default(), true));
            // MAP_WRITE_BIT | MAP_INVALIDATE_BUFFER_BIT, or WRITE_ONLY.
            let access =
                if dynamic { "map_buffer 34962 0 10 " } else { "map_buffer 34962 0 35001 " };
            assert!(calls.take()[1].starts_with(access));
        }
    }

    #[test]
    fn nothing_is_left_after_a_failure() {
        let (_, calls, buffer) = make(false, true);
        assert!(buffer.is_none());
        let log = ["Error: GL33: VBO map failed", "Error: GL33: IBO map failed"];
        assert_eq!(calls.log.take(), log);
        let calls = calls.take();
        let deleted = ["delete_vertex_array 1", "delete_buffer 2", "delete_buffer 3"];
        assert_eq!(calls[calls.len() - 3..], deleted);
    }
}
