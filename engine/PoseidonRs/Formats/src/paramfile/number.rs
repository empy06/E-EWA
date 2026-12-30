//! The C library's number parsing and formatting, and the engine's `Scan*` functions on top.
//! They decide whether a config word is an int, a float or text, so every quirk is visible.

/// `strtol(text, &end, 10)` with a 64-bit `long`: the value and how many bytes were used.
///
/// DIVERGENCE: `long` has 32 bits on Windows, so C++ stops at the `i32` limits there and reads
/// 2147483648 as 2147483647. This does what C++ does on Linux, -2147483648, on every system.
fn strtol(text: &[u8]) -> (i64, usize) {
    let (negative, start) = sign(text);
    let digits = text[start..].iter().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return (0, 0);
    }
    let value = text[start..start + digits].iter().fold(0i64, |value, c| {
        let digit = i64::from(c - b'0');
        // Built up on the side of the sign, so that both limits are reached exactly.
        value.saturating_mul(10).saturating_add(if negative { -digit } else { digit })
    });
    (value, start + digits)
}

/// Whether the number after leading white space is negative, and where its digits start.
fn sign(text: &[u8]) -> (bool, usize) {
    let start = text.iter().take_while(|&&c| is_space(c)).count();
    match text.get(start) {
        Some(b'-') => (true, start + 1),
        Some(b'+') => (false, start + 1),
        _ => (false, start),
    }
}

/// `isspace` in the C locale.
pub(super) const fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t'..=b'\r')
}

/// `strtod`: the value and how many bytes were used, 0 if there is no number. Knows decimal
/// and hexadecimal floats, `inf`, `infinity`, `nan` and `nan(...)`.
fn strtod(text: &[u8]) -> (f64, usize) {
    let (negative, start) = sign(text);
    let digits = &text[start..];
    let (value, used) = if starts_with(digits, b"inf") {
        (f64::INFINITY, if starts_with(digits, b"infinity") { 8 } else { 3 })
    } else if starts_with(digits, b"nan") {
        nan(digits)
    } else if let Some(hex) = hex_float(digits) {
        hex
    } else {
        decimal(digits)
    };
    if used == 0 {
        return (0.0, 0);
    }
    (if negative { -value } else { value }, start + used)
}

fn starts_with(text: &[u8], prefix: &[u8]) -> bool {
    text.get(..prefix.len()).is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

fn decimal(text: &[u8]) -> (f64, usize) {
    let run = |from: usize| text[from..].iter().take_while(|c| c.is_ascii_digit()).count();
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
        let exponent = text.get(end + 1 + sign..).map_or(0, |_| run(end + 1 + sign));
        if exponent > 0 {
            end += 1 + sign + exponent;
        }
    }
    let number = std::str::from_utf8(&text[..end]).ok().and_then(|text| text.parse().ok());
    (number.expect("only digits, a point and an exponent"), end)
}

fn hex_float(text: &[u8]) -> Option<(f64, usize)> {
    let digit = |at: usize| text.get(at).and_then(|&c| char::from(c).to_digit(16));
    let point = usize::from(text.get(2) == Some(&b'.'));
    if !starts_with(text, b"0x") || digit(2 + point).is_none() {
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
        // strtol would skip white space here, strtod does not.
        if text.get(end + 1).is_some_and(|&c| !is_space(c)) {
            let (power, used) = strtol(&text[end + 1..]);
            if used > 0 {
                exponent = exponent.saturating_add(power);
                end += 1 + used;
            }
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

/// glibc puts the number in `nan(number)` into the low bits.
fn nan(text: &[u8]) -> (f64, usize) {
    let bare = f64::from_bits(0x7ff8_0000_0000_0000);
    if text.get(3) != Some(&b'(') {
        return (bare, 3);
    }
    let payload = text[4..].iter().take_while(|&&c| c.is_ascii_alphanumeric() || c == b'_').count();
    if text.get(4 + payload) != Some(&b')') {
        return (bare, 3);
    }
    let bits = strtoull(&text[4..4 + payload]).unwrap_or(0) & 0x7_ffff_ffff_ffff;
    (f64::from_bits(bare.to_bits() | bits), payload + 5)
}

/// `strtoull(text, &end, 0)`, only if it uses all of `text`.
fn strtoull(text: &[u8]) -> Option<u64> {
    let (digits, radix) = match text {
        [b'0', b'x' | b'X', digits @ ..] if !digits.is_empty() => (digits, 16),
        [b'0', digits @ ..] => (digits, 8),
        _ => (text, 10),
    };
    digits.iter().try_fold(0u64, |value, &c| {
        let digit = char::from(c).to_digit(radix)?;
        Some(
            value
                .checked_mul(radix.into())
                .and_then(|v| v.checked_add(digit.into()))
                .unwrap_or(u64::MAX),
        )
    })
}

/// `ScanInt`: a decimal int, or as many hex digits as follow `0x`. `None` if it is neither.
pub(super) fn scan_int(text: &[u8]) -> Option<i32> {
    let (value, used) = strtol(text);
    if used > 0 && used == text.len() {
        return Some(value as i32);
    }
    let digits = text.get(2..).filter(|_| starts_with(text, b"0x"))?;
    let digits = digits.iter().map_while(|&c| char::from(c).to_digit(16));
    digits.fold(None, |value, digit| {
        Some(value.unwrap_or(0i32).wrapping_mul(16).wrapping_add(digit as i32))
    })
}

/// `ScanFloat`: a float, or decibels as in `db-10`. Text that merely starts with `db` counts
/// as decibels too: `dbase` is 1.0.
pub(super) fn scan_float(text: &[u8]) -> Option<f32> {
    let (value, used) = strtod(text);
    if used > 0 && used == text.len() {
        return Some(value as f32);
    }
    let level = strtod(text.strip_prefix(b"db")?).0 as f32;
    Some(10f64.powf(f64::from(level * (1.0 / 20.0))) as f32)
}

/// `atof`
pub(super) fn atof(text: &[u8]) -> f64 {
    strtod(text).0
}

/// `IsNumerical`: whether `strtod` can use all of `text`.
pub(super) fn is_number(text: &[u8]) -> bool {
    !text.is_empty() && strtod(text).1 == text.len()
}

/// `toLargeInt`: round to nearest even and saturate.
pub(super) fn to_int(value: f32) -> i32 {
    // DIVERGENCE: converting NaN is undefined in C++. x86 gives the smallest int; so does this.
    if value.is_nan() {
        i32::MIN
    } else {
        value.round_ties_even() as i32
    }
}

fn not_finite(value: f32) -> Option<String> {
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let name = if value.is_nan() { "nan" } else { "inf" };
    (!value.is_finite()).then(|| format!("{sign}{name}"))
}

/// `printf("%f")`
pub(super) fn format_f(value: f32) -> String {
    not_finite(value).unwrap_or_else(|| format!("{:.6}", f64::from(value)))
}

/// `printf("%.<precision>g")`
pub(super) fn format_g(value: f32, precision: usize) -> String {
    if let Some(name) = not_finite(value) {
        return name;
    }
    let value = f64::from(value);
    let scientific = format!("{value:.*e}", precision - 1);
    let (digits, exponent) = scientific.split_once('e').expect("LowerExp writes an exponent");
    let exponent: i32 = exponent.parse().expect("LowerExp writes a decimal exponent");
    let trim = |text: &str| -> String {
        if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').into()
        } else {
            text.into()
        }
    };
    if (-4..precision as i32).contains(&exponent) {
        trim(&format!("{value:.*}", (precision as i32 - 1 - exponent) as usize))
    } else {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", trim(digits), exponent.abs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ints() {
        for (text, want) in [
            ("42", Some(42)),
            ("  -7", Some(-7)),
            ("+5", Some(5)),
            ("5 ", None),
            ("", None),
            ("-", None),
            ("0x1F", Some(31)),
            ("0X1fzz", Some(31)),
            ("0x", None),
            ("0xg", None),
            ("-0x10", None),
            ("0x123456789", Some(0x2345_6789)),
            ("2147483648", Some(i32::MIN)),
            ("9223372036854775807", Some(-1)),
            ("99999999999999999999", Some(-1)),
            ("-99999999999999999999", Some(0)),
            ("1.5", None),
        ] {
            assert_eq!(scan_int(text.as_bytes()), want, "{text:?}");
        }
    }

    #[test]
    fn floats() {
        for (text, want) in [
            ("1.5", Some(1.5)),
            ("5.", Some(5.0)),
            (".5", Some(0.5)),
            (".", None),
            ("1e3", Some(1000.0)),
            ("1e", None),
            ("1e+", None),
            ("1e99999999999999999999", Some(f32::INFINITY)),
            ("-inf", Some(f32::NEG_INFINITY)),
            ("Infinity", Some(f32::INFINITY)),
            ("infinit", None),
            ("-0x10", Some(-16.0)),
            ("0x.8", Some(0.5)),
            ("0x1.8p1", Some(3.0)),
            ("0x1p", None),
            ("0x1p 4", None),
            ("db0", Some(1.0)),
            ("db20", Some(10.0)),
            ("db-20", Some(0.1)),
            ("dbase", Some(1.0)),
            ("DB20", None),
            (" 2.5", Some(2.5)),
            ("2.5 ", None),
            ("abc", None),
        ] {
            assert_eq!(scan_float(text.as_bytes()), want, "{text:?}");
        }
        assert!(scan_float(b"nan").is_some_and(f32::is_nan));
        assert_eq!(strtod(b"nan(0x12)").0.to_bits(), 0x7ff8_0000_0000_0012);
        assert_eq!(strtod(b"nan(1 )").1, 3);
    }

    #[test]
    fn hex_floats_round_to_even_down_to_subnormals() {
        for (text, want) in [
            ("0x1.00000000000008p0", 1.0),
            ("0x1.000000000000080001p0", 1.0 + f64::EPSILON),
            ("0x1.00000000000018p0", 1.0 + 2.0 * f64::EPSILON),
            ("0x1.fffffffffffff8p1023", f64::INFINITY),
            ("0x1p-1074", f64::from_bits(1)),
            ("0x1p-1075", 0.0),
            ("0x1.8p-1075", f64::from_bits(1)),
            ("0x1.8p-1074", f64::from_bits(2)),
            ("0x0.fffffffffffff8p-1022", f64::MIN_POSITIVE),
            ("0x1p-99999999999999999999", 0.0),
            ("0x123456789abcdef012345678p0", 5.63400266768102e27),
        ] {
            assert_eq!(strtod(text.as_bytes()), (want, text.len()), "{text}");
        }
    }

    #[test]
    fn rounding_to_int() {
        for (value, want) in
            [(0.5, 0), (1.5, 2), (2.5, 2), (-2.5, -2), (3e9, i32::MAX), (-3e9, i32::MIN)]
        {
            assert_eq!(to_int(value), want);
        }
    }

    #[test]
    fn printf() {
        for (value, f, g) in [
            (0.0f32, "0.000000", "0"),
            (-0.0, "-0.000000", "-0"),
            (0.007_812_5, "0.007812", "0.0078125"),
            (1e-5, "0.000010", "1e-05"),
            (0.0001, "0.000100", "0.0001"),
            (999_999.5, "999999.500000", "1e+06"),
            (123_456.7, "123456.703125", "123457"),
            (1e10, "10000000000.000000", "1e+10"),
            (2.71825, "2.718250", "2.71825"),
            (f32::NEG_INFINITY, "-inf", "-inf"),
            (f32::NAN, "nan", "nan"),
        ] {
            assert_eq!((format_f(value).as_str(), format_g(value, 6).as_str()), (f, g));
        }
        assert_eq!(format_g(3.162_28e-5, 9), "3.16227997e-05");
    }
}
