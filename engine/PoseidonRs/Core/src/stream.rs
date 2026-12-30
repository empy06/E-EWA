//! `QIStream` (`engine/Poseidon/IO/Streams/QStream.hpp`): a cursor over an in-memory buffer.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeekDir {
    Beg,
    Cur,
    End,
}

/// In-memory input stream with the engine's exact `fail`/`eof` rules:
///
/// * `fail` is sticky. A later read that fits still succeeds and still advances, but
///   `fail()` stays true until a successful `seek`.
/// * A read past the end sets `fail`, copies nothing and does not move the cursor. It sets
///   `eof` only when the stream was already empty.
/// * `get()` at the end sets `eof` but not `fail`; a successful `get()` clears `eof`.
#[derive(Clone, Debug)]
pub struct InStream<'a> {
    buf: &'a [u8],
    pos: usize,
    fail: bool,
    eof: bool,
}

impl<'a> InStream<'a> {
    pub const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0, fail: false, eof: false }
    }

    /// Continue with a C++ stream in any state.
    pub const fn resume(buf: &'a [u8], pos: usize, fail: bool, eof: bool) -> Self {
        assert!(pos <= buf.len());
        Self { buf, pos, fail, eof }
    }

    /// A stream that was never opened: empty and already failed.
    pub const fn closed() -> Self {
        Self { buf: &[], pos: 0, fail: true, eof: false }
    }

    /// Next byte, or `None` at the end of the stream (C++ `EOF`).
    pub fn get(&mut self) -> Option<u8> {
        if let Some(&byte) = self.buf.get(self.pos) {
            self.eof = false;
            self.pos += 1;
            Some(byte)
        } else {
            self.eof = true;
            None
        }
    }

    /// Step back one byte. Does nothing after a `get()` that hit the end.
    pub fn unget(&mut self) {
        if !self.eof {
            self.pos = self.pos.saturating_sub(1);
        }
    }

    /// Take `n` bytes, or `None` (cursor unmoved) if fewer are left.
    ///
    /// `Some` means *this* read worked; `fail()` can still be true from an earlier one.
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let left = self.rest();
        if n > left {
            if left == 0 {
                self.eof = true;
            }
            self.fail = true;
            return None;
        }
        let bytes = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Some(bytes)
    }

    pub fn take_array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N).and_then(|bytes| bytes.try_into().ok())
    }

    /// Fill `dst`; on failure `dst` is left untouched, as in C++.
    pub fn read(&mut self, dst: &mut [u8]) {
        if let Some(bytes) = self.take(dst.len()) {
            dst.copy_from_slice(bytes);
        }
    }

    /// Move the cursor. Out of range sets `fail`; success clears both `fail` and `eof`.
    pub fn seek(&mut self, offset: i32, dir: SeekDir) {
        let base = match dir {
            SeekDir::Beg => 0,
            SeekDir::Cur => self.pos,
            SeekDir::End => self.buf.len(),
        };
        let target = usize::try_from(base as i64 + i64::from(offset));
        match target {
            Ok(pos) if pos <= self.buf.len() => {
                self.pos = pos;
                self.fail = false;
                self.eof = false;
            }
            _ => self.fail = true,
        }
    }

    pub const fn fail(&self) -> bool {
        self.fail
    }

    pub const fn eof(&self) -> bool {
        self.eof
    }

    pub const fn tell(&self) -> usize {
        self.pos
    }

    pub const fn rest(&self) -> usize {
        self.buf.len() - self.pos
    }

    /// The unread part of the buffer.
    pub fn remaining_bytes(&self) -> &'a [u8] {
        &self.buf[self.pos..]
    }

    /// Consume an optional LF after a CR.
    fn finish_eol(&mut self, first: u8) {
        if first == b'\r' && self.get() != Some(b'\n') {
            self.unget();
        }
    }

    /// Skip past the next line end. False if the stream ended first.
    pub fn next_line(&mut self) -> bool {
        while !self.eof {
            if let Some(c @ (b'\r' | b'\n')) = self.get() {
                self.finish_eol(c);
                return true;
            }
        }
        false
    }

    /// Read a line without its terminator into `line`. `buf_len` counts the C terminator, so at
    /// most `buf_len - 1` bytes are kept and the rest of the line is skipped; 0 is unlimited.
    ///
    /// Returns false when the stream ended before a line end. In that case an unlimited or
    /// not-yet-full line ends with a stray `0xFF`: C++ stores `EOF` before noticing it.
    pub fn read_line(&mut self, line: &mut Vec<u8>, buf_len: usize) -> bool {
        line.clear();
        while !self.eof {
            let c = self.get();
            if let Some(c @ (b'\r' | b'\n')) = c {
                self.finish_eol(c);
                return true;
            }
            if buf_len > 0 && line.len() == buf_len - 1 {
                return self.next_line();
            }
            line.push(c.unwrap_or(0xff));
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_stream_is_failed_but_not_eof() {
        let s = InStream::closed();
        assert!(s.fail() && !s.eof());
        assert_eq!((s.tell(), s.rest()), (0, 0));
    }

    #[test]
    fn unget_after_eof_does_not_bring_back_the_last_byte() {
        let mut s = InStream::new(b"ab");
        assert_eq!((s.get(), s.get(), s.get()), (Some(b'a'), Some(b'b'), None));
        s.unget();
        assert_eq!(s.get(), None);
        let mut s = InStream::new(b"ab");
        s.unget();
        assert_eq!(s.get(), Some(b'a'));
        s.unget();
        assert_eq!(s.get(), Some(b'a'));
    }

    #[test]
    fn short_read_sets_eof_only_when_already_empty() {
        let mut s = InStream::new(b"Short");
        assert!(s.take(20).is_none());
        assert!(s.fail() && !s.eof());
        assert_eq!(s.tell(), 0);
        s.take(5);
        assert!(s.fail(), "fail is sticky");
        assert!(s.take(1).is_none());
        assert!(s.eof());
        s.seek(0, SeekDir::Beg);
        assert!(!s.fail() && !s.eof());
    }

    #[test]
    fn seek_range() {
        let mut s = InStream::new(b"0123456789");
        s.seek(5, SeekDir::Beg);
        assert_eq!(s.get(), Some(b'5'));
        s.seek(-2, SeekDir::End);
        assert_eq!(s.get(), Some(b'8'));
        s.seek(-3, SeekDir::Cur);
        assert_eq!(s.tell(), 6);
        s.seek(i32::MAX, SeekDir::Cur);
        assert!(s.fail());
        assert_eq!(s.tell(), 6);
        s.seek(10, SeekDir::Beg);
        assert!(!s.fail());
    }

    #[test]
    fn lines() {
        let mut s = InStream::new(b"one\r\ntwo\rthree\nlong line\nend");
        let mut line = Vec::new();
        for want in [&b"one"[..], b"two", b"three"] {
            assert!(s.read_line(&mut line, 0));
            assert_eq!(line, want);
        }
        assert!(s.read_line(&mut line, 5));
        assert_eq!(line, b"long");
        assert!(!s.read_line(&mut line, 0));
        assert_eq!(line, b"end\xff");
    }
}
