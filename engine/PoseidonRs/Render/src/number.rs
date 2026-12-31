//! Comparisons and conversions of numbers that differ from those of the Rust library.

pub(crate) use poseidon_core::math::round;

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

/// `%g`, which is how streams of C++ write a number.
pub(crate) fn format_general(value: f32) -> String {
    const PRECISION: i32 = 6;
    if !value.is_finite() {
        let sign = if value.is_sign_negative() { "-" } else { "" };
        return format!("{sign}{}", if value.is_nan() { "nan" } else { "inf" });
    }
    let value = f64::from(value);
    let scientific = format!("{value:.*e}", PRECISION as usize - 1);
    let (digits, exponent) = scientific.split_once('e').expect("LowerExp writes an exponent");
    let exponent: i32 = exponent.parse().expect("LowerExp writes a decimal exponent");
    let trim = |text: &str| match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text.to_owned(),
    };
    if (-4..PRECISION).contains(&exponent) {
        trim(&format!("{value:.*}", (PRECISION - 1 - exponent) as usize))
    } else {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", trim(digits), exponent.abs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text() {
        let numbers = [0.0, 1.0, 4.0 / 3.0, 123_456.0, 1_234_567.0, 1e-5, 0.0001, f32::INFINITY];
        let expected = ["0", "1", "1.33333", "123456", "1.23457e+06", "1e-05", "0.0001", "inf"];
        assert_eq!(numbers.map(format_general), expected);
    }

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
