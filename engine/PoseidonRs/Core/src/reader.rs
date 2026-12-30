//! `BinaryReader` (`engine/Poseidon/Asset/Formats/BISBinaryStream.hpp`): typed little-endian
//! reads for the binary formats. Errors here correspond to C++ `std::runtime_error`.

use crate::lzss;
use crate::stream::{InStream, SeekDir};

/// Arrays of at least this many bytes are LZSS-compressed on disk.
pub const COMPRESSION_THRESHOLD: usize = 1024;
const MAX_STRING: usize = 1024 * 1024;
const MAX_COMPRESSED_ARRAY: u64 = 256 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// The stream ended, or had already failed.
    UnexpectedEnd,
    StringTooLong,
    InvalidStringLength(i32),
    /// An element count that the remaining input, or the size cap, cannot satisfy.
    ArrayTooLarge(u32),
    Lzss(lzss::LzssError),
    /// Format-specific failure.
    Invalid(String),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnexpectedEnd => f.write_str("unexpected end of data"),
            Self::StringTooLong => f.write_str("string has no terminator within 1 MiB"),
            Self::InvalidStringLength(n) => write!(f, "invalid string length {n}"),
            Self::ArrayTooLarge(n) => write!(f, "array count {n} is too large"),
            Self::Lzss(e) => e.fmt(f),
            Self::Invalid(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ReadError {}

impl From<lzss::LzssError> for ReadError {
    fn from(e: lzss::LzssError) -> Self {
        Self::Lzss(e)
    }
}

pub type Result<T> = std::result::Result<T, ReadError>;

/// A fixed-size little-endian value. Implement it for on-disk structs, reading fields in
/// order and including any C++ padding in `SIZE`.
pub trait Wire: Sized {
    const SIZE: usize;
    /// `bytes` is exactly `SIZE` long.
    fn from_wire(bytes: &[u8]) -> Self;
}

macro_rules! wire_number {
    ($($t:ty),*) => {$(
        impl Wire for $t {
            const SIZE: usize = std::mem::size_of::<$t>();
            fn from_wire(bytes: &[u8]) -> Self {
                let mut raw = [0; std::mem::size_of::<$t>()];
                raw.copy_from_slice(bytes);
                Self::from_le_bytes(raw)
            }
        }
    )*};
}
wire_number!(u8, i8, u16, i16, u32, i32, u64, i64, f32, f64);

/// Any non-zero byte is true.
impl Wire for bool {
    const SIZE: usize = 1;
    fn from_wire(bytes: &[u8]) -> Self {
        bytes[0] != 0
    }
}

impl<T: Wire, const N: usize> Wire for [T; N] {
    const SIZE: usize = T::SIZE * N;
    fn from_wire(bytes: &[u8]) -> Self {
        std::array::from_fn(|i| T::from_wire(&bytes[i * T::SIZE..(i + 1) * T::SIZE]))
    }
}

fn parse_all<T: Wire>(bytes: &[u8]) -> Vec<T> {
    bytes.chunks_exact(T::SIZE).map(T::from_wire).collect()
}

#[derive(Clone, Debug)]
pub struct BinaryReader<'a> {
    stream: InStream<'a>,
}

impl<'a> BinaryReader<'a> {
    pub const fn new(data: &'a [u8]) -> Self {
        Self { stream: InStream::new(data) }
    }

    pub fn stream(&mut self) -> &mut InStream<'a> {
        &mut self.stream
    }

    pub const fn tell(&self) -> usize {
        self.stream.tell()
    }

    pub const fn remaining(&self) -> usize {
        self.stream.rest()
    }

    pub const fn fail(&self) -> bool {
        self.stream.fail()
    }

    /// Absolute seek. A bad target makes the next read fail; it is not an error by itself.
    pub fn seek(&mut self, pos: i32) {
        self.stream.seek(pos, SeekDir::Beg);
    }

    pub fn seek_relative(&mut self, offset: i32) {
        self.stream.seek(offset, SeekDir::Cur);
    }

    /// `n` raw bytes. Fails if this read, or any read since the last seek, ran short.
    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        match self.stream.take(n) {
            Some(bytes) if !self.stream.fail() => Ok(bytes),
            _ => Err(ReadError::UnexpectedEnd),
        }
    }

    pub fn read<T: Wire>(&mut self) -> Result<T> {
        self.bytes(T::SIZE).map(T::from_wire)
    }

    /// NUL-terminated string. Running off the end returns what was read and leaves the
    /// stream failed, so the *next* read reports the error.
    pub fn asciiz(&mut self) -> Result<Vec<u8>> {
        let mut text = Vec::new();
        while let Some(&[byte]) = self.stream.take(1) {
            if self.stream.fail() || byte == 0 {
                break;
            }
            text.push(byte);
            if text.len() > MAX_STRING {
                return Err(ReadError::StringTooLong);
            }
        }
        Ok(text)
    }

    /// `i32` length followed by that many bytes.
    pub fn string(&mut self) -> Result<Vec<u8>> {
        let len: i32 = self.read()?;
        match usize::try_from(len) {
            Ok(n) if n <= MAX_STRING => Ok(self.bytes(n)?.to_vec()),
            _ => Err(ReadError::InvalidStringLength(len)),
        }
    }

    /// `u32` count followed by that many elements.
    pub fn array<T: Wire>(&mut self) -> Result<Vec<T>> {
        let count: u32 = self.read()?;
        let size = u64::from(count) * T::SIZE as u64;
        if size > self.remaining() as u64 {
            return Err(ReadError::ArrayTooLarge(count));
        }
        Ok(parse_all(self.bytes(size as usize)?))
    }

    /// Like [`Self::array`], but LZSS-compressed when the plain size reaches the threshold.
    ///
    /// DIVERGENCE: at exactly 256 MiB, which passes the check, the engine's allocator returns
    /// null and C++ writes to it. Here such an array is read like any other.
    pub fn compressed_array<T: Wire>(&mut self) -> Result<Vec<T>> {
        let count: u32 = self.read()?;
        let size = u64::from(count) * T::SIZE as u64;
        if size > MAX_COMPRESSED_ARRAY {
            return Err(ReadError::ArrayTooLarge(count));
        }
        let size = size as usize;
        if size >= COMPRESSION_THRESHOLD {
            Ok(parse_all(&lzss::decode(&mut self.stream, size)?))
        } else {
            Ok(parse_all(self.bytes(size)?))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OutStream;

    #[test]
    fn numbers_and_strings() {
        let mut r = BinaryReader::new(b"\x01\x02\x00\x00\x80\x3f\x07ab\0\x02\0\0\0xy");
        assert_eq!(r.read::<u16>(), Ok(0x0201));
        assert_eq!(r.read::<f32>(), Ok(1.0));
        assert_eq!(r.read::<bool>(), Ok(true));
        assert_eq!(r.asciiz().unwrap(), b"ab");
        assert_eq!(r.string().unwrap(), b"xy");
        assert_eq!(r.read::<u8>(), Err(ReadError::UnexpectedEnd));
    }

    #[test]
    fn unterminated_string_fails_the_next_read() {
        let mut r = BinaryReader::new(b"abc");
        assert_eq!(r.asciiz().unwrap(), b"abc");
        assert!(r.fail());
        assert!(r.read::<u8>().is_err());
    }

    #[test]
    fn hostile_counts_are_rejected() {
        let mut r = BinaryReader::new(&[0, 0, 0, 0x40, 1, 2]);
        assert_eq!(r.array::<u32>(), Err(ReadError::ArrayTooLarge(0x4000_0000)));
        let mut r = BinaryReader::new(&[0, 0, 0, 0x40, 1, 2]);
        assert_eq!(r.compressed_array::<u32>(), Err(ReadError::ArrayTooLarge(0x4000_0000)));
    }

    #[test]
    fn compressed_array_switches_at_the_threshold() {
        for count in [255u32, 256] {
            let plain: Vec<u8> = (0..count).flat_map(u32::to_le_bytes).collect();
            let mut out = OutStream::new();
            out.write(&count.to_le_bytes());
            if plain.len() >= COMPRESSION_THRESHOLD {
                lzss::encode(&mut out, &plain);
            } else {
                out.write(&plain);
            }
            let mut r = BinaryReader::new(out.as_bytes());
            let got = r.compressed_array::<u32>().unwrap();
            assert_eq!(got, (0..count).collect::<Vec<_>>());
            assert_eq!(r.remaining(), 0);
        }
    }
}
