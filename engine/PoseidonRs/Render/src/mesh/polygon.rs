//! `Poly.cpp`, and from `ClipDraw.cpp` what looks at a polygon from above.

use poseidon_core::math::{at_most, larger, round_down, Plane, Vector3};

use super::{at, flags, Uv};

/// The corners of a polygon and the points they refer to.
#[derive(Clone, Copy)]
pub struct Polygon<'a> {
    pub corners: &'a [i16],
    pub points: &'a [Vector3],
}

/// Where a polygon is under a point, and how much higher it gets along both axes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Height {
    pub y: f32,
    pub dx: f32,
    pub dz: f32,
}

impl<'a> Polygon<'a> {
    fn positions(self) -> impl DoubleEndedIterator<Item = Vector3> + Clone + 'a {
        self.corners.iter().map(move |&corner| at(self.points, i32::from(corner)))
    }

    fn first(self) -> Vector3 {
        self.positions().next().unwrap_or_default()
    }

    /// `GetNormal`: not normalized.
    pub fn normal(self) -> Vector3 {
        // DIVERGENCE: with fewer than 3 corners, C++ uses whatever is behind them.
        let mut positions = self.positions();
        let [p0, p1, p2] = std::array::from_fn(|_| positions.next().unwrap_or_default());
        (p2 - p0).cross(p1 - p0)
    }

    /// `CalculateNormal`.
    pub fn plane(self) -> Plane {
        Plane::through(self.normal().normalized(), self.first())
    }

    /// `CalculateD`: moves a plane with this normal to the polygon.
    pub fn plane_distance(self, normal: Vector3) -> f32 {
        Plane::through(normal, self.first()).d
    }

    /// The sum over the triangles of a fan, from their cross products.
    fn sum(self, part: impl Fn(Vector3) -> f32) -> f32 {
        let first = self.first();
        let pairs = self.positions().skip(1).zip(self.positions().skip(2));
        pairs.fold(0.0, |sum, (left, right)| sum + part((left - first).cross(right - first)))
    }

    /// `CalculateArea`: twice the area.
    pub fn double_area(self) -> f32 {
        self.sum(Vector3::size)
    }

    /// `GetArea`.
    pub fn area(self) -> f32 {
        self.double_area() * 0.5
    }

    /// `GetAreaTop`: the area as seen from above. What is seen from below does not count.
    pub fn area_from_top(self) -> f32 {
        self.sum(|normal| larger(normal.y, 0.0)) * 0.5
    }

    /// On which side of the vertical plane through every edge a point is.
    fn sides_from_top(self, position: Vector3) -> impl Iterator<Item = bool> + 'a {
        let before = self.positions().next_back().into_iter().chain(self.positions());
        before.zip(self.positions()).map(move |(last, corner)| {
            let normal = Vector3::new(corner.z - last.z, 0.0, last.x - corner.x);
            normal.dot(position - corner) < 0.0
        })
    }

    /// `InsideFromTop`: whether the polygon, which has to be seen from above, is above or below a
    /// point.
    pub fn is_inside_from_top(self, position: Vector3) -> bool {
        self.corners.len() >= 3 && !self.sides_from_top(position).any(|outside| outside)
    }

    /// `InsideFromTop` with a result: `None` also for a polygon that is almost vertical.
    pub fn height_at(self, normal: Vector3, position: Vector3) -> Option<Height> {
        if !self.is_inside_from_top(position) || f64::from(normal.y.abs()) < 1e-2 {
            return None;
        }
        let inv_y = 1.0 / normal.y;
        let y = normal.dot(self.first()) - normal.x * position.x - normal.z * position.z;
        Some(Height { y: y * inv_y, dx: -normal.x * inv_y, dz: -normal.z * inv_y })
    }

    /// `DistanceFromTop`: the square of the distance without the height; to the next corner, not
    /// the next edge.
    pub fn distance2_from_top(self, position: Vector3) -> f32 {
        if self.corners.len() < 3 {
            return 1e10;
        }
        let outside = self.sides_from_top(position).filter(|&outside| outside).count();
        if outside == 0 || outside == self.corners.len() {
            return 0.0;
        }
        self.positions()
            .fold(1e30, |min, corner| at_most(min, (corner - position).square_size_xz()))
    }
}

/// `CalculateUVArea`: twice the area on the texture.
pub fn double_uv_area(corners: &[Uv]) -> f32 {
    let first = corners.first().copied().unwrap_or_default();
    let pairs = corners.iter().skip(1).zip(corners.iter().skip(2));
    pairs.fold(0.0, |sum, (l, r)| {
        let area = (l.u - first.u) * (r.v - first.v) - (r.u - first.u) * (l.v - first.v);
        sum + area.abs()
    })
}

/// `BackfaceCull`: whether a triangle, as seen from the origin, shows its back.
pub fn is_back_face([p0, p1, p2]: [Vector3; 3]) -> bool {
    p0.dot((p2 - p0).cross(p1 - p0)) < 0.0
}

/// `GetMaterial`, from the flags of the corners. Without corners the largest int.
pub fn material(corners: impl Iterator<Item = u32>) -> i32 {
    let materials = corners.map(|corner| ((corner & flags::USER_MASK) / flags::USER_STEP) as i32);
    materials.min().unwrap_or(i32::MAX)
}

/// `AnimateTexture`: which of `count` pictures to show; `phase` is from 0 to 1. `None` if there is
/// no animation.
pub fn animation_frame(phase: f32, count: i32) -> Option<i32> {
    if count <= 1 {
        return None;
    }
    let frame = round_down(phase * count as f32);
    Some(match frame {
        // DIVERGENCE: a phase far outside is not wrapped enough. C++ then asks the texture for a
        // picture that does not exist; so does this.
        _ if frame < 0 => frame.wrapping_add(count),
        _ if frame >= count => frame - count,
        _ => frame,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of 2 by 2, seen from above, that gets higher along x.
    const POINTS: [Vector3; 4] = [
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(0.0, 0.0, 2.0),
        Vector3::new(2.0, 2.0, 2.0),
        Vector3::new(2.0, 2.0, 0.0),
    ];

    fn polygon(corners: &[i16]) -> Polygon<'_> {
        Polygon { corners, points: &POINTS }
    }

    #[test]
    fn areas() {
        let square = polygon(&[0, 1, 2, 3]);
        assert!((square.area() - 32.0_f32.sqrt()).abs() < 1e-5);
        assert_eq!(polygon(&[3, 2, 1, 0]).area_from_top() + square.area_from_top(), 4.0);
        assert_eq!(polygon(&[0, 1]).area(), 0.0);
        let uvs = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]].map(|[u, v]| Uv { u, v });
        assert_eq!((double_uv_area(&uvs), double_uv_area(&[])), (2.0, 0.0));
    }

    #[test]
    fn planes() {
        let plane = polygon(&[1, 2, 3, 0]).plane();
        assert!(POINTS.iter().all(|&point| plane.distance(point).abs() < 1e-5));
        assert_eq!(polygon(&[1, 2, 3, 0]).plane_distance(plane.normal), plane.d);
        assert_eq!(polygon(&[0, 1]).normal(), Vector3::ZERO);
        // What does not exist counts as the origin.
        assert_eq!(polygon(&[0, -1, 9]).normal(), Vector3::ZERO);
    }

    #[test]
    fn from_above() {
        let square = polygon(&[0, 1, 2, 3]);
        let reverse = polygon(&[3, 2, 1, 0]);
        let point = Vector3::new(0.5, 9.0, 1.0);
        let (inside, square) =
            if square.is_inside_from_top(point) { (square, reverse) } else { (reverse, square) };
        assert!(inside.is_inside_from_top(point) && !square.is_inside_from_top(point));
        let height = inside.height_at(Vector3::new(-1.0, 1.0, 0.0), point);
        assert_eq!(height, Some(Height { y: 0.5, dx: 1.0, dz: 0.0 }));
        assert_eq!(inside.height_at(Vector3::ASIDE, point), None);
        // The other way round, a point inside is outside of all edges.
        assert_eq!(
            (inside.distance2_from_top(point), square.distance2_from_top(point)),
            (0.0, 0.0)
        );
        assert_eq!(inside.distance2_from_top(Vector3::new(3.0, 5.0, 2.0)), 1.0);
        assert_eq!(polygon(&[0, 1]).distance2_from_top(point), 1e10);
    }

    #[test]
    fn faces() {
        let triangle = [Vector3::new(0.0, 0.0, 5.0), Vector3::new(0.0, 1.0, 5.0), POINTS[2]];
        let [a, b, c] = triangle;
        assert_ne!(is_back_face([a, b, c]), is_back_face([a, c, b]));
    }

    #[test]
    fn numbers() {
        assert_eq!(material([0x30_0000, 0x10_ffff].into_iter()), 1);
        assert_eq!(material(std::iter::empty()), i32::MAX);
        assert_eq!(
            [0.0, 0.3, 0.99, 1.2, -0.1].map(|p| animation_frame(p, 4)),
            [Some(0), Some(1), Some(3), Some(0), Some(3)]
        );
        assert_eq!(animation_frame(0.5, 1), None);
    }
}
