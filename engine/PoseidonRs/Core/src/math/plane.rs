use super::{Matrix4, Vector3};

/// The points with `normal * point + d = 0`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plane {
    pub normal: Vector3,
    pub d: f32,
}

impl Plane {
    pub fn through(normal: Vector3, point: Vector3) -> Self {
        Self { normal, d: (-normal).dot(point) }
    }

    /// How far a point is in front of the plane, in lengths of the normal.
    pub fn distance(&self, point: Vector3) -> f32 {
        self.normal.dot(point) + self.d
    }

    /// `Transform`: `inverse` is that of `transform`.
    pub fn transform(&self, transform: &Matrix4, inverse: &Matrix4) -> Self {
        let d = self.d + transform.position.dot(self.normal);
        Self { normal: inverse.rotate(self.normal), d }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances() {
        let point = Vector3::new(1.0, 2.0, 3.0);
        let plane = Plane::through(Vector3::UP, point);
        assert_eq!((plane.distance(point), plane.distance(Vector3::ZERO)), (0.0, -2.0));
        let moved =
            plane.transform(&Matrix4::translation(Vector3::UP), &Matrix4::translation(point));
        assert_eq!(moved, Plane { normal: Vector3::UP, d: -1.0 });
    }
}
