//! Adding one shape to another.

use poseidon_core::math::Matrix4;

use super::faces::FacesMut;
use crate::mesh::{Vertex, Vertices};

/// What to do with the vertices of the added shape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Merged {
    /// Vertices that are not there yet.
    pub new: Vec<Vertex>,
    /// The new number of each vertex.
    pub numbers: Vec<i32>,
}

/// Which vertices of the same place, normal and texture coordinates are one: `AddVertex`.
pub(super) const PRECISION: (f32, f32) = (0.005, 0.05);

/// The vertices of `Merge`: moves those of the `other` shape and finds out which it needs.
pub fn merge_vertices(own: Vertices, other: Vertices, to_own: &Matrix4) -> Merged {
    let own_count = own.positions.len();
    let mut merged = Merged::default();
    // The new vertices once more, as arrays to look for others in.
    let (mut positions, mut normals, mut flags, mut uvs) = (vec![], vec![], vec![], vec![]);
    let places = other.positions.iter().zip(other.normals);
    for ((&position, &normal), (&clip, &uv)) in places.zip(other.flags.iter().zip(other.uvs)) {
        let position = to_own.transform(position);
        let vertex = Vertex { position, normal: to_own.rotate(normal), flags: clip, uv };
        let find = |vertices: Vertices| vertices.find(&vertex, None, 0, PRECISION.0, PRECISION.1);
        let new = Vertices { positions: &positions, normals: &normals, flags: &flags, uvs: &uvs };
        let found = find(own).or_else(|| find(new).map(|number| own_count + number));
        merged.numbers.push(found.unwrap_or(own_count + merged.new.len()) as i32);
        if found.is_none() {
            positions.push(vertex.position);
            normals.push(vertex.normal);
            flags.push(vertex.flags);
            uvs.push(vertex.uv);
            merged.new.push(vertex);
        }
    }
    merged
}

/// Gives the corners of faces their new numbers.
pub fn renumber(faces: &mut FacesMut, numbers: &[i32]) {
    faces.for_each(|mut face| {
        for corner in face.corners_mut() {
            // DIVERGENCE: C++ reads memory outside of the list for a vertex that does not exist.
            let new = usize::try_from(*corner).ok().and_then(|corner| numbers.get(corner));
            // Vertices have short numbers in C++, too.
            *corner = new.map_or(*corner, |&new| new as i16);
        }
    });
}

#[cfg(test)]
mod tests {
    use poseidon_core::math::Vector3;

    use super::super::faces::tests::stream;
    use super::*;
    use crate::mesh::Uv;

    #[test]
    fn vertices() {
        let own = Vertices {
            positions: &[Vector3::ASIDE, Vector3::UP],
            normals: &[Vector3::UP; 2],
            flags: &[1, 1],
            uvs: &[Uv::default(); 2],
        };
        let other = Vertices {
            positions: &[Vector3::ZERO, Vector3::ASIDE, Vector3::ASIDE, Vector3::ZERO],
            normals: &[Vector3::UP; 4],
            flags: &[1, 1, 1, 2],
            uvs: &[Uv::default(); 4],
        };
        let merged = merge_vertices(own, other, &Matrix4::translation(Vector3::UP));
        assert_eq!(merged.numbers, [1, 2, 2, 3]);
        assert_eq!(merged.new[0].position, Vector3::UP + Vector3::ASIDE);
        assert_eq!((merged.new.len(), merged.new[1].flags), (2, 2));
    }

    #[test]
    fn corners() {
        let mut faces = stream([(1, 2, &[0, 1, 9, -1])]);
        renumber(&mut faces.as_faces_mut(), &[7, 0x1_0002]);
        assert_eq!(faces, stream([(1, 2, &[7, 2, 9, -1])]));
    }
}
