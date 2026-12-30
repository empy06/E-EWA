//! `SerializeBinStream` (`engine/Poseidon/IO/Streams/SerializeBin.{hpp,cpp}`): loading and
//! saving of the engine's own binary formats.
//!
//! Unlike [`crate::BinaryReader`], short reads are not reported here: they yield defaults and
//! only show in the stream's `fail()`. C++ uses one class for both directions; in Rust saving
//! is plain [`OutStream`] calls plus [`save_binary`].

use crate::lzss;
use crate::reader::{Wire, COMPRESSION_THRESHOLD};
use crate::stream::{InStream, SeekDir};
use crate::OutStream;

const MAX_STRING: usize = 4095;
const MAX_BINARY_ARRAY: i64 = 256 << 20;

/// `SerializeBinStream::ErrorCode` without `EOK`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SerializeError {
    BadFileType,
    BadVersion,
    FileStructure,
    Generic,
}

impl std::fmt::Display for SerializeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::BadFileType => "wrong file type",
            Self::BadVersion => "unsupported version",
            Self::FileStructure => "damaged file structure",
            Self::Generic => "load failed",
        })
    }
}

impl std::error::Error for SerializeError {}

#[derive(Clone, Debug)]
pub struct BinLoader<'a> {
    pub stream: InStream<'a>,
    error: Option<SerializeError>,
}

impl<'a> BinLoader<'a> {
    pub const fn new(stream: InStream<'a>) -> Self {
        Self { stream, error: None }
    }

    /// The most recent error. Loading carries on after one unless the caller checks.
    pub const fn error(&self) -> Option<SerializeError> {
        self.error
    }

    pub fn set_error(&mut self, error: SerializeError) {
        self.error = Some(error);
    }

    pub fn seek(&mut self, pos: i32) {
        self.stream.seek(pos, SeekDir::Beg);
    }

    /// `operator<<` on a basic type. `None` (C++: variable left unchanged) on a short read.
    pub fn value<T: Wire>(&mut self) -> Option<T> {
        self.stream.take(T::SIZE).map(T::from_wire)
    }

    /// `LoadInt`: 0 on a short read.
    pub fn int(&mut self) -> i32 {
        self.value().unwrap_or(0)
    }

    /// `LoadShort`: 0 on a short read.
    pub fn short(&mut self) -> i16 {
        self.value().unwrap_or(0)
    }

    /// `LoadChar`: -1 at the end of the stream, which does not set `fail()`.
    pub fn char(&mut self) -> i8 {
        self.stream.get().map_or(-1, |byte| byte as i8)
    }

    pub fn version(&mut self, expected: i32) -> bool {
        self.int() == expected
    }

    /// NUL-terminated string. Bytes past 4095 are read but dropped; the end of the stream
    /// also ends the string, without setting `fail()`.
    pub fn string(&mut self) -> Vec<u8> {
        let mut text = Vec::new();
        while let Some(byte @ 1..) = self.stream.get() {
            if text.len() < MAX_STRING {
                text.push(byte);
            }
        }
        text
    }

    /// `LoadCompressed`: `size` bytes, compressed on disk from 1024 bytes up.
    ///
    /// DIVERGENCE: when the data is short or damaged, C++ leaves the destination partly
    /// written or as it was. Here the result is all zeros. Only damaged *compressed* data sets
    /// `error()`.
    pub fn binary(&mut self, size: usize) -> Vec<u8> {
        if size < COMPRESSION_THRESHOLD {
            return self.stream.take(size).map_or_else(|| vec![0; size], <[u8]>::to_vec);
        }
        lzss::decode(&mut self.stream, size).unwrap_or_else(|_| {
            self.set_error(SerializeError::FileStructure);
            vec![0; size]
        })
    }

    /// `TransferBinaryArray`. `None` (C++: array left unchanged) if the count is refused.
    pub fn binary_array<T: Wire>(&mut self) -> Option<Vec<T>> {
        let count = self.int();
        let size = i64::from(count) * T::SIZE as i64;
        if count < 0 || size > MAX_BINARY_ARRAY {
            self.set_error(SerializeError::FileStructure);
            return None;
        }
        Some(self.binary(size as usize).chunks_exact(T::SIZE).map(T::from_wire).collect())
    }

    /// Element count of `TransferArray`, `TransferBasicArray` and `TransferRefArray`. `None`
    /// (C++: array left unchanged) if it is negative or exceeds the bytes left.
    pub fn count(&mut self) -> Option<usize> {
        let count = usize::try_from(self.int()).ok().filter(|&n| n <= self.stream.rest());
        if count.is_none() {
            self.set_error(SerializeError::FileStructure);
        }
        count
    }
}

/// `SaveCompressed`: the counterpart of [`BinLoader::binary`].
pub fn save_binary(out: &mut OutStream, data: &[u8]) {
    if data.len() >= COMPRESSION_THRESHOLD {
        lzss::encode(out, data);
    } else {
        out.write(data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loader(data: &[u8]) -> BinLoader<'_> {
        BinLoader::new(InStream::new(data))
    }

    #[test]
    fn short_reads_give_defaults() {
        let mut f = loader(b"\x01\x02");
        assert_eq!(f.int(), 0);
        assert_eq!(f.short(), 0x0201);
        assert!(f.stream.fail());
        assert_eq!((f.char(), f.error()), (-1, None));
    }

    #[test]
    fn strings_end_at_nul_or_end_of_stream() {
        let mut data = vec![b'x'; 5000];
        data.extend(b"\0ab");
        let mut f = loader(&data);
        assert_eq!(f.string().len(), 4095);
        assert_eq!(f.string(), b"ab");
        assert!(!f.stream.fail());
    }

    #[test]
    fn hostile_counts_are_refused() {
        for count in [-1i32, 0x1000_0000] {
            let data = count.to_le_bytes();
            assert!(loader(&data).count().is_none());
            let mut f = loader(&data);
            assert!(f.binary_array::<u32>().is_none());
            assert_eq!(f.error(), Some(SerializeError::FileStructure));
        }
    }

    #[test]
    fn binary_round_trip_and_damage() {
        for size in [1023usize, 1024] {
            let plain = vec![7u8; size];
            let mut out = OutStream::new();
            save_binary(&mut out, &plain);
            assert_eq!(loader(out.as_bytes()).binary(size), plain);
            let cut = &out.as_bytes()[..out.as_bytes().len() - 1];
            let mut f = loader(cut);
            assert_eq!(f.binary(size), vec![0; size]);
            assert_eq!(f.error().is_some(), size == 1024, "short plain data is not an error");
        }
    }
}
