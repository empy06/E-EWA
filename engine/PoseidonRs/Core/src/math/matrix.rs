use std::ops::{Add, Mul, Sub};

use super::{inv_sqrt, Vector3};

/// `Matrix3P`: where the axes x, y and z point to, which are the columns of the matrix.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Matrix3 {
    pub aside: Vector3,
    pub up: Vector3,
    pub direction: Vector3,
}

impl Matrix3 {
    pub const IDENTITY: Self =
        Self { aside: Vector3::ASIDE, up: Vector3::UP, direction: Vector3::FORWARD };

    fn from_rows([x, y, z]: [Vector3; 3]) -> Self {
        Self {
            aside: Vector3::new(x.x, y.x, z.x),
            up: Vector3::new(x.y, y.y, z.y),
            direction: Vector3::new(x.z, y.z, z.z),
        }
    }

    fn rows(&self) -> [Vector3; 3] {
        let Self { aside, up, direction } = Self::from_rows([self.aside, self.up, self.direction]);
        [aside, up, direction]
    }

    fn map(self, f: impl Fn(Vector3) -> Vector3) -> Self {
        Self { aside: f(self.aside), up: f(self.up), direction: f(self.direction) }
    }

    pub fn scaling(x: f32, y: f32, z: f32) -> Self {
        Self {
            aside: Vector3::new(x, 0.0, 0.0),
            up: Vector3::new(0.0, y, 0.0),
            direction: Vector3::new(0.0, 0.0, z),
        }
    }

    pub fn rotation_x(angle: f32) -> Self {
        let (sin, cos) = (angle.sin(), angle.cos());
        Self {
            up: Vector3::new(0.0, cos, sin),
            direction: Vector3::new(0.0, -sin, cos),
            ..Self::IDENTITY
        }
    }

    pub fn rotation_y(angle: f32) -> Self {
        let (sin, cos) = (angle.sin(), angle.cos());
        Self {
            aside: Vector3::new(cos, 0.0, sin),
            direction: Vector3::new(-sin, 0.0, cos),
            ..Self::IDENTITY
        }
    }

    pub fn rotation_z(angle: f32) -> Self {
        let (sin, cos) = (angle.sin(), angle.cos());
        Self {
            aside: Vector3::new(cos, sin, 0.0),
            up: Vector3::new(-sin, cos, 0.0),
            ..Self::IDENTITY
        }
    }

    /// `SetTilda`: multiplying with this is the cross product of `v` with a vector.
    pub fn cross_product(v: Vector3) -> Self {
        Self {
            aside: Vector3::new(0.0, v.z, -v.y),
            up: Vector3::new(-v.z, 0.0, v.x),
            direction: Vector3::new(v.y, -v.x, 0.0),
        }
    }

    /// `SetDirectionAndUp`: a rotation to `direction`. Only the part of `up` across it counts; so
    /// it is with the next three.
    pub fn from_direction_and_up(direction: Vector3, up: Vector3) -> Self {
        let (direction, up) = perpendicular(direction, up);
        Self { aside: up.cross(direction), up, direction }
    }

    /// `SetDirectionAndAside`.
    pub fn from_direction_and_aside(direction: Vector3, aside: Vector3) -> Self {
        let (direction, aside) = perpendicular(direction, aside);
        Self { aside, up: direction.cross(aside), direction }
    }

    /// `SetUpAndAside`.
    pub fn from_up_and_aside(up: Vector3, aside: Vector3) -> Self {
        let (up, aside) = perpendicular(up, aside);
        Self { aside, up, direction: aside.cross(up) }
    }

    /// `SetUpAndDirection`.
    pub fn from_up_and_direction(up: Vector3, direction: Vector3) -> Self {
        let (up, direction) = perpendicular(up, direction);
        Self { aside: up.cross(direction), up, direction }
    }

    /// The square of the scale: the average of the three axes.
    fn square_scale(&self) -> f32 {
        let [x, y, z] = self.rows().map(Vector3::square_size);
        (f64::from(x + y + z) * (1.0 / 3.0)) as f32
    }

    /// `Scale`.
    pub fn scale(&self) -> f32 {
        let square = self.square_scale();
        square * inv_sqrt(square)
    }

    /// `InvScale`: 0 for a matrix that is 0.
    pub fn inv_scale(&self) -> f32 {
        let square = self.square_scale();
        if square <= 0.0 {
            0.0
        } else {
            inv_sqrt(square)
        }
    }

    /// `SetScale`: the same rotation with another scale.
    pub fn with_scale(self, scale: f32) -> Self {
        let inv_scale = self.inv_scale();
        if inv_scale > 0.0 {
            self * (scale * inv_scale)
        } else {
            Self::scaling(scale, scale, scale)
        }
    }

    /// The inverse of a rotation, which is what this gives for every matrix: rows as columns.
    pub fn inverse_rotation(&self) -> Self {
        Self::from_rows([self.aside, self.up, self.direction])
    }

    /// The inverse of a rotation that is scaled along the axes.
    pub fn inverse_scaled(&self) -> Self {
        let [aside, up, direction] = self.rows().map(|row| row * (1.0 / row.square_size()));
        Self { aside, up, direction }
    }

    /// `NormalTransform`: how normals of a surface are transformed if this transforms its points.
    pub fn normal_transform(&self) -> Self {
        Self::from_rows(self.rows().map(|row| row * (1.0 / row.square_size())))
    }

    /// The inverse of any matrix. What has none gives some matrix.
    pub fn inverse_general(&self) -> Self {
        const NONE: f32 = 1e-6;
        let [x, y, z] = self.rows();
        let [xy, xz, yz] = [x.dot(y), x.dot(z), y.dot(z)].map(|product| product.abs() < NONE);
        if xy && xz && yz {
            return self.inverse_scaled();
        }
        // Every step brings a column of `rows` to that of the identity, and `result`, which
        // starts as the identity, to the inverse.
        let mut rows = [x, y, z].map(|row| [row.x, row.y, row.z]);
        let mut result = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for column in 0..3 {
            let (mut largest, mut pivot) = (0.0, column);
            for (row, numbers) in rows.iter().enumerate().skip(column) {
                let size = numbers[column].abs();
                if largest < size {
                    (largest, pivot) = (size, row);
                }
            }
            if largest <= 0.0 {
                continue;
            }
            rows.swap(column, pivot);
            result.swap(column, pivot);
            let factor = 1.0 / rows[column][column];
            rows[column] = rows[column].map(|number| number * factor);
            result[column] = result[column].map(|number| number * factor);
            for row in (0..3).filter(|&row| row != column) {
                let factor = rows[row][column];
                for i in 0..3 {
                    rows[row][i] -= rows[column][i] * factor;
                    result[row][i] -= result[column][i] * factor;
                }
            }
        }
        Self::from_rows(result.map(|[x, y, z]| Vector3::new(x, y, z)))
    }
}

/// The direction of `first` and that of the part of `second` that is perpendicular to it.
fn perpendicular(first: Vector3, second: Vector3) -> (Vector3, Vector3) {
    let first = first.normalized();
    let along = second.dot(first);
    (first, (second - first * along).normalized())
}

impl Mul<Vector3> for Matrix3 {
    type Output = Vector3;

    fn mul(self, v: Vector3) -> Vector3 {
        let Self { aside, up, direction } = self;
        Vector3 {
            x: aside.x * v.x + up.x * v.y + direction.x * v.z,
            y: aside.y * v.x + up.y * v.y + direction.y * v.z,
            z: aside.z * v.x + up.z * v.y + direction.z * v.z,
        }
    }
}

impl Mul for Matrix3 {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        other.map(|axis| self * axis)
    }
}

impl Mul<f32> for Matrix3 {
    type Output = Self;

    fn mul(self, factor: f32) -> Self {
        self.map(|axis| axis * factor)
    }
}

impl Add for Matrix3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            aside: self.aside + other.aside,
            up: self.up + other.up,
            direction: self.direction + other.direction,
        }
    }
}

impl Sub for Matrix3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self {
            aside: self.aside - other.aside,
            up: self.up - other.up,
            direction: self.direction - other.direction,
        }
    }
}

/// `Matrix4P`: a [`Matrix3`] and a position, which is added.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Matrix4 {
    pub orientation: Matrix3,
    pub position: Vector3,
}

impl Matrix4 {
    pub const IDENTITY: Self = Self { orientation: Matrix3::IDENTITY, position: Vector3::ZERO };

    pub fn translation(position: Vector3) -> Self {
        Self { position, ..Self::IDENTITY }
    }

    /// `Rotate`: without the position.
    pub fn rotate(&self, v: Vector3) -> Vector3 {
        self.orientation * v
    }

    /// `FastTransform`, and also `*`.
    pub fn transform(&self, point: Vector3) -> Vector3 {
        // The position is the last number that is added, as in C++.
        self.orientation * point + self.position
    }

    /// `SetScale`.
    pub fn with_scale(self, scale: f32) -> Self {
        Self { orientation: self.orientation.with_scale(scale), ..self }
    }

    pub fn inverse_rotation(&self) -> Self {
        self.inverse_with(self.orientation.inverse_rotation())
    }

    pub fn inverse_scaled(&self) -> Self {
        self.inverse_with(self.orientation.inverse_scaled())
    }

    pub fn inverse_general(&self) -> Self {
        self.inverse_with(self.orientation.inverse_general())
    }

    fn inverse_with(&self, orientation: Matrix3) -> Self {
        Self { orientation, position: orientation * -self.position }
    }

    /// `SetPerspectiveProject`: a point as seen by a camera, if this is its projection, and 1 / z.
    pub fn project(&self, point: Vector3) -> (Vector3, f32) {
        let Matrix3 { aside, up, direction } = self.orientation;
        let rhw = 1.0 / point.z;
        let projected = Vector3 {
            x: direction.x + aside.x * point.x * rhw,
            y: direction.y + up.y * point.y * rhw,
            z: direction.z + self.position.z * rhw,
        };
        (projected, rhw)
    }
}

impl Mul for Matrix4 {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self {
            orientation: self.orientation * other.orientation,
            position: self.transform(other.position),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATRIX: Matrix3 = Matrix3 {
        aside: Vector3::new(1.0, 2.0, 3.0),
        up: Vector3::new(4.0, 5.0, 6.0),
        direction: Vector3::new(7.0, 8.0, 10.0),
    };

    fn close(a: &Matrix3, b: &Matrix3) -> bool {
        let difference = *a - *b;
        difference.rows().iter().all(|row| row.square_size() < 1e-6)
    }

    #[test]
    fn products() {
        assert_eq!(MATRIX * Matrix3::IDENTITY, MATRIX);
        assert_eq!(Matrix3::IDENTITY * MATRIX, MATRIX);
        assert_eq!(MATRIX * Vector3::UP, MATRIX.up);
        assert_eq!(MATRIX + MATRIX, MATRIX * 2.0);
        let v = Vector3::new(3.0, 5.0, 7.0);
        assert_eq!(Matrix3::cross_product(MATRIX.aside) * v, MATRIX.aside.cross(v));
        let moved = Matrix4 { orientation: MATRIX, position: v };
        let both = moved * Matrix4::translation(Vector3::UP);
        assert_eq!(both.transform(v), moved.transform(v + Vector3::UP));
    }

    #[test]
    fn inverses() {
        let rotation = Matrix3::rotation_x(0.5) * Matrix3::rotation_y(1.0);
        let rotation = rotation * Matrix3::rotation_z(2.0);
        assert!(close(&(rotation * rotation.inverse_rotation()), &Matrix3::IDENTITY));
        let scaled = Matrix3::scaling(2.0, 3.0, 4.0) * rotation;
        assert!(close(&(scaled * scaled.inverse_scaled()), &Matrix3::IDENTITY));
        assert!(close(&(MATRIX * MATRIX.inverse_general()), &Matrix3::IDENTITY));
        assert_eq!(scaled.inverse_general(), scaled.inverse_scaled());
        assert!(close(&scaled.normal_transform(), &scaled.inverse_scaled().inverse_rotation()));
        // The largest number of the first column is in the last row, and one row has none.
        let singular = Matrix3 { aside: MATRIX.aside, up: MATRIX.aside, ..Default::default() };
        singular.inverse_general();
        let moved = Matrix4 { orientation: MATRIX, position: Vector3::UP };
        let back = moved.inverse_general().transform(moved.transform(Vector3::ASIDE));
        assert!(back.distance(Vector3::ASIDE) < 1e-4);
    }

    #[test]
    fn directions() {
        let (v, other) = (Vector3::new(0.0, 0.0, 5.0), Vector3::new(0.0, 2.0, 7.0));
        let expected = Matrix3::IDENTITY;
        assert!(close(&Matrix3::from_direction_and_up(v, other), &expected));
        assert!(close(&Matrix3::from_up_and_direction(Vector3::UP, v), &expected));
        assert!(close(&Matrix3::from_direction_and_aside(v, Vector3::ASIDE), &expected));
        assert!(close(&Matrix3::from_up_and_aside(Vector3::UP, Vector3::ASIDE), &expected));
    }

    #[test]
    fn scales() {
        let matrix = Matrix3::scaling(2.0, 2.0, 2.0);
        assert!((matrix.scale() - 2.0).abs() < 1e-5 && (matrix.inv_scale() - 0.5).abs() < 1e-6);
        assert!(close(&matrix.with_scale(3.0), &Matrix3::scaling(3.0, 3.0, 3.0)));
        assert_eq!(Matrix3::default().inv_scale(), 0.0);
        assert_eq!(Matrix3::default().with_scale(3.0), Matrix3::scaling(3.0, 3.0, 3.0));
    }

    #[test]
    fn projection() {
        let matrix = Matrix4 {
            orientation: Matrix3 {
                direction: Vector3::new(320.0, 240.0, 1.0),
                ..Matrix3::scaling(320.0, -240.0, 0.0)
            },
            position: Vector3::new(0.0, 0.0, -1.0),
        };
        let expected = (Vector3::new(480.0, 120.0, 0.5), 0.5);
        assert_eq!(matrix.project(Vector3::new(1.0, 1.0, 2.0)), expected);
    }
}
