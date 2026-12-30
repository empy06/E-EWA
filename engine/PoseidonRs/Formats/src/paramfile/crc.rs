//! `CRCCalculator` (`Foundation/Algorithms/Crc.{hpp,cpp}`): CRC-32 with the usual polynomial,
//! but most significant bit first, so it does not match zlib's.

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

#[derive(Clone, Copy, Debug)]
pub struct Crc32(u32);

impl Default for Crc32 {
    fn default() -> Self {
        Self::new()
    }
}

impl Crc32 {
    pub const fn new() -> Self {
        Self(!0)
    }

    /// DIVERGENCE: the C++ overload for a single `char` reads outside its table for bytes from
    /// 0x80 up. Use this for single bytes too.
    pub fn add(&mut self, data: &[u8]) {
        for &byte in data {
            self.0 = self.0 << 8 ^ TABLE[usize::from((self.0 >> 24) as u8 ^ byte)];
        }
    }

    /// CRC of everything added so far.
    pub const fn result(self) -> u32 {
        !self.0
    }

    /// CRC of one block.
    pub fn of(data: &[u8]) -> u32 {
        let mut crc = Self::new();
        crc.add(data);
        crc.result()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_value() {
        assert_eq!(Crc32::of(b"123456789"), 0xfc89_1918, "CRC-32/BZIP2");
        assert_eq!(Crc32::of(b""), 0);
        let mut parts = Crc32::new();
        parts.add(b"1234");
        parts.add(b"56789");
        assert_eq!(parts.result(), 0xfc89_1918);
    }
}
