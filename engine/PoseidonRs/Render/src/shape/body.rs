//! The size of a shape, its mass and the frame of the objects attached to it.

use poseidon_core::math::{at_least, Matrix3, Matrix4, Vector3};

use crate::mesh::at;

/// The square of the distance from the origin to the farthest point, or `max` if that is more.
pub fn largest_distance2(points: &[Vector3], max: f32) -> f32 {
    points.iter().fold(max, |max, point| at_least(max, point.square_size()))
}

/// The first part of `CalculateBoundingSphere`: how to move the origin into the middle of the box.
/// The height stays for what lies on the ground.
pub fn move_to_center([min, max]: [Vector3; 2], is_on_ground: bool) -> Vector3 {
    let center = (min + max) * 0.5;
    if is_on_ground {
        Vector3 { y: 0.0, ..center }
    } else {
        center
    }
}

/// Makes `origin` the origin of the points and returns the same as [`largest_distance2`].
pub fn move_origin(points: &mut [Vector3], origin: Vector3, max: f32) -> f32 {
    points.iter_mut().fold(max, |max, point| {
        *point = *point - origin;
        at_least(max, point.square_size())
    })
}

/// `Reverse`: turns points around, to look the other way.
pub fn turn_around(points: &mut [Vector3]) {
    for point in points {
        (point.x, point.z) = (-point.x, -point.z);
    }
}

/// The box around several boxes, each with a smallest and a largest corner. Without any, or far
/// away, it is upside down or too small.
pub fn box_around(boxes: impl Iterator<Item = [Vector3; 2]>) -> [Vector3; 2] {
    const FAR: Vector3 = Vector3::new(1e10, 1e10, 1e10);
    boxes.fold([FAR, -FAR], |[min, max], [own_min, own_max]| {
        [min.at_most(own_min), max.at_least(own_max)]
    })
}

/// `InternalTransform`: `center` is where the origin of the points was moved from.
pub fn transform_points(points: &mut [Vector3], center: Vector3, transform: &Matrix4) {
    for point in points {
        *point = transform.transform(*point + center);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mass {
    pub mass: f32,
    pub inv_mass: f32,
    pub center: Vector3,
    pub inv_inertia: Matrix3,
}

/// `CalculateMass`. Every mass is at one of the `vertices`, which are numbers of `points`.
pub fn mass(points: &[Vector3], vertices: &[i16], masses: &[f32]) -> Mass {
    // DIVERGENCE: C++ reads past the end of the masses if there are more vertices.
    let points =
        vertices.iter().map(|&vertex| at(points, i32::from(vertex))).zip(masses.iter().copied());
    let (mut total, mut sum) = (0.0_f64, Vector3::ZERO);
    for (point, mass) in points.clone() {
        total += f64::from(mass);
        sum += point * mass;
    }
    let inv_mass = (1.0 / total) as f32;
    let has_mass = total > 0.0;
    let center = if has_mass { sum * inv_mass } else { Vector3::ZERO };
    let inertia = points.fold(Matrix3::default(), |inertia, (point, mass)| {
        let tilda = Matrix3::cross_product(point - center);
        inertia - tilda * tilda * mass
    });
    if has_mass {
        Mass { mass: total as f32, inv_mass, center, inv_inertia: inertia.inverse_general() }
    } else {
        Mass { mass: total as f32, inv_mass: 1.0, center, inv_inertia: Matrix3::IDENTITY }
    }
}

/// Where a proxy is, from its triangle (`Load` and `ScanProxies`): at the corner between the
/// shortest edge, which is its direction, and the second shortest one, which points up.
pub fn proxy_frame([mut p0, mut p1, mut p2]: [Vector3; 3]) -> Matrix4 {
    use std::mem::swap;

    let mut distance01 = p0.distance2(p1);
    let mut distance02 = p0.distance2(p2);
    let mut distance12 = p1.distance2(p2);
    if distance01 > distance02 {
        swap(&mut p1, &mut p2);
        swap(&mut distance01, &mut distance02);
    }
    if distance01 > distance12 {
        swap(&mut p0, &mut p2);
        swap(&mut distance01, &mut distance12);
    }
    if distance02 > distance12 {
        swap(&mut p0, &mut p1);
    }
    Matrix4 { orientation: Matrix3::from_direction_and_up(p1 - p0, p2 - p0), position: p0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINTS: [Vector3; 3] =
        [Vector3::new(1.0, 0.0, 0.0), Vector3::new(0.0, -3.0, 4.0), Vector3::new(1.0, 2.0, 2.0)];

    #[test]
    fn distances() {
        assert_eq!(largest_distance2(&POINTS, 0.0), 25.0);
        assert_eq!(largest_distance2(&POINTS, 30.0), 30.0);
        let mut points = POINTS;
        assert_eq!(move_origin(&mut points, POINTS[1], 0.0), 30.0);
        assert_eq!(points[1], Vector3::ZERO);
    }

    #[test]
    fn boxes() {
        let around = box_around([[POINTS[0], POINTS[2]], [POINTS[1]; 2]].into_iter());
        assert_eq!(around, [Vector3::new(0.0, -3.0, 0.0), Vector3::new(1.0, 2.0, 4.0)]);
        assert_eq!(move_to_center(around, false), Vector3::new(0.5, -0.5, 2.0));
        assert_eq!(move_to_center(around, true), Vector3::new(0.5, 0.0, 2.0));
        assert_eq!(box_around(std::iter::empty())[0].x, 1e10);
    }

    #[test]
    fn transforming() {
        let mut points = [POINTS[0]];
        transform_points(&mut points, Vector3::UP, &Matrix4::translation(Vector3::ASIDE));
        assert_eq!(points, [Vector3::new(2.0, 1.0, 0.0)]);
    }

    #[test]
    fn masses() {
        let points = [Vector3::new(4.0, 0.0, 0.0), Vector3::ZERO];
        let result = mass(&points, &[1, 0], &[1.0, 3.0]);
        assert_eq!((result.mass, result.inv_mass), (4.0, 0.25));
        assert_eq!(result.center, Vector3::new(3.0, 0.0, 0.0));
        let none = mass(&POINTS, &[], &[]);
        assert_eq!((none.mass, none.inv_mass, none.center), (0.0, 1.0, Vector3::ZERO));
        assert_eq!(none.inv_inertia, Matrix3::IDENTITY);
    }

    #[test]
    fn proxies() {
        // The edges at the origin have the lengths 1 and 2.
        let corners = [Vector3::ZERO, Vector3::FORWARD, Vector3::UP * 2.0];
        let expected = proxy_frame(corners);
        assert_eq!(expected.position, Vector3::ZERO);
        assert_eq!(expected.orientation, Matrix3::IDENTITY);
        for [a, b, c] in [[0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
            assert_eq!(proxy_frame([corners[a], corners[b], corners[c]]), expected);
        }
    }
}
