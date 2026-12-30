//! Strings and numbers as text.

use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

use poseidon_core::text::{display, until_nul};

/// `RString`: bytes in a legacy code page that never contain a NUL. Cloning is cheap.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Text(Arc<[u8]>);

impl Text {
    /// Ends at the first NUL.
    pub fn new(bytes: &[u8]) -> Self {
        Self(until_nul(bytes).into())
    }
}

impl Default for Text {
    fn default() -> Self {
        Self::new(b"")
    }
}

impl Deref for Text {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", display(self))
    }
}

impl From<&[u8]> for Text {
    fn from(bytes: &[u8]) -> Self {
        Self::new(bytes)
    }
}

impl From<Vec<u8>> for Text {
    fn from(bytes: Vec<u8>) -> Self {
        Self::new(&bytes)
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self::new(text.as_bytes())
    }
}

/// `isspace` in the C locale.
pub(crate) const fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t'..=b'\r')
}

/// `isalphaext`
pub(crate) const fn starts_name(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

/// `isalnumext`
pub(crate) const fn in_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

pub(crate) fn skip_space(text: &[u8]) -> &[u8] {
    let start = text.iter().take_while(|&&c| is_space(c)).count();
    &text[start..]
}

/// The identifier that `text` starts with, possibly empty. It may start with a digit.
pub(crate) fn name_at(text: &[u8]) -> &[u8] {
    &text[..text.iter().take_while(|&&c| in_name(c)).count()]
}

/// `strtod` for text that does not start with a sign, white space or a letter: the value and
/// how many bytes were used, 0 if there is no number.
///
/// The number functions here are the same as in `Formats::paramfile::number`, which are private.
pub(crate) fn parse_number(text: &[u8]) -> (f64, usize) {
    parse_hex(text).unwrap_or_else(|| parse_decimal(text))
}

fn parse_decimal(text: &[u8]) -> (f64, usize) {
    let run = |from: usize| {
        text.get(from..).map_or(0, |t| t.iter().take_while(|c| c.is_ascii_digit()).count())
    };
    let whole = run(0);
    let mut end = whole;
    if text.get(end) == Some(&b'.') {
        let fraction = run(end + 1);
        if whole + fraction > 0 {
            end += 1 + fraction;
        }
    }
    if end == 0 {
        return (0.0, 0);
    }
    if let Some(b'e' | b'E') = text.get(end) {
        let sign = usize::from(matches!(text.get(end + 1), Some(b'+' | b'-')));
        let exponent = run(end + 1 + sign);
        if exponent > 0 {
            end += 1 + sign + exponent;
        }
    }
    let number = std::str::from_utf8(&text[..end]).ok().and_then(|text| text.parse().ok());
    (number.expect("only digits, a point and an exponent"), end)
}

/// A hexadecimal float such as `0X1.8p3`.
fn parse_hex(text: &[u8]) -> Option<(f64, usize)> {
    let digit = |at: usize| text.get(at).and_then(|&c| char::from(c).to_digit(16));
    let point = usize::from(text.get(2) == Some(&b'.'));
    if !matches!(text, [b'0', b'x' | b'X', ..]) || digit(2 + point).is_none() {
        return None;
    }
    let mut mantissa = 0u64;
    let mut lost = false; // a non-zero digit that no longer fits
    let mut exponent = 0i64;
    let mut fraction = false;
    let mut end = 2;
    loop {
        if let Some(digit) = digit(end) {
            if mantissa >> 60 == 0 {
                mantissa = mantissa << 4 | u64::from(digit);
                exponent -= i64::from(fraction) * 4;
            } else {
                lost |= digit != 0;
                exponent += i64::from(!fraction) * 4;
            }
        } else if text.get(end) == Some(&b'.') && !fraction {
            fraction = true;
        } else {
            break;
        }
        end += 1;
    }
    if let Some(b'p' | b'P') = text.get(end) {
        let sign = usize::from(matches!(text.get(end + 1), Some(b'+' | b'-')));
        let digits = text.get(end + 1 + sign..).unwrap_or_default();
        let count = digits.iter().take_while(|c| c.is_ascii_digit()).count();
        if count > 0 {
            let power = digits[..count].iter().fold(0i64, |power, c| {
                power.saturating_mul(10).saturating_add(i64::from(c - b'0'))
            });
            let negative = text[end + 1] == b'-';
            exponent = exponent.saturating_add(if negative { -power } else { power });
            end += 1 + sign + count;
        }
    }
    Some((scale(mantissa, lost, exponent), end))
}

/// `mantissa * 2^exponent`, rounded to nearest even. `lost`: the true value is slightly larger.
fn scale(mantissa: u64, lost: bool, exponent: i64) -> f64 {
    if mantissa == 0 {
        return 0.0;
    }
    let shift = mantissa.leading_zeros();
    let mantissa = mantissa << shift;
    // The value is now 1.xxx * 2^top.
    let top = exponent.saturating_sub(i64::from(shift)).saturating_add(63);
    if top > 1023 {
        return f64::INFINITY;
    }
    // Subnormal numbers have fewer than 53 bits.
    let bits = if top >= -1022 { 53 } else { top + 1075 };
    if bits < 0 {
        return 0.0;
    }
    let drop = 64 - bits as u32;
    let wide = u128::from(mantissa) << 1 | u128::from(lost);
    let kept = (wide >> (drop + 1)) as u64;
    let rest = wide & ((1 << (drop + 1)) - 1);
    let half = 1 << drop;
    let rounded = kept + u64::from(rest > half || rest == half && kept & 1 == 1);
    // A carry out of the mantissa moves into the exponent, up to infinity.
    f64::from_bits((((top + 1022).max(0) as u64) << 52) + rounded)
}

/// `printf("%g")`
pub(crate) fn format_number(value: f32) -> String {
    const PRECISION: i32 = 6;
    if !value.is_finite() {
        let sign = if value.is_sign_negative() { "-" } else { "" };
        return format!("{sign}{}", if value.is_nan() { "nan" } else { "inf" });
    }
    let value = f64::from(value);
    let scientific = format!("{value:.*e}", PRECISION as usize - 1);
    let (digits, exponent) = scientific.split_once('e').expect("LowerExp writes an exponent");
    let exponent: i32 = exponent.parse().expect("LowerExp writes a decimal exponent");
    let trim = |text: &str| -> String {
        if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').into()
        } else {
            text.into()
        }
    };
    if (-4..PRECISION).contains(&exponent) {
        trim(&format!("{value:.*}", (PRECISION - 1 - exponent) as usize))
    } else {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", trim(digits), exponent.abs())
    }
}

/// `toInt`: round to nearest even and saturate.
pub fn to_int(value: f32) -> i32 {
    // DIVERGENCE: converting NaN is undefined in C++. x86 gives the smallest int; so does this.
    if value.is_nan() {
        i32::MIN
    } else {
        value.round_ties_even() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        for (text, want) in [
            ("1.5x", (1.5, 3)),
            ("5.", (5.0, 2)),
            (".5", (0.5, 2)),
            (".", (0.0, 0)),
            ("", (0.0, 0)),
            ("1e3", (1000.0, 3)),
            ("1e", (1.0, 1)),
            ("1e+", (1.0, 1)),
            ("1e999", (f64::INFINITY, 5)),
            ("0X10", (16.0, 4)),
            ("0X", (0.0, 1)),
            ("0X.8p1", (1.0, 6)),
            ("0X1p-1074", (f64::from_bits(1), 9)),
            ("0X1p-", (1.0, 3)),
            ("0X1.fffffffffffff8p1023", (f64::INFINITY, 23)),
        ] {
            assert_eq!(parse_number(text.as_bytes()), want, "{text}");
        }
    }

    #[test]
    fn numbers_as_text() {
        for (value, want) in [
            (0.0f32, "0"),
            (-0.0, "-0"),
            (0.007_812_5, "0.0078125"),
            (1e-5, "1e-05"),
            (0.0001, "0.0001"),
            (999_999.5, "1e+06"),
            (123_456.7, "123457"),
            (f32::NEG_INFINITY, "-inf"),
            (f32::NAN, "nan"),
        ] {
            assert_eq!(format_number(value), want);
        }
    }

    #[test]
    fn rounding() {
        for (value, want) in [
            (0.5, 0),
            (1.5, 2),
            (-2.5, -2),
            (3e9, i32::MAX),
            (-3e9, i32::MIN),
            (f32::NAN, i32::MIN),
        ] {
            assert_eq!(to_int(value), want);
        }
    }

    #[test]
    fn text_ends_at_a_nul() {
        assert_eq!(*Text::new(b"ab\0cd"), *b"ab");
    }
}
