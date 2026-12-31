use poseidon_core::InStream;
use poseidon_formats::paa;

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

/// `PacLevelMem::LoadPaa` or `LoadPac` for the level at which `input` is: its pixels as they are
/// wanted, `target.size()` bytes.
///
/// DIVERGENCE: in C++ the memory that no pixel is written to keeps what was in it, and if the data
/// is damaged that is all of it after the damage. Here such bytes are 0, and there is no result
/// for a damaged level. What C++ writes past the end of the memory is dropped.
///
/// `input` is not left at the end of the level.
pub fn load(
    input: &mut InStream<'_>,
    is_paa: bool,
    source: TextureFormat,
    palette: Palette,
    target: &Target,
) -> Result<Vec<u8>, LoadError> {
    use TextureFormat::{Ai88, Argb1555, Argb4444, Argb8888, Rgb565, P8};
    match source {
        _ if source.is_dxt() => target.load_dxt(input, source),
        P8 if !is_paa && matches!(target.format, Argb1555 | Rgb565) => {
            target.load_indexed(input, palette)
        }
        Ai88 | Argb1555 | Argb4444 if is_paa => target.load_16_bit(input, source),
        Argb8888 if is_paa => target.load_argb8888(input),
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

    /// Puts rows of `length` bytes into memory, one after the other. They can overlap.
    fn place(&self, rows: &[u8], length: usize) -> Vec<u8> {
        let mut memory = vec![0; self.size()];
        for (y, row) in rows.chunks(length).enumerate() {
            let place = memory.get_mut(y * self.pitch..).unwrap_or_default();
            let length = place.len().min(row.len());
            place[..length].copy_from_slice(&row[..length]);
        }
        memory
    }

    /// `LoadPacARGB1555` and `LoadPacRGB565`: palette indices.
    fn load_indexed(
        &self,
        input: &mut InStream<'_>,
        palette: Palette,
    ) -> Result<Vec<u8>, LoadError> {
        let mut size = read_size(input)?;
        let is_lzw = size == LZW_MARKER;
        if is_lzw {
            size = get_size(input);
        }
        get::<3>(input);
        check_width(size)?;
        // DIVERGENCE: if the level was found by its offset, its size can be another one than
        // expected. C++ then leaves some of the memory as it was, or writes past the end of it.
        if !is_lzw && (usize::from(size.0), usize::from(size.1)) != (self.width, self.height) {
            return Err(Damaged);
        }
        let indices = unpack_indices(input, self.width, self.height, is_lzw).ok_or(Damaged)?;

        // DIVERGENCE: an index outside the palette gives uninitialised memory in C++ and 0 here.
        let mut colors = [0; 256];
        for (i, (word, &color)) in colors.iter_mut().zip(palette.colors).enumerate() {
            let [blue, green, red, _] = color.to_le_bytes().map(u16::from);
            *word = if self.format == TextureFormat::Rgb565 {
                red >> 3 << 11 | green >> 2 << 5 | blue >> 3
            } else {
                let opaque = u16::from(palette.transparent != Some(i));
                opaque << 15 | red >> 3 << 10 | green >> 3 << 5 | blue >> 3
            };
        }
        let words = indices.iter().flat_map(|&index| colors[usize::from(index)].to_le_bytes());
        Ok(self.place(&words.collect::<Vec<_>>(), self.width * 2))
    }

    /// `LoadPaaBin16`. Unlike palette indices, these never have a marker before their size: what
    /// looks like one counts as the size.
    fn load_16_bit(
        &self,
        input: &mut InStream<'_>,
        source: TextureFormat,
    ) -> Result<Vec<u8>, LoadError> {
        check_width(read_size(input)?)?;
        get::<3>(input);
        let words = unpack_words(input, self.width, self.height).ok_or(Damaged)?;
        if self.format == TextureFormat::Argb8888 {
            // Meant for AI88, but done with every format. The rows are not padded.
            let pixels = words.iter().flat_map(|&word| {
                let grey = u32::from(word & 0xff);
                (u32::from(word) << 16 | grey << 8 | grey).to_le_bytes()
            });
            let mut memory: Vec<u8> = pixels.collect();
            memory.resize(self.size(), 0);
            return Ok(memory);
        }
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let mut memory = self.place(&bytes, self.width * 2);
        if source == TextureFormat::Ai88 && self.format == TextureFormat::Argb4444 {
            // Takes the rows to be contiguous. If they are padded, the last ones stay as they are.
            for word in memory.chunks_exact_mut(2).take(self.width * self.height) {
                let [grey, alpha] = [word[0] & 0xf0, word[1] & 0xf0];
                word.copy_from_slice(&[grey | grey >> 4, alpha | grey >> 4]);
            }
        }
        Ok(memory)
    }

    fn load_argb8888(&self, input: &mut InStream<'_>) -> Result<Vec<u8>, LoadError> {
        read_size(input)?;
        let data = self.read_data(input)?;
        if self.format == TextureFormat::Argb8888 {
            return Ok(self.fit(data));
        }
        // No conversion: rows of four bytes per pixel, at the distance of rows in the format that
        // is wanted. DIVERGENCE: C++ reads past the end of data that is too short.
        let rows = data.get(..self.width * self.height * 4).ok_or(Damaged)?;
        Ok(self.place(rows, self.width * 4))
    }

    /// `LoadPaaDXT`. Every format that is not wanted as it is counts as DXT1.
    fn load_dxt(
        &self,
        input: &mut InStream<'_>,
        source: TextureFormat,
    ) -> Result<Vec<u8>, LoadError> {
        check_width(read_size(input)?)?;
        let data = self.read_data(input)?;
        if self.format == source {
            return Ok(self.fit(data));
        }
        // DIVERGENCE: C++ takes data that is not there or too short for loaded, and decompresses
        // what is in its memory.
        let blocks = self.width.div_ceil(4) * self.height.div_ceil(4);
        let blocks = data.get(..blocks * 8).ok_or(Damaged)?;
        Ok(self.decompress_dxt1(blocks))
    }

    /// The size of the data and the data.
    fn read_data<'a>(&self, input: &mut InStream<'a>) -> Result<&'a [u8], LoadError> {
        let size = get::<3>(input);
        let data = input.take(size as usize);
        data.filter(|_| !input.fail()).ok_or(Damaged)
    }

    /// Data that is in memory as it is in the file.
    fn fit(&self, data: &[u8]) -> Vec<u8> {
        let mut memory = data[..data.len().min(self.size())].to_vec();
        memory.resize(self.size(), 0);
        memory
    }

    /// `DecompressDXT1`, to ARGB1555. Rows are not padded, and blocks that stick out at the right
    /// write over the start of the next row, before or after its own blocks do.
    fn decompress_dxt1(&self, blocks: &[u8]) -> Vec<u8> {
        let mut memory = vec![0; self.size()];
        for (i, block) in blocks.chunks_exact(8).enumerate() {
            let blocks_wide = self.width.div_ceil(4);
            let corner = i / blocks_wide * 4 * self.width + i % blocks_wide * 4;
            let word = |at: usize| u16::from_le_bytes([block[at], block[at + 1]]);
            let (colors, has_hole) = block_colors(word(0), word(2));
            let mut colors = colors.map(|c| 0x8000 | c & 0x1f | c >> 1 & 0x7fe0);
            if has_hole {
                colors[3] &= 0x7fff;
            }
            for texel in 0..16 {
                let color = colors[usize::from(block[4 + texel / 4] >> (texel % 4 * 2) & 3)];
                let at = (corner + texel / 4 * self.width + texel % 4) * 2;
                if let Some(place) = memory.get_mut(at..at + 2) {
                    place.copy_from_slice(&color.to_le_bytes());
                }
            }
        }
        memory
    }
}

/// A file of one level for the decoder in `Formats`, which only reads whole files. `packed` is how
/// much of `input` its data can take at most.
fn wrap(input: &InStream<'_>, header: &[u16], packed: usize) -> Vec<u8> {
    let data = input.remaining_bytes();
    let mut file: Vec<u8> = header.iter().flat_map(|word| word.to_le_bytes()).collect();
    file.extend([0; 3]); // the size of the data, which is not used
    file.extend(&data[..data.len().min(packed)]);
    file
}

/// The most that LZW makes of `size` bytes: a byte with flags for every eight, one match more than
/// needed, and the checksum.
const fn lzw_size(size: usize) -> usize {
    size + size / 8 + 8
}

/// `DecodeLZW` for pixels of 16 bits, by way of ARGB4444, which keeps every bit.
fn unpack_words(input: &InStream<'_>, width: usize, height: usize) -> Option<Vec<u16>> {
    if input.fail() {
        return None;
    }
    let header = [0x4444, 0, u16::try_from(width).ok()?, u16::try_from(height).ok()?];
    let file = wrap(input, &header, lzw_size(width * height * 2));
    let rgba = paa::decode(&file, true).ok()?.rgba;
    let pixels = rgba.chunks_exact(4).map(|p| [p[3], p[0], p[1], p[2]]);
    Some(pixels.map(|p| p.iter().fold(0, |word, c| word << 4 | u16::from(c & 15))).collect())
}

/// Palette indices, packed by LZW or by run lengths. The decoder gives colours, so it gets a
/// palette in which each colour says its index.
fn unpack_indices(
    input: &InStream<'_>,
    width: usize,
    height: usize,
    is_lzw: bool,
) -> Option<Vec<u8>> {
    const LONGEST_RUN: usize = 128;

    if input.fail() {
        return None;
    }
    // Five bits of blue and three of green, the ones that ARGB1555 keeps.
    let color = |index: u8| [index << 3, index >> 5 << 3, 0];
    let mut file = 256u16.to_le_bytes().to_vec();
    file.extend((0..=255).flat_map(color));
    let size = [u16::try_from(width).ok()?, u16::try_from(height).ok()?];
    file.extend(if is_lzw {
        wrap(input, &[LZW_MARKER.0, LZW_MARKER.1, size[0], size[1]], lzw_size(width * height))
    } else {
        // At worst every pixel is a run of its own, and the last run goes on after the last pixel.
        wrap(input, &size, width * height * 2 + LONGEST_RUN)
    });
    let rgba = paa::decode(&file, false).ok()?.rgba;
    Some(rgba.chunks_exact(4).map(|pixel| pixel[2] >> 3 | pixel[1] >> 3 << 5).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_PALETTE: Palette = Palette { colors: &[], transparent: None };

    fn target(format: TextureFormat, width: usize, height: usize) -> Target {
        let (pitch, _) = format.pitch(width as i16, 8, 0);
        Target { format, width, height, pitch: pitch as usize }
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
            let source = TextureFormat::P8;
            load(&mut InStream::new(data), false, source, palette, &target(format, 3, 2))
        };
        let expected = |words: [u16; 8]| Ok(words.map(u16::to_le_bytes).concat());
        // Three of the last one, then 0, 1 and one that has no colour.
        let runs = level((3, 2), &[0x82, 2, 2, 0, 1, 200]);
        let words = [0x8401, 0x8401, 0x8401, 0, 0x8000, 0x7fff, 0, 0];
        assert_eq!(load(TextureFormat::Argb1555, &runs), expected(words));
        let words = [0x0821, 0x0821, 0x0821, 0, 0, 0xffff, 0, 0];
        assert_eq!(load(TextureFormat::Rgb565, &runs), expected(words));
        let packed = level((3, 2), &lzw(&[2, 2, 2, 0, 1, 200]));
        let packed = [&level(LZW_MARKER, &[])[..4], &packed].concat();
        assert_eq!(load(TextureFormat::Rgb565, &packed), expected(words));

        // A last run that is longer than the picture has to be there completely.
        let long = level((3, 2), &[&[0x84, 0, 127][..], &[1; 128]].concat());
        assert_eq!(load(TextureFormat::Rgb565, &long), expected([0, 0, 0, 0, 0, 0, 0xffff, 0]));
        assert_eq!(load(TextureFormat::Rgb565, &long[..long.len() - 1]), Err(Damaged));

        assert_eq!(load(TextureFormat::Argb4444, &runs), Err(Damaged));
        assert_eq!(load(TextureFormat::Rgb565, &level((3, 1), &[0x82, 2])), Err(Damaged));
        assert_eq!(load(TextureFormat::Rgb565, &runs[..9]), Err(Damaged));
        assert_eq!(load(TextureFormat::Rgb565, &[0; 4]), Err(NoLevel));
    }

    #[test]
    fn every_index_survives() {
        let data: Vec<u8> = (0..=255).collect();
        let packed = lzw(&data);
        assert_eq!(unpack_indices(&InStream::new(&packed), 16, 16, true), Some(data));
        let words: Vec<u16> = (0..=0xffff).collect();
        let packed = lzw(&words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<_>>());
        assert_eq!(unpack_words(&InStream::new(&packed), 256, 256), Some(words));
    }

    #[test]
    fn grey_and_alpha() {
        let data = level((3, 2), &lzw(&[0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 1, 2, 3, 4, 0xf5, 6]));
        let load = |format| {
            let (input, source) = (&mut InStream::new(&data), TextureFormat::Ai88);
            load(input, true, source, NO_PALETTE, &target(format, 3, 2)).unwrap()
        };
        // Padding counts as pixels, so the last two are not converted.
        let expected = [0x11, 0x31, 0x55, 0x75, 0x99, 0xb9, 0, 0, 0, 0, 0, 0, 0xf5, 6, 0, 0];
        assert_eq!(load(TextureFormat::Argb4444), expected);
        let wide = load(TextureFormat::Argb8888);
        assert_eq!(wide[..8], [0x12, 0x12, 0x12, 0x34, 0x56, 0x56, 0x56, 0x78]);
        assert_eq!(wide.len(), 32);
    }

    #[test]
    fn raw_data() {
        let source = TextureFormat::Argb8888;
        let data: Vec<u8> = (0..32).collect();
        let load = |format, data: &[u8]| {
            let level = level((4, 2), data);
            load(&mut InStream::new(&level), true, source, NO_PALETTE, &target(format, 4, 2))
        };
        assert_eq!(load(source, &data), Ok(data.clone()));
        assert_eq!(load(source, &data[..9]).unwrap()[7..11], [7, 8, 0, 0]);
        // Each row covers the second half of the one before; the last half does not fit.
        let overlapping = [&data[..8], &data[16..24]].concat();
        assert_eq!(load(TextureFormat::Argb1555, &data), Ok(overlapping));
        assert_eq!(load(TextureFormat::Argb1555, &data[..31]), Err(Damaged));
    }

    #[test]
    fn blocks() {
        let block = [0x00, 0xf8, 0x1f, 0x00, 0b11_10_01_00, 0, 0, 0xff];
        let load = |source, format, width, data: &[u8]| {
            let level = level((width as u16, 4), data);
            load(&mut InStream::new(&level), true, source, NO_PALETTE, &target(format, width, 4))
        };
        let dxt1 = TextureFormat::Dxt1;
        assert_eq!(load(dxt1, dxt1, 4, &block), Ok(block.to_vec()));
        assert_eq!(load(dxt1, dxt1, 4, &[block, block].concat()), Ok(block.to_vec()));
        let words = |bytes: Vec<u8>| -> Vec<_> {
            bytes.chunks(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect()
        };
        let pixels = words(load(dxt1, TextureFormat::Argb1555, 4, &block).unwrap());
        assert_eq!(pixels[..5], [0xfc00, 0x801f, 0xd40a, 0xa815, 0xfc00]);
        assert_eq!(pixels[12..], [0xa815; 4]);
        // The second block of each row of pixels spills over into the next row.
        let blocks = [[0; 8], block].concat();
        let pixels = words(load(dxt1, TextureFormat::Argb1555, 6, &blocks).unwrap());
        assert_eq!(pixels[4..8], [0xfc00, 0x801f, 0xd40a, 0xa815]);
        assert_eq!(load(dxt1, TextureFormat::Argb1555, 4, &block[..7]), Err(Damaged));
    }
}
