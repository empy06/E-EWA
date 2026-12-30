/// Size of the step for each 8-bit code, which also carries the sign. This is
/// `32768 ^ (code / 127)`, rounded; C++ computes it at startup.
#[rustfmt::skip]
const STEPS_8: [i32; 128] = [
    0, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 10, 11, 12,
    13, 14, 15, 16, 18, 19, 21, 22, 24, 26, 29, 31, 34, 37, 40, 43, 47, 51, 55, 60, 65, 71, 77, 83,
    90, 98, 106, 115, 125, 136, 148, 160, 174, 189, 205, 222, 241, 262, 284, 308, 334, 363, 394,
    428, 464, 504, 547, 593, 644, 699, 758, 823, 893, 970, 1052, 1142, 1240, 1345, 1460, 1585,
    1720, 1867, 2026, 2199, 2386, 2590, 2811, 3050, 3311, 3593, 3900, 4232, 4593, 4985, 5411,
    5872, 6373, 6917, 7507, 8147, 8842, 9597, 10416, 11304, 12269, 13315, 14451, 15684, 17022,
    18474, 20050, 21761, 23617, 25632, 27819, 30192, 32768,
];

/// Code 15 is not used by the encoder; it decodes like 14.
const STEPS_4: [i32; 16] =
    [-8192, -4096, -2048, -1024, -512, -256, -64, 0, 64, 256, 512, 1024, 2048, 4096, 8192, 8192];

/// Add `step` to the running total and output it, clipped to 16 bits.
///
/// The total itself is not clipped, so after an overshoot it takes equally large steps back
/// before the output moves again.
///
/// DIVERGENCE: 65536 full steps in one direction overflow the total, which is undefined in
/// C++. Here it wraps, as it does in practice.
fn advance(total: &mut i32, step: i32, put: &mut impl FnMut(i16)) {
    *total = total.wrapping_add(step);
    put((*total).clamp(i16::MIN.into(), i16::MAX.into()) as i16);
}

/// `UnpackDelta8`: one sample per byte. Returns the total to continue from.
pub fn unpack_8(src: &[u8], mut total: i32, mut put: impl FnMut(i16)) -> i32 {
    for &code in src {
        let code = code as i8;
        // The table ends at 127, so -128 counts as -127.
        let step = STEPS_8[usize::from(code.unsigned_abs().min(127))];
        advance(&mut total, if code < 0 { -step } else { step }, &mut put);
    }
    total
}

/// `UnpackDelta4`: two samples per byte, high half first.
pub fn unpack_4(src: &[u8], mut total: i32, mut put: impl FnMut(i16)) -> i32 {
    for &pair in src {
        for code in [pair >> 4, pair & 0xf] {
            advance(&mut total, STEPS_4[usize::from(code)], &mut put);
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_table_matches_its_formula() {
        let base = 32768f64.powf(f64::from(1f32 / 127.0));
        for (i, &step) in STEPS_8.iter().enumerate().skip(1) {
            assert_eq!(step, (base.powi(i as i32) as f32).round_ties_even() as i32, "{i}");
        }
    }

    #[test]
    fn out_of_range_codes_are_clamped() {
        let mut samples = Vec::new();
        assert_eq!(unpack_8(&[0x80, 0x80], 0, |s| samples.push(s)), -65536);
        assert_eq!(unpack_4(&[0xff], 0, |s| samples.push(s)), 16384);
        assert_eq!(samples, [-32768, -32768, 8192, 16384]);
    }

    #[test]
    fn clipping_does_not_change_the_running_total() {
        let mut samples = Vec::new();
        unpack_8(&[127, 127, 129, 129], 0, |s| samples.push(s));
        assert_eq!(samples, [32767, 32767, 32767, 0]);
    }
}
