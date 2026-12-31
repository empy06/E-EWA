//! `Vertex.cpp`.

use poseidon_core::math::{at_least, Vector3};

use super::{at, flags, Uv};

/// `CalculateHints`: the flags that any vertex has and those that all have.
pub fn hints(vertices: &[u32]) -> (u32, u32) {
    let (any, all) = vertices.iter().fold((0, !0), |(any, all), clip| (any | clip, all & clip));
    (any & flags::HINTS, all & flags::HINTS)
}

/// `ScanMinMax`: the box around the points.
pub fn min_max(points: &[Vector3]) -> [Vector3; 2] {
    let first = points.first().copied().unwrap_or_default();
    points.iter().fold([first; 2], |[min, max], &point| [min.at_most(point), max.at_least(point)])
}

/// The middle of the box around some points, which is where `ScanBSphere` puts their sphere.
pub fn center([min, max]: [Vector3; 2]) -> Vector3 {
    (min + max) * 0.5
}

/// `ScanBSphere`: the size of the sphere around the points. C++ measures from the center that it
/// had before in `BSphereDynamic`; this leaves that to the caller.
pub fn radius(points: &[Vector3], center: Vector3) -> f32 {
    points.iter().fold(0.0, |max, point| at_least(max, point.distance2(center))).sqrt()
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub position: Vector3,
    pub normal: Vector3,
    pub flags: u32,
    pub uv: Uv,
}

/// The arrays of a `VertexTable`, all of the same length.
#[derive(Clone, Copy, Default)]
pub struct Vertices<'a> {
    pub positions: &'a [Vector3],
    pub normals: &'a [Vector3],
    pub flags: &'a [u32],
    pub uvs: &'a [Uv],
}

/// Texture coordinates that differ less are the same.
const UV_PRECISION: f32 = 0.005;

impl Vertices<'_> {
    fn is_at(&self, vertex: usize, uv: Uv, flags: u32) -> bool {
        let Some(&own) = self.uvs.get(vertex) else {
            return false;
        };
        let differs = (uv.u - own.u).abs() > UV_PRECISION || (uv.v - own.v).abs() > UV_PRECISION;
        !differs && self.flags.get(vertex) == Some(&flags)
    }

    /// `AddVertex`: the first vertex that is almost the same. With `points`, which has the number
    /// of the point of every vertex, it has to belong to `point`.
    pub fn find(
        &self,
        vertex: &Vertex,
        points: Option<&[i16]>,
        point: i32,
        position_precision: f32,
        normal_precision: f32,
    ) -> Option<usize> {
        let far = position_precision * position_precision;
        let normal_far = normal_precision * normal_precision;
        self.positions.iter().zip(self.normals).enumerate().position(|(i, (position, normal))| {
            // DIVERGENCE: C++ reads past the end if a vertex has no point. It is not the same.
            let has_point = points
                .map_or(true, |points| points.get(i).is_some_and(|&own| i32::from(own) == point));
            let differs = position.distance2(vertex.position) > far
                || normal.distance2(vertex.normal) > normal_far;
            has_point && !differs && self.is_at(i, vertex.uv, vertex.flags)
        })
    }

    /// `AddVertex` with candidates, whose position and normal are known to be right.
    pub fn find_candidate(&self, candidates: &[i32], uv: Uv, flags: u32) -> Option<i32> {
        // DIVERGENCE: a candidate that does not exist reads memory outside in C++. It is skipped.
        candidates.iter().copied().find(|&candidate| {
            usize::try_from(candidate).is_ok_and(|candidate| self.is_at(candidate, uv, flags))
        })
    }

    pub(super) fn get(&self, corner: i16) -> Vertex {
        let corner = i32::from(corner);
        Vertex {
            position: at(self.positions, corner),
            normal: at(self.normals, corner),
            flags: at(self.flags, corner),
            uv: at(self.uvs, corner),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINTS: [Vector3; 3] =
        [Vector3::new(1.0, 2.0, 3.0), Vector3::new(-1.0, 4.0, 3.0), Vector3::new(0.0, 3.0, 7.0)];

    #[test]
    fn bounds() {
        let bounds = min_max(&POINTS);
        assert_eq!(bounds, [Vector3::new(-1.0, 2.0, 3.0), Vector3::new(1.0, 4.0, 7.0)]);
        assert_eq!(center(bounds), Vector3::new(0.0, 3.0, 5.0));
        assert_eq!(radius(&POINTS, center(bounds)), 6.0_f32.sqrt());
        assert_eq!((min_max(&[]), radius(&[], POINTS[0])), ([Vector3::ZERO; 2], 0.0));
    }

    #[test]
    fn common_flags() {
        assert_eq!(hints(&[0x103f, 0x3100]), (0x3100, 0x1000));
        assert_eq!(hints(&[]), (0, flags::HINTS));
    }

    #[test]
    fn same_vertices() {
        let uvs = [Uv::default(), Uv { u: 0.5, v: 0.0 }, Uv::default()];
        let normals = [Vector3::UP; 3];
        let vertices = Vertices {
            positions: &[POINTS[0]; 3],
            normals: &normals,
            flags: &[1, 1, 2],
            uvs: &uvs,
        };
        let find =
            |vertex: &Vertex, points: Option<&[i16]>| vertices.find(vertex, points, 7, 0.005, 0.05);
        let vertex = Vertex { position: POINTS[0], normal: Vector3::UP, flags: 1, uv: uvs[0] };
        assert_eq!(find(&vertex, None), Some(0));
        assert_eq!(find(&Vertex { uv: Uv { u: 0.503, v: 0.0 }, ..vertex }, None), Some(1));
        assert_eq!(find(&Vertex { flags: 2, ..vertex }, None), Some(2));
        assert_eq!(find(&Vertex { flags: 2, ..vertex }, Some(&[7, 7, 6])), None);
        assert_eq!(find(&Vertex { flags: 2, ..vertex }, Some(&[7])), None);
        assert_eq!(find(&Vertex { position: POINTS[1], ..vertex }, None), None);
        assert_eq!(find(&Vertex { normal: Vector3::ASIDE, ..vertex }, None), None);
        assert_eq!(vertices.find_candidate(&[-1, 9, 2, 0], uvs[0], 1), Some(0));
        assert_eq!(vertices.find_candidate(&[2], uvs[0], 1), None);
    }
}
