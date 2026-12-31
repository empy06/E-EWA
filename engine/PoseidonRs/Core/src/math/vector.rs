use std::ops::{Add, AddAssign, Mul, Neg, Sub};

use super::{at_least, at_most, inv_sqrt};

/// `Vector3P`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vector3 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);
    pub const ASIDE: Self = Self::new(1.0, 0.0, 0.0);
    pub const UP: Self = Self::new(0.0, 1.0, 0.0);
    pub const FORWARD: Self = Self::new(0.0, 0.0, 1.0);

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    /// Component by component: `Modulate`.
    pub fn modulate(self, other: Self) -> Self {
        Self::new(self.x * other.x, self.y * other.y, self.z * other.z)
    }

    pub fn square_size(self) -> f32 {
        self.dot(self)
    }

    /// The length.
    pub fn size(self) -> f32 {
        size(self.square_size())
    }

    pub fn inv_size(self) -> f32 {
        inv_sqrt(self.square_size())
    }

    /// The square of the length without the height.
    pub fn square_size_xz(self) -> f32 {
        self.x * self.x + self.z * self.z
    }

    pub fn size_xz(self) -> f32 {
        size(self.square_size_xz())
    }

    /// The same direction with the length 1. A vector without length stays as it is.
    pub fn normalized(self) -> Self {
        let square_size = self.square_size();
        if square_size == 0.0 {
            self
        } else {
            self * inv_sqrt(square_size)
        }
    }

    pub fn distance(self, other: Self) -> f32 {
        (self - other).size()
    }

    /// The square of the distance.
    pub fn distance2(self, other: Self) -> f32 {
        (self - other).square_size()
    }

    pub fn cos_angle(self, other: Self) -> f32 {
        self.dot(other) * inv_sqrt(other.square_size() * self.square_size())
    }

    /// `SaturateMin`: the smaller of the components.
    pub fn at_most(self, limit: Self) -> Self {
        self.zip(limit, at_most)
    }

    /// `SaturateMax`: the larger of the components.
    pub fn at_least(self, limit: Self) -> Self {
        self.zip(limit, at_least)
    }

    fn zip(self, other: Self, f: impl Fn(f32, f32) -> f32) -> Self {
        Self::new(f(self.x, other.x), f(self.y, other.y), f(self.z, other.z))
    }
}

fn size(square_size: f32) -> f32 {
    if square_size == 0.0 {
        0.0
    } else {
        square_size * inv_sqrt(square_size)
    }
}

impl Neg for Vector3 {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

impl Add for Vector3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl AddAssign for Vector3 {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sub for Vector3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Mul<f32> for Vector3 {
    type Output = Self;

    fn mul(self, factor: f32) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn products() {
        let (a, b) = (Vector3::new(1.0, 2.0, 3.0), Vector3::new(4.0, 5.0, 6.0));
        assert_eq!((a.dot(b), a.cross(b)), (32.0, Vector3::new(-3.0, 6.0, -3.0)));
        assert_eq!(Vector3::ASIDE.cross(Vector3::UP), Vector3::FORWARD);
        assert_eq!(a.modulate(b), Vector3::new(4.0, 10.0, 18.0));
        assert_eq!((-a + b * 2.0) - a, Vector3::new(6.0, 6.0, 6.0));
    }

    #[test]
    fn lengths() {
        let v = Vector3::new(3.0, 0.0, 4.0);
        assert!((v.size() - 5.0).abs() < 1e-5 && (v.size_xz() - 5.0).abs() < 1e-5);
        assert!((v.normalized().size() - 1.0).abs() < 1e-5);
        assert_eq!((Vector3::ZERO.size(), Vector3::ZERO.normalized()), (0.0, Vector3::ZERO));
        assert_eq!(v.distance2(Vector3::ZERO), 25.0);
        assert!(v.cos_angle(Vector3::UP).abs() < 1e-6);
    }

    #[test]
    fn components() {
        let (a, b) = (Vector3::new(1.0, 5.0, 3.0), Vector3::new(4.0, 2.0, 3.0));
        assert_eq!(a.at_most(b), Vector3::new(1.0, 2.0, 3.0));
        assert_eq!(a.at_least(b), Vector3::new(4.0, 5.0, 3.0));
    }
}
