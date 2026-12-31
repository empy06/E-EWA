//! Cuts polygons of a `Shape` in two: `Split` with a matrix and `SplitUV`.

use poseidon_core::math::{Matrix4, Plane, Vector3};

use super::clip::{intersect, mix};
use super::{add, at, at_least_3, cut_polygon, flags, Side, Uv, Vertices};

/// A new vertex between two others. Whoever adds it to the shape may find that it has such a
/// vertex already.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cut {
    pub from: i32,
    pub to: i32,
    /// 0 at `from` and 1 at `to`.
    pub t: f32,
    pub position: Vector3,
    pub normal: Vector3,
    pub flags: u32,
    pub uv: Uv,
}

/// The two parts of a polygon. Corners that are not negative are vertices of the shape; -1 stands
/// for the first of `cuts`, -2 for the second.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    pub inside: Vec<i16>,
    pub outside: Vec<i16>,
    pub cuts: Vec<Cut>,
}

/// A corner with what decides where a polygon is cut: its place in the world or on the texture.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed<Place> {
    corner: i16,
    place: Place,
    pub outside: bool,
}

/// The corners in the world and whether they are behind `plane`.
pub(crate) fn place_corners<'a>(
    corners: &'a [i16],
    positions: &'a [Vector3],
    to_world: &'a Matrix4,
    plane: &'a Plane,
) -> impl Iterator<Item = Placed<Vector3>> + 'a {
    corners.iter().map(move |&corner| {
        // DIVERGENCE: C++ reads memory outside of the shape for a negative corner. Here it is the
        // first vertex, so that it does not count as a cut.
        let corner = corner.max(0);
        let place = to_world.transform(at(positions, corner.into()));
        Placed { corner, place, outside: plane.distance(place) < 0.0 }
    })
}

/// Cuts a polygon in the world. `add_vertex` returns the corner that stands for a new vertex.
pub(crate) fn split_placed(
    corners: &[Placed<Vector3>],
    plane: &Plane,
    mut add_vertex: impl FnMut(i16, i16, f32) -> i16,
) -> [Vec<i16>; 2] {
    split_by(corners, |from, to| {
        add_vertex(from.corner, to.corner, intersect(from.place, to.place, plane))
    })
}

/// `Split`: `plane` is in the world, and `to_world` is the matrix of the shape.
pub fn split(corners: &[i16], vertices: Vertices, to_world: &Matrix4, plane: &Plane) -> Parts {
    let placed: Vec<_> = place_corners(corners, vertices.positions, to_world, plane).collect();
    collect_cuts(vertices, |cut| split_placed(&placed, plane, cut))
}

/// `SplitUV`: cuts at the line `a * u + b * v + c = 0` of the texture.
pub fn split_uv(corners: &[i16], vertices: Vertices, [a, b, c]: [f32; 3]) -> Parts {
    let place = |&corner: &i16| {
        // As in `place_corners`.
        let corner = corner.max(0);
        let place = vertices.get(corner).uv;
        Placed { corner, place, outside: a * place.u + b * place.v + c < 0.0 }
    };
    let placed: Vec<_> = corners.iter().map(place).collect();
    collect_cuts(vertices, |cut| {
        split_by(
            &placed,
            |Placed { corner, place: from, .. }, Placed { corner: other, place: to, .. }| {
                let t = (from.u * a + from.v * b + c) / ((from.u - to.u) * a + (from.v - to.v) * b);
                cut(corner, other, t)
            },
        )
    })
}

fn collect_cuts(
    vertices: Vertices,
    split: impl FnOnce(&mut dyn FnMut(i16, i16, f32) -> i16) -> [Vec<i16>; 2],
) -> Parts {
    let mut cuts = Vec::new();
    let [inside, outside] = split(&mut |from, to, t| {
        cuts.push(cut(vertices, from, to, t));
        i16::try_from(cuts.len()).map_or(i16::MIN, |number| -number)
    });
    Parts { inside, outside, cuts }
}

fn split_by<Place: Copy>(
    corners: &[Placed<Place>],
    mut cut: impl FnMut(Placed<Place>, Placed<Place>) -> i16,
) -> [Vec<i16>; 2] {
    let part = || Vec::with_capacity(corners.len() + 2);
    let (mut inside, mut outside) = (part(), part());
    cut_polygon(
        corners,
        |corner| corner.outside,
        |from, to| Placed { corner: cut(from, to), ..from },
        |side, Placed { corner, .. }| {
            if !matches!(side, Side::Inside) {
                add(&mut outside, corner);
            }
            if !matches!(side, Side::Outside) {
                add(&mut inside, corner);
            }
        },
    );
    [at_least_3(inside), at_least_3(outside)]
}

/// `Interpolate`.
pub(crate) fn cut(vertices: Vertices, from: i16, to: i16, t: f32) -> Cut {
    let (a, b) = (vertices.get(from), vertices.get(to));
    Cut {
        from: from.into(),
        to: to.into(),
        t,
        position: mix(a.position, b.position, t),
        normal: mix(a.normal, b.normal, t).normalized(),
        flags: a.flags & b.flags & flags::HINTS | flags::VIEW,
        uv: a.uv.mix(b.uv, t),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POSITIONS: [Vector3; 4] = [
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(0.0, 0.0, 1.0),
        Vector3::new(1.0, 0.0, 1.0),
        Vector3::new(1.0, 0.0, 0.0),
    ];
    const UVS: [Uv; 4] = [
        Uv { u: 0.0, v: 0.0 },
        Uv { u: 0.0, v: 1.0 },
        Uv { u: 4.0, v: 1.0 },
        Uv { u: 4.0, v: 0.0 },
    ];
    const VERTICES: Vertices = Vertices {
        positions: &POSITIONS,
        normals: &[Vector3::UP; 4],
        flags: &[0x103, 0x100, 0x100, 0x100],
        uvs: &UVS,
    };

    #[test]
    fn in_the_world() {
        let to_world = Matrix4::translation(Vector3::new(10.0, 0.0, 0.0));
        let plane = Plane { normal: -Vector3::ASIDE, d: 10.25 };
        let Parts { inside, outside, cuts } = split(&[0, 1, 2, 3], VERTICES, &to_world, &plane);
        assert_eq!((inside, outside), (vec![-1, 0, 1, -2], vec![-1, -2, 2, 3]));
        assert_eq!((cuts[0].from, cuts[0].to, cuts[0].t), (0, 3, 0.25));
        assert_eq!(cuts[0].position, Vector3::new(0.25, 0.0, 0.0));
        assert_eq!((cuts[0].flags, cuts[0].uv), (0x13f, Uv { u: 1.0, v: 0.0 }));
    }

    #[test]
    fn on_the_texture() {
        let parts = split_uv(&[0, 1, 2, 3], VERTICES, [-1.0, 0.0, 2.0]);
        assert_eq!(parts.cuts.iter().map(|cut| cut.uv.u).collect::<Vec<_>>(), [2.0, 2.0]);
        let whole = split_uv(&[0, 1, 2, 3], VERTICES, [-1.0, 0.0, 9.0]);
        assert_eq!(whole, Parts { inside: vec![0, 1, 2, 3], ..Default::default() });
        assert_eq!(split_uv(&[0, 1], VERTICES, [-1.0, 0.0, 2.0]), Parts::default());
        // Vertices that do not exist.
        split_uv(&[-5, 1, 99, 2], VERTICES, [-1.0, 0.0, 2.0]);
    }
}
