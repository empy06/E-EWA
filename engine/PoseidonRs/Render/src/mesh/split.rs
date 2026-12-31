//! Cuts polygons of a `Shape` in two: `Split` with a matrix and `SplitUV`.

use poseidon_core::math::{Matrix4, Plane, Vector3};

use super::clip::{intersect, mix};
use super::{add, at_least_3, cut_polygon, flags, Side, Uv, Vertices};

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

/// `Split`: `plane` is in the world, and `to_world` is the matrix of the shape.
pub fn split(corners: &[i16], vertices: Vertices, to_world: &Matrix4, plane: &Plane) -> Parts {
    let position = |corner| to_world.transform(vertices.get(corner).position);
    split_by(
        corners,
        vertices,
        |corner| plane.distance(position(corner)) < 0.0,
        |from, to| intersect(position(from), position(to), plane),
    )
}

/// `SplitUV`: cuts at the line `a * u + b * v + c = 0` of the texture.
pub fn split_uv(corners: &[i16], vertices: Vertices, [a, b, c]: [f32; 3]) -> Parts {
    let side = |uv: Uv| a * uv.u + b * uv.v + c;
    split_by(
        corners,
        vertices,
        |corner| side(vertices.get(corner).uv) < 0.0,
        |from, to| {
            let (from, to) = (vertices.get(from).uv, vertices.get(to).uv);
            (from.u * a + from.v * b + c) / ((from.u - to.u) * a + (from.v - to.v) * b)
        },
    )
}

fn split_by(
    corners: &[i16],
    vertices: Vertices,
    is_outside: impl Fn(i16) -> bool,
    intersect: impl Fn(i16, i16) -> f32,
) -> Parts {
    // DIVERGENCE: C++ reads memory outside of the shape for a negative corner. Here it is the first
    // vertex, so that it does not count as a cut.
    let corners: Vec<_> = corners.iter().map(|&corner| corner.max(0)).collect();
    let (mut inside, mut outside, mut cuts) = (Vec::new(), Vec::new(), Vec::new());
    cut_polygon(
        &corners,
        is_outside,
        |from, to| {
            cuts.push(cut(vertices, from, to, intersect(from, to)));
            i16::try_from(cuts.len()).map_or(i16::MIN, |number| -number)
        },
        |side, corner| {
            if !matches!(side, Side::Inside) {
                add(&mut outside, corner);
            }
            if !matches!(side, Side::Outside) {
                add(&mut inside, corner);
            }
        },
    );
    Parts { inside: at_least_3(inside), outside: at_least_3(outside), cuts }
}

/// `Interpolate`.
fn cut(vertices: Vertices, from: i16, to: i16, t: f32) -> Cut {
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
