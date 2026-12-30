//! `QOStream` (`engine/Poseidon/IO/Streams/QStream.hpp`): a growable output buffer with a cursor.

use crate::stream::SeekDir;

#[derive(Clone, Debug, Default)]
pub struct OutStream {
    buf: Vec<u8>,
    pos: usize,
}

impl OutStream {
    pub const fn new() -> Self {
        Self { buf: Vec::new(), pos: 0 }
    }

    pub fn put(&mut self, byte: u8) {
        self.write(&[byte]);
    }

    /// Write at the cursor, overwriting existing bytes and growing as needed.
    pub fn write(&mut self, bytes: &[u8]) {
        let end = self.pos + bytes.len();
        if self.buf.len() < end {
            self.buf.resize(end, 0);
        }
        self.buf[self.pos..end].copy_from_slice(bytes);
        self.pos = end;
    }

    pub fn write_i32(&mut self, value: i32) {
        self.write(&value.to_le_bytes());
    }

    /// Write `text` followed by a NUL.
    pub fn write_cstr(&mut self, text: &[u8]) {
        self.write(text);
        self.put(0);
    }

    /// Move the cursor. Out-of-range targets are ignored.
    pub fn seek(&mut self, offset: i32, dir: SeekDir) {
        let base = match dir {
            SeekDir::Beg => 0,
            SeekDir::Cur => self.pos,
            SeekDir::End => self.buf.len(),
        };
        if let Ok(pos) = usize::try_from(base as i64 + i64::from(offset)) {
            if pos <= self.buf.len() {
                self.pos = pos;
            }
        }
    }

    pub const fn tell(&self) -> usize {
        self.pos
    }

    /// Everything written so far, regardless of the cursor.
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn rewind(&mut self) {
        self.buf.clear();
        self.pos = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overwrite_after_seek_keeps_the_tail() {
        let mut out = OutStream::new();
        out.write(b"0123456789");
        out.seek(2, SeekDir::Beg);
        out.write(b"ab");
        assert_eq!(out.as_bytes(), b"01ab456789");
        assert_eq!(out.tell(), 4);
        out.seek(11, SeekDir::Beg);
        assert_eq!(out.tell(), 4, "out-of-range seek is ignored");
        out.seek(-1, SeekDir::End);
        out.write(b"XY");
        assert_eq!(out.as_bytes(), b"01ab45678XY");
    }
}
