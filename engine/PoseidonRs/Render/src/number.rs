//! Comparisons and conversions of numbers that differ from those of the Rust library.

/// `std::min`: the first one if they are equal or either is NaN.
pub(crate) fn min(a: f32, b: f32) -> f32 {
    if b < a {
        b
    } else {
        a
    }
}

/// `std::max`: the first one if they are equal or either is NaN.
pub(crate) fn max(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// `static_cast<int>`: cuts off the fraction.
pub(crate) fn truncate(value: f32) -> i32 {
    // DIVERGENCE: converting NaN or a number that does not fit is undefined in C++. x86 gives the
    // smallest int; so does this.
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_and_missing_numbers() {
        assert!(min(0.0, -0.0).is_sign_positive() && max(-0.0, 0.0).is_sign_negative());
        assert_eq!((min(1.0, f32::NAN), max(1.0, f32::NAN)), (1.0, 1.0));
        assert!(min(f32::NAN, 1.0).is_nan() && max(f32::NAN, 1.0).is_nan());
    }

    #[test]
    fn conversion() {
        assert_eq!([1.9, -1.9, -2_147_483_648.0].map(truncate), [1, -1, i32::MIN]);
        assert_eq!([f32::NAN, 3e9, -3e9, f32::INFINITY].map(truncate), [i32::MIN; 4]);
    }
}
