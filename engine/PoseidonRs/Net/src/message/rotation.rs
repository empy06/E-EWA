use poseidon_core::math::{round, saturate, Matrix3, Vector3};

use super::Problem;

/// `EncodedMatrix3`: two axes of a rotation, in 10 bytes. Of the third number of each axis only
/// the sign is there.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rotation {
    pub up: [i16; 2],
    pub direction: [i16; 2],
    /// 1 or -1, but anything if it was received.
    pub up_sign: i8,
    pub direction_sign: i8,
}

/// Stands for 1. Not the largest number, so that 0.5 is exact.
const ONE: i32 = 0x4000;

/// How much a number may be out of range before it is worth a word.
const TOLERANCE: f32 = 1e-3;

impl Rotation {
    pub const SIZE: usize = 10;

    pub fn new(matrix: &Matrix3, problems: &mut Vec<Problem>) -> Self {
        let Matrix3 { up, direction, .. } = matrix;
        let mut encode = |v: &Vector3| [encode(v.x, problems), encode(v.y, problems)];
        let sign = |v: &Vector3| if v.z >= 0.0 { 1 } else { -1 };
        Self {
            up: encode(up),
            direction: encode(direction),
            up_sign: sign(up),
            direction_sign: sign(direction),
        }
    }

    pub fn from_bytes(bytes: [u8; Self::SIZE]) -> Self {
        let number = |i| i16::from_le_bytes([bytes[i], bytes[i + 1]]);
        Self {
            up: [number(0), number(2)],
            direction: [number(4), number(6)],
            up_sign: bytes[8] as i8,
            direction_sign: bytes[9] as i8,
        }
    }

    pub fn to_bytes(self) -> [u8; Self::SIZE] {
        let [a, b] = self.up.map(i16::to_le_bytes);
        let [c, d] = self.direction.map(i16::to_le_bytes);
        let (e, f) = (self.up_sign as u8, self.direction_sign as u8);
        [a[0], a[1], b[0], b[1], c[0], c[1], d[0], d[1], e, f]
    }

    pub fn direction_up(self) -> Vector3 {
        decode(self.up, self.up_sign)
    }

    pub fn direction(self) -> Vector3 {
        decode(self.direction, self.direction_sign)
    }

    pub fn matrix(self) -> Matrix3 {
        Matrix3::from_direction_and_up(self.direction(), self.direction_up())
    }
}

fn encode(x: f32, problems: &mut Vec<Problem>) -> i16 {
    if x.is_infinite() {
        problems.push(Problem::NotFinite);
    }
    if x < -1.0 - TOLERANCE {
        problems.push(Problem::TooSmall);
    }
    if x > 1.0 + TOLERANCE {
        problems.push(Problem::TooLarge);
    }
    round(ONE as f32 * saturate(x, -1.0, 1.0)).clamp(-ONE, ONE) as i16
}

fn decode(axis: [i16; 2], sign: i8) -> Vector3 {
    let [x, y] = axis.map(|number| f32::from(number) * (1.0 / ONE as f32));
    let square = 1.0 - x * x - y * y;
    let z = if square >= 0.0 { square.sqrt() } else { 0.0 };
    Vector3::new(x, y, z * f32::from(sign))
}
