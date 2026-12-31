//! Sorting of vertices and faces.

use std::cmp::Ordering;
use std::ops::Range;

use poseidon_core::math::Vector3;
use poseidon_core::sort::qsort;

use super::faces::{Face, FacesMut, NewFaces, Texture};
use super::special;
use crate::mesh::{flags, Uv};

/// The order of textures by address. C++ puts the difference into an `int`, so that textures far
/// from each other can be in any order, but it is the same one here.
pub(super) fn compare_textures(a: Texture, b: Texture) -> Ordering {
    (a.wrapping_sub(b) as i32).cmp(&0)
}

/// The arrays of a shape that have an entry for every vertex.
pub struct VertexArrays<'a> {
    pub positions: &'a mut [Vector3],
    pub normals: &'a mut [Vector3],
    pub flags: &'a mut [u32],
    pub uvs: &'a mut [Uv],
    /// The point that a vertex was made from.
    pub points: &'a mut [i16],
}

/// `SortVertices`: by material, by light and by the point they were made from. `point_to_vertex`
/// and the corners of the faces are changed with them.
pub fn sort_vertices(vertices: VertexArrays, point_to_vertex: &mut [i16], faces: &mut FacesMut) {
    struct Key {
        vertex: usize,
        kind: u32,
        point: i16,
    }

    fn rearrange<T: Copy>(elements: &mut [T], order: &[Key]) {
        let old = elements.to_vec();
        for (to, key) in elements.iter_mut().zip(order) {
            // DIVERGENCE: C++ reads past the end if the arrays differ in length.
            *to = old.get(key.vertex).copied().unwrap_or(*to);
        }
    }

    let kinds = vertices.flags.iter().map(|flags| flags & (flags::USER_MASK | flags::LIGHT_MASK));
    let mut order: Vec<_> = kinds
        .zip(vertices.points.iter())
        .enumerate()
        .map(|(vertex, (kind, &point))| Key { vertex, kind, point })
        .collect();
    qsort(&mut order, |a, b| a.kind.cmp(&b.kind).then(a.point.cmp(&b.point)));
    rearrange(vertices.positions, &order);
    rearrange(vertices.normals, &order);
    rearrange(vertices.flags, &order);
    rearrange(vertices.uvs, &order);
    rearrange(vertices.points, &order);

    let mut new_places = vec![0_i16; order.len()];
    for (new, key) in order.iter().enumerate() {
        // Vertices have short numbers in C++, too.
        new_places[key.vertex] = new as i16;
    }
    let update = |vertex: &mut i16| {
        // DIVERGENCE: C++ reads memory outside of the list for a vertex that does not exist.
        let new = usize::try_from(*vertex).ok().and_then(|vertex| new_places.get(vertex));
        *vertex = new.copied().unwrap_or(*vertex);
    };
    point_to_vertex.iter_mut().for_each(update);
    faces.for_each(|mut face| face.corners_mut().iter_mut().for_each(update));
}

/// `Optimize`: puts faces with the same texture next to each other.
pub fn sort_faces(faces: &mut FacesMut) {
    /// Should keep faces with ordered alpha where they are, but looks for the flag twice in the
    /// first face, so the second one can have it.
    fn compare(a: &Face, b: &Face) -> Ordering {
        if a.special & special::ALPHA_ORDERED != 0 {
            return Ordering::Equal;
        }
        compare_textures(a.texture, b.texture)
    }

    struct Run<'a> {
        first: Face<'a>,
        range: Range<usize>,
    }

    let all = faces.as_faces();
    let mut runs: Vec<Run> = Vec::new();
    for face in all.iter() {
        match runs.last_mut() {
            Some(run) if compare(&face, &run.first).is_eq() => run.range.end = face.at.end,
            _ => runs.push(Run { range: face.at.clone(), first: face }),
        }
    }
    if runs.len() < 2 {
        return;
    }
    qsort(&mut runs, |a, b| compare(&a.first, &b.first));
    let mut sorted = NewFaces::with_capacity(all.len(), all.layout());
    for run in &runs {
        sorted.append(all.words(run.range.clone()), 0);
    }
    faces.replace(&sorted);
}

#[cfg(test)]
mod tests {
    use super::super::faces::tests::stream;
    use super::*;

    #[test]
    fn vertices() {
        let mut positions = [0.0, 1.0, 2.0, 3.0].map(|x| Vector3::new(x, 0.0, 0.0));
        let mut normals = positions.map(|v| -v);
        let mut kinds = [flags::USER_STEP, flags::LIGHT_SUN | 1, 1, 2];
        let mut uvs = [0.0, 1.0, 2.0, 3.0].map(|u| Uv { u, v: 0.0 });
        let mut points = [0, 1, 3, 2];
        let mut point_to_vertex = [0, 1, 3, 2, -1, 9];
        let mut faces = stream([(1, 0, &[0, 1, 2]), (1, 0, &[3, 99])]);
        let arrays = VertexArrays {
            positions: &mut positions,
            normals: &mut normals,
            flags: &mut kinds,
            uvs: &mut uvs,
            points: &mut points,
        };
        sort_vertices(arrays, &mut point_to_vertex, &mut faces.as_faces_mut());
        assert_eq!(positions.map(|v| v.x), [3.0, 2.0, 1.0, 0.0]);
        assert_eq!(normals.map(|v| v.x), [-3.0, -2.0, -1.0, 0.0]);
        assert_eq!(kinds, [2, 1, flags::LIGHT_SUN | 1, flags::USER_STEP]);
        assert_eq!((uvs[0].u, points), (3.0, [2, 3, 1, 0]));
        assert_eq!(point_to_vertex, [3, 2, 0, 1, -1, 9]);
        assert_eq!(faces, stream([(1, 0, &[3, 2, 1]), (1, 0, &[0, 99])]));
    }

    #[test]
    fn faces() {
        let mut faces = stream([(3, 0, &[1]), (3, 1, &[2]), (1, 0, &[3]), (3, 0, &[4])]);
        sort_faces(&mut faces.as_faces_mut());
        let sorted = [(1, 0, &[3][..]), (3, 0, &[4]), (3, 0, &[1]), (3, 1, &[2])];
        let mut expected = stream(sorted);
        assert_eq!(faces.words(), expected.words());
        // A face with ordered alpha belongs to whatever is before it.
        let ordered = special::ALPHA_ORDERED;
        faces = stream([(3, 0, &[1]), (1, ordered, &[2])]);
        sort_faces(&mut faces.as_faces_mut());
        assert_eq!(faces, stream([(3, 0, &[1]), (1, ordered, &[2])]));
        expected = stream([(1, 0, &[2]), (3, ordered, &[1])]);
        faces = stream([(3, ordered, &[1]), (1, 0, &[2])]);
        sort_faces(&mut faces.as_faces_mut());
        assert_eq!(faces.words(), expected.words());
    }

    #[test]
    fn far_textures() {
        assert!(compare_textures(0x1_0000_0000, 0).is_eq());
        assert!(compare_textures(0x9000_0000, 0).is_lt());
        assert!(compare_textures(1, 2).is_lt());
    }
}
