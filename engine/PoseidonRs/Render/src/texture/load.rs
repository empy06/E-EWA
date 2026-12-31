use poseidon_core::lzss::{decode_to, Checksum};
use poseidon_core::InStream;

use crate::mipmap::compute_layout;

use super::pixel::block_colors;
use super::TextureFormat;

/// The palette of a file, as in its `Header`.
#[derive(Clone, Copy, Debug)]
pub struct Palette<'a> {
    pub colors: &'a [u32],
    pub transparent: Option<usize>,
}

/// How a level is wanted in memory: the rest of `PacLevelMem`.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub format: TextureFormat,
    pub width: usize,
    pub height: usize,
    /// Bytes from one row to the next.
    pub pitch: usize,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// This is not a level but the end of the list of levels.
    NoLevel = 1,
    Damaged = -1,
}

use LoadError::{Damaged, NoLevel};

const LZW_MARKER: (u16, u16) = (1234, 8765);

/// `PacLevelMem::LoadPaa` or `LoadPac` for the level at which `input` is: writes its pixels to
/// `memory`, which has `target.size()` bytes.
///
/// As in C++, what nothing is written to stays as it was, and for a damaged level the pixels before
/// the damage are there: some callers use them.
///
/// DIVERGENCE: what C++ writes past the end of the memory is dropped.
///
/// `input` is not left at the end of the level.
pub fn load(
    input: &mut InStream<'_>,
    is_paa: bool,
    source: TextureFormat,
    palette: Palette,
    target: &Target,
    memory: &mut [u8],
) -> Result<(), LoadError> {
    use TextureFormat::{Ai88, Argb1555, Argb4444, Argb8888, Rgb565, P8};
    match source {
        _ if source.is_dxt() => target.load_dxt(input, source, memory),
        P8 if !is_paa && matches!(target.format, Argb1555 | Rgb565) => {
            target.load_indexed(input, palette, memory)
        }
        Ai88 | Argb1555 | Argb4444 if is_paa => target.load_16_bit(input, source, memory),
        Argb8888 if is_paa => target.load_argb8888(input, memory),
        _ => Err(Damaged),
    }
}

/// Little-endian value of `N` bytes. A byte past the end reads as `0xff`.
fn get<const N: usize>(input: &mut InStream<'_>) -> u32 {
    (0..N).fold(0, |value, i| value | u32::from(input.get().unwrap_or(0xff)) << (8 * i))
}

fn get_size(input: &mut InStream<'_>) -> (u16, u16) {
    (get::<2>(input) as u16, get::<2>(input) as u16)
}

/// The size that is written at the start of a level.
fn read_size(input: &mut InStream<'_>) -> Result<(u16, u16), LoadError> {
    let size = get_size(input);
    if size == (0, 0) {
        Err(NoLevel)
    } else {
        Ok(size)
    }
}

/// The height is not checked.
fn check_width(size: (u16, u16)) -> Result<(), LoadError> {
    if (2..=4096).contains(&size.0) {
        Ok(())
    } else {
        Err(Damaged)
    }
}

/// Writes rows of `length` bytes into memory, one after the other. They can overlap.
struct Rows<'a> {
    memory: &'a mut [u8],
    at: usize,
    /// Bytes left in this row.
    left: usize,
    length: usize,
    pitch: usize,
}

impl<'a> Rows<'a> {
    fn new(memory: &'a mut [u8], length: usize, pitch: usize) -> Self {
        Self { memory, at: 0, left: length, length, pitch }
    }

    /// A row has room for a whole number of these.
    fn put<const N: usize>(&mut self, bytes: [u8; N]) {
        if let Some(place) = self.memory.get_mut(self.at..self.at + N) {
            place.copy_from_slice(&bytes);
        }
        self.at += N;
        self.left -= N;
        if self.left == 0 {
            self.at = self.at + self.pitch - self.length;
            self.left = self.length;
        }
    }
}

/// Copies what fits.
fn copy(memory: &mut [u8], data: &[u8]) {
    let length = memory.len().min(data.len());
    memory[..length].copy_from_slice(&data[..length]);
}

impl Target {
    /// Bytes in memory.
    pub fn size(&self) -> usize {
        if self.format.is_dxt() {
            let side = |size: usize| i32::try_from(size).unwrap_or(0);
            let layout = compute_layout(self.format, side(self.width), side(self.height));
            layout.data_size as usize
        } else {
            self.pitch * self.height
        }
    }

    /// `LoadPacARGB1555` and `LoadPacRGB565`: palette indices.
    fn load_indexed(
        &self,
        input: &mut InStream<'_>,
        palette: Palette,
        memory: &mut [u8],
    ) -> Result<(), LoadError> {
        let mut size = read_size(input)?;
        let is_lzw = size == LZW_MARKER;
        if is_lzw {
            size = get_size(input);
        }
        get::<3>(input);
        check_width(size)?;

        // An index outside the palette is black, as it is in C++ with the settings of our build.
        let mut colors = [[0; 2]; 256];
        for (i, (word, &color)) in colors.iter_mut().zip(palette.colors).enumerate() {
            let [blue, green, red, _] = color.to_le_bytes().map(u16::from);
            let color = if self.format == TextureFormat::Rgb565 {
                red >> 3 << 11 | green >> 2 << 5 | blue >> 3
            } else {
                let opaque = u16::from(palette.transparent != Some(i));
                opaque << 15 | red >> 3 << 10 | green >> 3 << 5 | blue >> 3
            };
            *word = color.to_le_bytes();
        }
        let color = |index: u8| colors[usize::from(index)];
        if is_lzw {
            let mut rows = Rows::new(memory, self.width * 2, self.pitch);
            let put = |index| rows.put(color(index));
            let count = self.width * self.height;
            return decode_to(input, count, Checksum::Signed, put).map_err(|_| Damaged);
        }
        // Run lengths go by the size in the file, which can be another one than expected if the
        // level was found by its offset.
        let [width, height] = [size.0, size.1].map(usize::from);
        let mut rows = Rows::new(memory, width * 2, self.pitch);
        unpack_runs(input, width * height, |index| rows.put(color(index)))
    }

    /// `LoadPaaBin16`. Unlike palette indices, these never have a marker before their size: what
    /// looks like one counts as the size.
    fn load_16_bit(
        &self,
        input: &mut InStream<'_>,
        source: TextureFormat,
        memory: &mut [u8],
    ) -> Result<(), LoadError> {
        check_width(read_size(input)?)?;
        get::<3>(input);
        let count = self.width * self.height;
        if self.format == TextureFormat::Argb8888 {
            // Meant for AI88, but done with every format. The rows are not padded, and there are
            // no pixels if the level is damaged.
            let mut words = Vec::with_capacity(count * 2);
            decode_to(input, count * 2, Checksum::Signed, |byte| words.push(byte))
                .map_err(|_| Damaged)?;
            for (pixel, word) in memory.chunks_exact_mut(4).zip(words.chunks_exact(2)) {
                pixel.copy_from_slice(&[word[0], word[0], word[0], word[1]]);
            }
            return Ok(());
        }
        let mut rows = Rows::new(memory, self.width * 2, self.pitch);
        decode_to(input, count * 2, Checksum::Signed, |byte| rows.put([byte]))
            .map_err(|_| Damaged)?;
        if source == TextureFormat::Ai88 && self.format == TextureFormat::Argb4444 {
            // Takes the rows to be contiguous. If they are padded, the last ones stay as they are.
            for word in memory.chunks_exact_mut(2).take(count) {
                let [grey, alpha] = [word[0] & 0xf0, word[1] & 0xf0];
                word.copy_from_slice(&[grey | grey >> 4, alpha | grey >> 4]);
            }
        }
        Ok(())
    }

    fn load_argb8888(&self, input: &mut InStream<'_>, memory: &mut [u8]) -> Result<(), LoadError> {
        read_size(input)?;
        let data = read_data(input).filter(|_| !input.fail()).ok_or(Damaged)?;
        if self.format == TextureFormat::Argb8888 {
            copy(memory, data);
            return Ok(());
        }
        // No conversion: rows of four bytes per pixel, at the distance of rows in the format that
        // is wanted. DIVERGENCE: C++ reads past the end of data that is too short.
        for (y, row) in data.chunks(self.width * 4).take(self.height).enumerate() {
            copy(memory.get_mut(y * self.pitch..).unwrap_or_default(), row);
        }
        Ok(())
    }

    /// `LoadPaaDXT`. Every format that is not wanted as it is counts as DXT1.
    fn load_dxt(
        &self,
        input: &mut InStream<'_>,
        source: TextureFormat,
        memory: &mut [u8],
    ) -> Result<(), LoadError> {
        let size = read_size(input)?;
        let data = read_data(input);
        check_width(size)?;
        if self.format == source {
            copy(memory, data.filter(|_| !input.fail()).ok_or(Damaged)?);
        } else {
            self.decompress_dxt1(data.unwrap_or_default(), memory);
        }
        Ok(())
    }

    /// `DecompressDXT1`, to ARGB1555. Rows are not padded, and blocks that stick out at the right
    /// write over the start of the next row, before or after its own blocks do.
    ///
    /// DIVERGENCE: C++ takes data that is too short, or not there at all, for loaded, and goes on
    /// with what is in its memory. Here that is 0.
    fn decompress_dxt1(&self, data: &[u8], memory: &mut [u8]) {
        let blocks_wide = self.width.div_ceil(4);
        for i in 0..blocks_wide * self.height.div_ceil(4) {
            let mut block = [0; 8];
            copy(&mut block, data.get(i * 8..).unwrap_or_default());
            let corner = i / blocks_wide * 4 * self.width + i % blocks_wide * 4;
            let word = |at: usize| u16::from_le_bytes([block[at], block[at + 1]]);
            let (colors, has_hole) = block_colors(word(0), word(2));
            let mut colors = colors.map(|c| 0x8000 | c & 0x1f | c >> 1 & 0x7fe0);
            if has_hole {
                colors[3] &= 0x7fff;
            }
            for y in 0..4 {
                let start = (corner + y * self.width) * 2;
                let texels = block[4 + y];
                for x in 0..4 {
                    let color = colors[usize::from(texels >> (x * 2) & 3)];
                    if let Some(place) = memory.get_mut(start + x * 2..start + x * 2 + 2) {
                        place.copy_from_slice(&color.to_le_bytes());
                    }
                }
            }
        }
    }
}

/// The size of the data and the data. Nothing if it is not there completely.
fn read_data<'a>(input: &mut InStream<'a>) -> Option<&'a [u8]> {
    let size = get::<3>(input);
    input.take(size as usize)
}

/// A count byte, whose top bit says whether one value is repeated or that many values follow. The
/// last run can go on after `count` values.
///
/// DIVERGENCE: at the end of the file C++ goes on with a colour from outside its table.
fn unpack_runs(
    input: &mut InStream<'_>,
    count: usize,
    mut put: impl FnMut(u8),
) -> Result<(), LoadError> {
    let mut left = count;
    while left > 0 {
        let head = input.get().ok_or(Damaged)?;
        let length = usize::from(head & 0x7f) + 1;
        if head & 0x80 != 0 {
            let value = input.get().ok_or(Damaged)?;
            (0..length).for_each(|_| put(value));
        } else {
            for _ in 0..length {
                put(input.get().ok_or(Damaged)?);
            }
        }
        left = left.saturating_sub(length);
    }
    if input.fail() || input.eof() {
        Err(Damaged)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_PALETTE: Palette = Palette { colors: &[], transparent: None };

    fn target(format: TextureFormat, width: usize, height: usize) -> Target {
        let (pitch, _) = format.pitch(width as i16, 8, 0);
        Target { format, width, height, pitch: pitch as usize }
    }

    /// What was in the memory before.
    const OLD: u8 = 0xcd;

    /// The result and the memory.
    fn load(
        data: &[u8],
        is_paa: bool,
        source: TextureFormat,
        palette: Palette,
        target: &Target,
    ) -> (Result<(), LoadError>, Vec<u8>) {
        let mut memory = vec![OLD; target.size()];
        let input = &mut InStream::new(data);
        (super::load(input, is_paa, source, palette, target, &mut memory), memory)
    }

    fn words(memory: &[u8]) -> Vec<u16> {
        memory.chunks(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect()
    }

    fn level(size: (u16, u16), data: &[u8]) -> Vec<u8> {
        let mut level = [size.0.to_le_bytes(), size.1.to_le_bytes()].concat();
        level.extend(&(data.len() as u32).to_le_bytes()[..3]);
        level.extend(data);
        level
    }

    /// LZW without matches.
    fn lzw(data: &[u8]) -> Vec<u8> {
        let mut packed: Vec<u8> =
            data.chunks(8).flat_map(|part| [&[0xff][..], part].concat()).collect();
        let sum: i32 = data.iter().map(|&byte| i32::from(byte as i8)).sum();
        packed.extend(sum.to_le_bytes());
        packed
    }

    #[test]
    fn indices() {
        let colors = [0x00_0000, 0xff_ffff, 0x08_0408];
        let palette = Palette { colors: &colors, transparent: Some(1) };
        let load = |format, data: &[u8]| {
            let (result, memory) =
                load(data, false, TextureFormat::P8, palette, &target(format, 3, 2));
            (result, words(&memory))
        };
        const GAP: u16 = 0xcdcd;
        // Three of the last one, then 0, 1 and one that has no colour.
        let runs = level((3, 2), &[0x82, 2, 2, 0, 1, 200]);
        let expected = vec![0x8401, 0x8401, 0x8401, GAP, 0x8000, 0x7fff, 0, GAP];
        assert_eq!(load(TextureFormat::Argb1555, &runs), (Ok(()), expected));
        let expected = vec![0x0821, 0x0821, 0x0821, GAP, 0, 0xffff, 0, GAP];
        assert_eq!(load(TextureFormat::Rgb565, &runs), (Ok(()), expected.clone()));
        let packed = level((3, 2), &lzw(&[2, 2, 2, 0, 1, 200]));
        let mut packed = [&level(LZW_MARKER, &[])[..4], &packed].concat();
        assert_eq!(load(TextureFormat::Rgb565, &packed), (Ok(()), expected.clone()));
        // A wrong checksum: damaged, but all pixels are there.
        *packed.last_mut().unwrap() ^= 1;
        assert_eq!(load(TextureFormat::Rgb565, &packed), (Err(Damaged), expected.clone()));

        // A last run that is longer than the picture has to be there completely.
        let long = level((3, 2), &[&[0x84, 0, 127][..], &[1; 128]].concat());
        assert_eq!(load(TextureFormat::Rgb565, &long).0, Ok(()));
        assert_eq!(load(TextureFormat::Rgb565, &long[..long.len() - 1]).0, Err(Damaged));

        // Another size than expected: what is there is used, and what does not fit is dropped.
        let small = load(TextureFormat::Rgb565, &level((3, 1), &[0x82, 1]));
        assert_eq!(small, (Ok(()), [[0xffff; 3].as_slice(), &[GAP; 5]].concat()));
        let large = load(TextureFormat::Rgb565, &level((3, 3), &[0x88, 1]));
        assert_eq!(large.0, Ok(()));
        assert_eq!(large.1, [0xffff, 0xffff, 0xffff, GAP, 0xffff, 0xffff, 0xffff, GAP]);

        let cut = load(TextureFormat::Rgb565, &runs[..9]);
        assert_eq!(cut, (Err(Damaged), [&expected[..3], &[GAP; 5]].concat()));
        let nothing = vec![GAP; 8];
        assert_eq!(load(TextureFormat::Argb4444, &runs), (Err(Damaged), nothing.clone()));
        assert_eq!(load(TextureFormat::Rgb565, &[0; 4]), (Err(NoLevel), nothing));
    }

    #[test]
    fn grey_and_alpha() {
        let data = level((3, 2), &lzw(&[0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 1, 2, 3, 4, 0xf5, 6]));
        let load = |format| {
            let (result, memory) =
                load(&data, true, TextureFormat::Ai88, NO_PALETTE, &target(format, 3, 2));
            result.map(|()| memory).unwrap()
        };
        // Padding counts as pixels, so the last two are not converted.
        let expected =
            [0x11, 0x31, 0x55, 0x75, 0x99, 0xb9, 0xcc, 0xcc, 0, 0, 0, 0, 0xf5, 6, OLD, OLD];
        assert_eq!(load(TextureFormat::Argb4444), expected);
        let wide = load(TextureFormat::Argb8888);
        assert_eq!(wide[..8], [0x12, 0x12, 0x12, 0x34, 0x56, 0x56, 0x56, 0x78]);
        assert_eq!(wide[24..], [OLD; 8]);
    }

    #[test]
    fn raw_data() {
        let source = TextureFormat::Argb8888;
        let data: Vec<u8> = (0..32).collect();
        let load = |format, data: &[u8]| {
            load(&level((4, 2), data), true, source, NO_PALETTE, &target(format, 4, 2))
        };
        assert_eq!(load(source, &data), (Ok(()), data.clone()));
        assert_eq!(load(source, &data[..9]).1[7..11], [7, 8, OLD, OLD]);
        // Each row covers the second half of the one before; the last half does not fit.
        let overlapping = [&data[..8], &data[16..24]].concat();
        assert_eq!(load(TextureFormat::Argb1555, &data), (Ok(()), overlapping));
        assert_eq!(load(TextureFormat::Argb1555, &data[..31]).0, Ok(()));
    }

    #[test]
    fn blocks() {
        let block = [0x00, 0xf8, 0x1f, 0x00, 0b11_10_01_00, 0, 0, 0xff];
        let dxt1 = TextureFormat::Dxt1;
        let load = |format, width, data: &[u8]| {
            let level = level((width as u16, 4), data);
            load(&level, true, dxt1, NO_PALETTE, &target(format, width, 4))
        };
        assert_eq!(load(dxt1, 4, &block), (Ok(()), block.to_vec()));
        assert_eq!(load(dxt1, 4, &[block, block].concat()), (Ok(()), block.to_vec()));
        let pixels = words(&load(TextureFormat::Argb1555, 4, &block).1);
        assert_eq!(pixels[..5], [0xfc00, 0x801f, 0xd40a, 0xa815, 0xfc00]);
        assert_eq!(pixels[12..], [0xa815; 4]);
        // The second block of each row of pixels spills over into the next row.
        let blocks = [[0; 8], block].concat();
        let pixels = words(&load(TextureFormat::Argb1555, 6, &blocks).1);
        assert_eq!(pixels[4..8], [0xfc00, 0x801f, 0xd40a, 0xa815]);
        // A block that is missing is black.
        let (result, memory) = load(TextureFormat::Argb1555, 8, &block);
        assert_eq!((result, words(&memory)[3..6].to_vec()), (Ok(()), vec![0xa815, 0x8000, 0x8000]));
    }
}
