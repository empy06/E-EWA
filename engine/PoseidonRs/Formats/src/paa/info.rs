//! File metadata without decoding: `ReadPAAInfo`.

use super::Format;

/// What a file's headers say. Meaningful only if [`Info::is_valid`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Info {
    /// The first two bytes, whether or not they name a format.
    pub magic: u16,
    /// Size of the first mipmap.
    pub width: u16,
    pub height: u16,
    pub mipmap_count: usize,
    pub palette_colors: u16,
    /// The first mipmap is DXT1 and has a block in the mode with one-bit alpha.
    pub has_transparent_blocks: bool,
}

impl Info {
    pub const fn format(&self) -> Option<Format> {
        Format::from_magic(self.magic)
    }

    /// What `ReadPAAInfo` returns.
    pub const fn is_valid(&self) -> bool {
        self.width > 0 && self.height > 0
    }
}

/// The `std::ifstream` behaviour this reader depends on: a short read keeps the bytes it got
/// and zeros elsewhere, then every later read gives zeros. Seeking past the end is allowed.
struct FileStream<'a> {
    data: &'a [u8],
    pos: u64,
    fail: bool,
}

impl<'a> FileStream<'a> {
    fn take(&mut self, n: usize) -> &'a [u8] {
        if self.fail {
            return &[];
        }
        let rest = usize::try_from(self.pos).ok().and_then(|pos| self.data.get(pos..));
        let rest = rest.unwrap_or_default();
        self.fail = rest.len() < n;
        self.pos += rest.len().min(n) as u64;
        &rest[..rest.len().min(n)]
    }

    fn uint(&mut self, bytes: usize) -> u32 {
        self.take(bytes).iter().rev().fold(0, |value, &byte| value << 8 | u32::from(byte))
    }

    fn u16(&mut self) -> u16 {
        self.uint(2) as u16
    }

    fn skip(&mut self, n: u32) {
        if !self.fail {
            self.pos += u64::from(n);
        }
    }
}

/// Read the headers of a file. Damaged files give whatever could be read.
///
/// This does not agree with [`decode`](super::decode()) on every damaged file, because the
/// engine has two separate parsers.
pub fn read_info(data: &[u8]) -> Info {
    let mut f = FileStream { data, pos: 0, fail: false };
    let mut info = Info { magic: f.u16(), ..Info::default() };
    if info.format().is_none() && !f.fail {
        f.pos = 0;
    }
    while !f.fail {
        let start = f.pos;
        if f.uint(4) != u32::from_be_bytes(*b"TAGG") {
            if !f.fail {
                f.pos = start;
            }
            break;
        }
        f.uint(4);
        let size = f.uint(4);
        f.skip(size);
    }
    info.palette_colors = f.u16();
    f.skip(u32::from(info.palette_colors) * 3);

    while !f.fail {
        let mut size = (f.u16(), f.u16());
        if size == (0, 0) || f.fail {
            break;
        }
        if size == super::decode::LZW_MARKER {
            size = (f.u16(), f.u16());
        }
        info.mipmap_count += 1;
        let data_size = f.uint(3);
        if info.mipmap_count == 1 {
            (info.width, info.height) = size;
            if info.format() == Some(Format::Dxt1) {
                let blocks = f.take(data_size as usize);
                info.has_transparent_blocks = has_transparent_block(blocks, data_size as usize);
                continue;
            }
        }
        f.skip(data_size);
    }
    info
}

/// Missing data counts as zeros, which make a transparent block.
fn has_transparent_block(data: &[u8], full_size: usize) -> bool {
    let byte = |at: usize| data.get(at).copied().unwrap_or(0);
    (0..full_size / 8).map(|block| block * 8).any(|at| {
        u16::from_le_bytes([byte(at), byte(at + 1)])
            <= u16::from_le_bytes([byte(at + 2), byte(at + 3)])
    })
}
