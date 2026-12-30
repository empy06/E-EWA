//! Decoding to RGBA8888: `DecodePAABuffer` and `DecodePAAFileMip`.

use poseidon_core::{InStream, SeekDir};

use super::{dxt, Format, Image};

/// Stored in place of a mipmap's size to say that the real size follows and that palette
/// indices are LZSS-packed instead of run-length packed.
pub(super) const LZW_MARKER: (u16, u16) = (1234, 8765);

const TAGG: u32 = u32::from_be_bytes(*b"TAGG");
const AVGC: u32 = u32::from_be_bytes(*b"AVGC");
const FLAG: u32 = u32::from_be_bytes(*b"FLAG");
const OFFS: u32 = u32::from_be_bytes(*b"OFFS");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Bad tags or palette, or no such mipmap. C++ returns an image of size 0 x 0.
    Header,
    /// The mipmap is there but its data is unusable. C++ returns its size and no pixels.
    Pixels { width: usize, height: usize },
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Header => f.write_str("texture header is damaged or has no such mipmap"),
            Self::Pixels { width, height } => {
                write!(f, "pixels of the {width}x{height} mipmap are damaged")
            }
        }
    }
}

impl std::error::Error for DecodeError {}

/// Decode the first mipmap of a file. `is_paa` is whether it is named `.paa`; see
/// [`is_paa_name`](super::is_paa_name).
pub fn decode(data: &[u8], is_paa: bool) -> Result<Image, DecodeError> {
    decode_mip(data, is_paa, 0)
}

/// Decode mipmap `level`, 0 being the largest.
pub fn decode_mip(data: &[u8], is_paa: bool, level: usize) -> Result<Image, DecodeError> {
    let mut input = InStream::new(data);
    let format = Format::from_magic(get_u16(&mut input)).unwrap_or_else(|| {
        input.seek(-2, SeekDir::Cur);
        if is_paa {
            Format::Argb4444
        } else {
            Format::P8
        }
    });
    let palette = Palette::load(&mut input).ok_or(DecodeError::Header)?;
    let mut mip = Mip::read(&mut input).ok_or(DecodeError::Header)?;
    for _ in 0..level {
        mip = Mip::read(&mut input).ok_or(DecodeError::Header)?;
    }

    // As stored, which for a marked mipmap is not its real size. Only the loaders of palette
    // indices skip the marker; the others take the size that follows for the data size.
    input.seek(mip.start as i32, SeekDir::Beg);
    let stored = (get_u16(&mut input), get_u16(&mut input));
    let marked = stored == LZW_MARKER;
    let rgba = match format {
        Format::P8 if !is_paa => mip.load_indexed(&mut input, &palette, marked),
        Format::Argb8888 if level == 0 => mip.load_argb8888(&mut input),
        Format::Argb8888 if is_paa => mip.load_argb8888_as_1555(&mut input),
        Format::Ai88 | Format::Argb4444 | Format::Argb1555 if is_paa => {
            mip.load_16_bit(&mut input, format)
        }
        Format::Dxt1 | Format::Dxt2 | Format::Dxt3 | Format::Dxt4 | Format::Dxt5 => {
            mip.load_dxt(&mut input, format)
        }
        // The PAC loader knows only palette indices.
        _ => None,
    };
    let Mip { width, height, .. } = mip;
    let rgba = rgba.ok_or(DecodeError::Pixels { width, height })?;
    Ok(Image { width, height, rgba })
}

/// Little-endian value of `N` bytes. A byte past the end reads as `0xff`.
fn get_uint<const N: usize>(input: &mut InStream<'_>) -> u32 {
    (0..N).fold(0, |value, i| value | (u32::from(input.get().unwrap_or(0xff)) << (8 * i)))
}

fn get_u16(input: &mut InStream<'_>) -> u16 {
    get_uint::<2>(input) as u16
}

fn get_u24(input: &mut InStream<'_>) -> usize {
    get_uint::<3>(input) as usize
}

/// 24-bit RGB colours. `PacPalette` also keeps the average colour and alpha flags for the
/// renderer; the decoder has no use for them.
#[derive(Default)]
struct Palette {
    colors: Vec<u32>,
    transparent: Option<usize>,
}

impl Palette {
    /// Read the tags and the palette after them.
    fn load(input: &mut InStream<'_>) -> Option<Self> {
        let mut average = 0;
        let mut tags = 0;
        while get_uint::<4>(input) == TAGG {
            // DIVERGENCE: a negative tag size can lead back to an earlier tag, and C++ then
            // never returns. A tag seen twice means that; there are fewer positions than this.
            tags += 1;
            if tags > input.tell() + input.rest() {
                return None;
            }
            let tag = get_uint::<4>(input);
            let size = get_uint::<4>(input) as i32;
            if input.eof() || input.fail() {
                return None;
            }
            match tag {
                // The stated size of these two is ignored.
                AVGC => average = get_uint::<4>(input),
                FLAG => _ = get_uint::<4>(input),
                // Offsets of the mipmaps, which `PacLevelMem::Init` ignores: it reads the
                // mipmaps in sequence. A size that is not a multiple of 4 is rounded down.
                OFFS => skip_by_reading(input, usize::try_from(size).unwrap_or(0) / 4 * 4),
                _ => input.seek(size, SeekDir::Cur),
            }
        }
        input.seek(-4, SeekDir::Cur);

        let count = get_u16(input);
        if count > 256 {
            return None;
        }
        let mut colors: Vec<u32> = (0..count).map(|_| get_uint::<3>(input)).collect();
        if input.eof() || input.fail() {
            return None;
        }
        // Magenta or cyan marks transparency. Only the last such entry counts.
        let transparent = colors.iter().rposition(|&c| c == 0xff_00ff || c == 0x00_ffff);
        if let Some(index) = transparent {
            colors[index] = average & 0xff_ffff;
        }
        Some(Self { colors, transparent })
    }

    /// Pixels of index `index`, by way of ARGB1555.
    ///
    /// DIVERGENCE: an index outside the palette reads uninitialised memory in C++. Here it is
    /// transparent black.
    fn rgba(&self, index: u8) -> [u8; 4] {
        let index = usize::from(index);
        let Some(&color) = self.colors.get(index) else { return [0; 4] };
        let bits = (color >> 9 & 0x7c00) | (color >> 6 & 0x03e0) | (color >> 3 & 0x001f);
        let opaque = self.transparent != Some(index);
        argb1555_to_rgba(bits as u16 | u16::from(opaque) << 15)
    }
}

/// Same as `n` calls of `get()`.
fn skip_by_reading(input: &mut InStream<'_>, n: usize) {
    if n > input.rest() {
        input.seek(0, SeekDir::End);
        input.get();
    } else if n > 0 {
        input.seek(n as i32, SeekDir::Cur);
    }
}

#[derive(Clone, Copy)]
struct Mip {
    width: usize,
    height: usize,
    /// Position of the header.
    start: usize,
}

impl Mip {
    /// Read the header at the cursor and skip the data, or stay put if the data size is wrong.
    fn read(input: &mut InStream<'_>) -> Option<Self> {
        let start = input.tell();
        let mut size = (get_u16(input), get_u16(input));
        if size == LZW_MARKER {
            size = (get_u16(input), get_u16(input));
        }
        let data_size = get_u24(input);
        let (width, height) = (usize::from(size.0), usize::from(size.1));
        // Also covers the terminator, which is size 0 x 0.
        if !(2..=4096).contains(&width) || !(2..=4096).contains(&height) {
            return None;
        }
        input.seek(data_size as i32, SeekDir::Cur);
        Some(Self { width, height, start })
    }

    const fn pixel_count(&self) -> usize {
        self.width * self.height
    }

    /// 16-bit pixels, always LZSS-packed.
    fn load_16_bit(&self, input: &mut InStream<'_>, format: Format) -> Option<Vec<u8>> {
        get_u24(input);
        let bytes = decode_lzw(input, self.pixel_count() * 2)?;
        let pixels = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]]));
        if format == Format::Argb1555 {
            return Some(pixels.flat_map(argb1555_to_rgba).collect());
        }
        // The engine converts AI88 in place in a buffer whose rows are padded to 4 bytes, but
        // takes the pixels to be contiguous. With an odd width the last rows stay as they are.
        let row_length = self.width.next_multiple_of(2);
        let argb4444 = pixels.enumerate().map(|(i, pixel)| {
            let position = i / self.width * row_length + i % self.width;
            if format == Format::Ai88 && position < self.pixel_count() {
                let intensity = pixel & 0x00f0;
                (pixel & 0xf000) | intensity << 4 | intensity | intensity >> 4
            } else {
                pixel
            }
        });
        Some(argb4444.flat_map(argb4444_to_rgba).collect())
    }

    fn load_indexed(
        &self,
        input: &mut InStream<'_>,
        palette: &Palette,
        lzw: bool,
    ) -> Option<Vec<u8>> {
        if lzw {
            get_uint::<4>(input);
        }
        get_u24(input);
        let count = self.pixel_count();
        let indices = if lzw { decode_lzw(input, count)? } else { decode_runs(input, count)? };
        let colors: Vec<_> = (0..=255).map(|index| palette.rgba(index)).collect();
        Some(indices.iter().flat_map(|&index| colors[usize::from(index)]).collect())
    }

    fn load_argb8888(&self, input: &mut InStream<'_>) -> Option<Vec<u8>> {
        let data_size = get_u24(input);
        let needed = self.pixel_count() * 4;
        if data_size < needed {
            return None;
        }
        // Data that runs past the end of the file is not an error: it all reads as zero.
        let mut rgba = input.take(data_size).map_or(vec![0; needed], |d| d[..needed].to_vec());
        for pixel in rgba.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        Some(rgba)
    }

    /// Smaller ARGB8888 mipmaps take a path that copies the data unconverted and reads the
    /// first half of each row as ARGB1555, so the picture is garbage. Kept as it is.
    ///
    /// DIVERGENCE: that copy also writes past the end of its buffer, which can crash C++. If the
    /// data is too short it reads past the end, and the pixels are then whatever follows on the
    /// heap; here that is an error. Only the unused half of the last row may be missing.
    fn load_argb8888_as_1555(&self, input: &mut InStream<'_>) -> Option<Vec<u8>> {
        let data_size = get_u24(input);
        let used = self.pixel_count() * 4 - self.width * 2;
        let rows = input.take(data_size)?.get(..used)?.chunks(self.width * 4);
        let pixels = rows.flat_map(|row| row[..self.width * 2].chunks_exact(2));
        Some(pixels.flat_map(|p| argb1555_to_rgba(u16::from_le_bytes([p[0], p[1]]))).collect())
    }

    fn load_dxt(&self, input: &mut InStream<'_>, format: Format) -> Option<Vec<u8>> {
        let data_size = get_u24(input);
        let blocks = self.width.div_ceil(4) * self.height.div_ceil(4);
        let needed = blocks * dxt::block_size(format);
        if data_size < needed {
            return None;
        }
        // As for ARGB8888.
        let zeros;
        let data = if let Some(data) = input.take(data_size) {
            data
        } else {
            zeros = vec![0; needed];
            &zeros
        };
        Some(dxt::decompress(data, self.width, self.height, format))
    }
}

/// `DecodeLZW` of `Pactext.cpp`: the LZSS of `poseidon_core::lzss`, except that the checksum
/// adds up *signed* bytes. The two agree only on data without bytes above 127.
///
/// DIVERGENCE: a match that refers to the last 18 bytes of the window before they are written
/// copies uninitialised memory in C++ and zeros here.
fn decode_lzw(input: &mut InStream<'_>, len: usize) -> Option<Vec<u8>> {
    const N: usize = 4096;
    const F: usize = 18;
    const THRESHOLD: usize = 2;

    let mut window = [0u8; N];
    window[..N - F].fill(b' ');
    let mut r = N - F;
    let mut flags = 0u32;
    let mut sum = 0i32;
    // Two input bytes give at most 18 output bytes.
    let mut out = Vec::with_capacity(len.min(input.rest().saturating_mul(9)));
    while out.len() < len {
        flags >>= 1;
        if flags & 0x100 == 0 {
            flags = u32::from(input.get()?) | 0xff00;
        }
        let (literal, distance, count) = if flags & 1 != 0 {
            (Some(input.get()?), 0, 1)
        } else {
            let (lo, hi) = (usize::from(input.get()?), usize::from(input.get()?));
            (None, lo | (hi & 0xf0) << 4, (hi & 0x0f) + THRESHOLD + 1)
        };
        for _ in 0..count.min(len - out.len()) {
            let byte = literal.unwrap_or(window[(r + N - distance) % N]);
            sum = sum.wrapping_add(i32::from(byte as i8));
            out.push(byte);
            window[r] = byte;
            r = (r + 1) % N;
        }
    }
    (i32::from_le_bytes(input.take_array()?) == sum).then_some(out)
}

/// Run-length packed bytes: a count byte, whose top bit says whether one value is repeated or
/// that many values follow.
///
/// DIVERGENCE: C++ writes a last run that is too long past the end of its buffer. Here the
/// excess is dropped.
fn decode_runs(input: &mut InStream<'_>, len: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(len.min(input.rest().saturating_mul(64)));
    while out.len() < len {
        let code = input.get()?;
        let count = usize::from(code & 0x7f) + 1;
        if code & 0x80 != 0 {
            let value = input.get()?;
            out.resize(out.len() + count, value);
        } else {
            out.extend_from_slice(input.take(count)?);
        }
    }
    out.truncate(len);
    Some(out)
}

fn argb1555_to_rgba(p: u16) -> [u8; 4] {
    let expand = |c: u16| ((c & 0x1f) << 3 | (c & 0x1f) >> 2) as u8;
    [expand(p >> 10), expand(p >> 5), expand(p), if p & 0x8000 != 0 { 255 } else { 0 }]
}

fn argb4444_to_rgba(p: u16) -> [u8; 4] {
    [p >> 8, p >> 4, p, p >> 12].map(|c| (c & 0xf) as u8 * 0x11)
}
