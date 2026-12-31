//! Checksums of parts of files, by which a server checks the files of its players.

/// `CalculateDataCRC`: `size` bytes from `offset`, as far as they are in the file.
pub fn of_part(data: &[u8], offset: i32, size: i32) -> u32 {
    // DIVERGENCE: undefined in C++ if the sum does not fit. There it wraps around; so does this.
    let end = offset.wrapping_add(size);
    let length = i32::try_from(data.len()).unwrap_or(i32::MAX);
    let start = offset.clamp(0, length);
    let end = end.clamp(start, length);
    crc32(&data[start as usize..end as usize])
}

/// `CRCCalculator` (`Foundation/Algorithms/Crc.cpp`): CRC-32 with the most significant bit first.
///
/// `poseidon-formats` has the same, but this crate may not use it.
fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |crc, &byte| crc << 8 ^ TABLE[usize::from((crc >> 24) as u8 ^ byte)])
}

const TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 0x8000_0000 == 0 { c << 1 } else { c << 1 ^ 0x04c1_1db7 };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts() {
        assert_eq!(crc32(b"123456789"), 0xfc89_1918, "CRC-32/BZIP2");
        let data = b"xx123456789yy";
        assert_eq!(of_part(data, 2, 9), 0xfc89_1918);
        assert_eq!(of_part(data, 0, 100), crc32(data));
        assert_eq!(of_part(data, -5, 7), crc32(b"xx"), "the end counts from the given start");
        for (offset, size) in [(0, 0), (13, 5), (99, 5), (5, -3), (i32::MAX, i32::MAX), (-9, 3)] {
            assert_eq!(of_part(data, offset, size), 0, "{offset} {size}");
        }
    }
}
