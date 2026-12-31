//! `FltOpts.hpp` and `MathOpt.cpp`.

use std::f32::consts::PI;
use std::sync::OnceLock;

/// `toInt`: to the nearest number, the even one of two. What does not fit becomes the smallest or
/// largest int.
pub fn round(value: f32) -> i32 {
    // DIVERGENCE: converting NaN is undefined in C++. x86 gives the smallest int; so does this.
    if value.is_nan() {
        i32::MIN
    } else {
        value.round_ties_even() as i32
    }
}

/// `toIntFloor`. Not quite the floor: odd whole numbers give one less, because what is halfway
/// goes to the even number.
pub fn round_down(value: f32) -> i32 {
    round(value - 0.5)
}

/// `toIntCeil`. Odd whole numbers give one more.
pub fn round_up(value: f32) -> i32 {
    round(value + 0.5)
}

/// `floatMax`: the second one if they are equal or either is NaN.
pub fn larger(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

/// `floatMin`: the second one if they are equal or either is NaN.
pub fn smaller(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}

/// `saturateMax`: raises `value` to `limit`. NaN stays.
pub fn at_least(value: f32, limit: f32) -> f32 {
    if value < limit {
        limit
    } else {
        value
    }
}

/// `saturateMin`: lowers `value` to `limit`. NaN stays.
pub fn at_most(value: f32, limit: f32) -> f32 {
    if value > limit {
        limit
    } else {
        value
    }
}

/// `saturate`. Unlike `f32::clamp`, this accepts limits in the wrong order.
pub fn saturate(value: f32, min: f32, max: f32) -> f32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// `fastFmod`: what is left of `value` without all whole `n`.
pub fn fast_fmod(value: f32, n: f32) -> f32 {
    let parts = value * (1.0 / n);
    (parts - round_down(parts) as f32) * n
}

/// `AngleDifference`: `a - b` between minus and plus half a turn.
pub fn angle_difference(a: f32, b: f32) -> f32 {
    let difference = a - b;
    if difference.abs() <= PI {
        return difference;
    }
    let mut difference = fast_fmod(difference, 2.0 * PI);
    if difference > PI {
        difference -= 2.0 * PI;
    }
    if difference < -PI {
        difference += 2.0 * PI;
    }
    difference
}

const LOOKUP_BITS: u32 = 12;
const TABLE_SIZE: usize = 2 << LOOKUP_BITS;
/// How far to shift the bits of a number for its index into the table: the last bit of the
/// exponent and the first bits of the mantissa.
const LOOKUP_SHIFT: u32 = 23 - LOOKUP_BITS;
/// The table holds the first 16 bits of the mantissa.
const SEED_SHIFT: u32 = 23 - 16;

/// `InvSqrt`: 1 / √`value`, almost. One step of an approximation that starts from a table. The
/// sign is ignored, and 0 gives a large number.
pub fn inv_sqrt(value: f32) -> f32 {
    static TABLE: OnceLock<Box<[u16; TABLE_SIZE]>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = Box::new([0; TABLE_SIZE]);
        for (seed, index) in table.iter_mut().zip(0..) {
            // Both halves of the table together are the numbers from 0.5 to 2.
            let number = f32::from_bits((126 << 23) | (index << LOOKUP_SHIFT));
            let bits = ((1.0 / f64::from(number.sqrt())) as f32).to_bits();
            *seed = ((bits + (1 << (SEED_SHIFT - 2))) >> SEED_SHIFT) as u16;
        }
        // The number 1, whose mantissa would be 0.
        table[TABLE_SIZE / 2] = u16::MAX;
        table
    });
    let bits = value.to_bits();
    let exponent = (3 * 127 - 1 - ((bits >> 23) & 0xff)) >> 1;
    let seed = table[(bits >> LOOKUP_SHIFT) as usize % TABLE_SIZE];
    let seed = f32::from_bits((exponent << 23) | (u32::from(seed) << SEED_SHIFT));
    ((3.0 - f64::from(seed * seed * value)) * f64::from(seed) * 0.5) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_numbers() {
        assert_eq!([0.5, 1.5, -2.5, 3e9, f32::NAN].map(round), [0, 2, -2, i32::MAX, i32::MIN]);
        assert_eq!([0.0, 0.9, 1.0, 1.1, 2.0, -0.1].map(round_down), [0, 0, 0, 1, 2, -1]);
        assert_eq!([0.0, 0.9, 1.0, 1.1, 2.0, -0.1].map(round_up), [0, 1, 2, 2, 2, 0]);
    }

    #[test]
    fn limits() {
        assert!(larger(0.0, -0.0).is_sign_negative() && smaller(0.0, -0.0).is_sign_negative());
        assert_eq!((larger(f32::NAN, 1.0), smaller(f32::NAN, 1.0)), (1.0, 1.0));
        assert!(at_least(f32::NAN, 1.0).is_nan() && at_most(f32::NAN, 1.0).is_nan());
        assert_eq!([-1.0, 0.5, 2.0].map(|value| saturate(value, 0.0, 1.0)), [0.0, 0.5, 1.0]);
        assert_eq!([0.0, 3.0].map(|value| saturate(value, 2.0, 1.0)), [2.0, 1.0]);
    }

    #[test]
    fn angles() {
        assert_eq!(angle_difference(2.0, 0.5), 1.5);
        assert!((angle_difference(3.0, -3.0) - (6.0 - 2.0 * PI)).abs() < 1e-5);
        assert!((angle_difference(-10.0, 10.0) + 20.0 - 6.0 * PI).abs() < 1e-4);
    }

    #[test]
    fn inverse_square_root() {
        for value in [1e-30_f32, 0.01, 0.25, 0.5, 0.999, 1.0, 1.001, 2.0, 3.0, 4.0, 1e6, 1e30] {
            let exact = 1.0 / value.sqrt();
            assert!((inv_sqrt(value) / exact - 1.0).abs() < 1e-6, "{value}");
        }
        assert!(inv_sqrt(0.0) > 1e18 && inv_sqrt(-4.0) > 0.0);
    }
}
