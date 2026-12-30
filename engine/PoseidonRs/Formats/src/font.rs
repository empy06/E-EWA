//! Bitmap font descriptions (`.fxy`): `ParseFXY` in
//! `engine/Poseidon/Graphics/Rendering/Draw/FontData.cpp`, and `BucketFTPixelSize`, which its
//! header declares and `Font.cpp` defines.
//!
//! A file is a list of records of six little-endian `u16`s: character, texture number, x, y,
//! width and height. The pixels are in the textures `<font>-<number>.paa`.
//!
//! Left out: everything that draws (`Font`, `PreviewFont`).

use std::collections::BTreeSet;

use poseidon_core::{text, InStream};

const RECORD: usize = 12;
/// Font and texture names are built in buffers of this size.
const NAME_BUF: usize = 256;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Glyph {
    /// Space is 0, which is character 32.
    pub char_code: i32,
    pub texture_number: i32,
    pub x: i32,
    pub y: i32,
    /// One less than stored, so -1 for a stored 0.
    pub width: i32,
    pub height: i32,
    /// The stored sizes rounded up to a power of two.
    pub texture_width: i32,
    pub texture_height: i32,
    pub texture_name: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontData {
    /// Lowercase.
    pub name: Vec<u8>,
    /// By character code, one per whole record in the file. Characters that no record
    /// describes are all zero.
    pub glyphs: Vec<Glyph>,
    pub max_width: i32,
    pub max_height: i32,
    /// From all records, including those whose character code is out of range.
    pub texture_numbers: BTreeSet<i32>,
}

impl FontData {
    /// Read the rest of `stream`. The font is unusable if it comes out without glyphs.
    ///
    /// A partial record at the end is filled up with `0xff` bytes and counts for the sizes and
    /// texture numbers.
    pub fn parse(stream: &mut InStream<'_>, name: &[u8]) -> Self {
        let mut font =
            Self { name: text::to_lower(text::truncate_to_buf(name, NAME_BUF)), ..Self::default() };
        if stream.rest() == 0 {
            return font;
        }
        font.glyphs.resize(stream.rest() / RECORD, Glyph::default());
        while stream.rest() > 0 {
            let [code, texture_number, x, y, width, height] = [(); 6].map(|()| {
                let mut byte = || stream.get().unwrap_or(0xff);
                i32::from(u16::from_le_bytes([byte(), byte()]))
            });
            let texture_name = font.texture_name(texture_number);
            if let Some(glyph) = font.glyphs.get_mut(code as usize) {
                *glyph = Glyph {
                    char_code: code,
                    texture_number,
                    x,
                    y,
                    width: width - 1,
                    height: height - 1,
                    texture_width: next_power_of_2(width),
                    texture_height: next_power_of_2(height),
                    texture_name,
                };
            }
            font.texture_numbers.insert(texture_number);
            font.max_width = font.max_width.max(width - 1);
            font.max_height = font.max_height.max(height - 1);
        }
        if let Some(space) = font.glyphs.first_mut() {
            space.width = font.max_width * 3 / 4;
        }
        font
    }

    pub fn is_valid(&self) -> bool {
        !self.glyphs.is_empty()
    }

    /// Names of the textures in use, by number.
    pub fn texture_names(&self) -> Vec<Vec<u8>> {
        self.texture_numbers.iter().map(|&number| self.texture_name(number)).collect()
    }

    /// Long font names push the number and extension out of the C++ buffer.
    fn texture_name(&self, number: i32) -> Vec<u8> {
        let mut name = self.name.clone();
        name.extend(format!("-{number:02}.paa").bytes());
        name.truncate(NAME_BUF - 1);
        name
    }
}

fn next_power_of_2(size: i32) -> i32 {
    (size as u32).next_power_of_two() as i32
}

/// Pixel size at which to rasterize a TrueType font for an ideal size: the nearest multiple of
/// 4 from 8 to 160. Halves round up.
///
/// DIVERGENCE: NaN and sizes beyond the range of `int` are undefined in C++. Here NaN gives 8
/// and the others the nearer limit.
pub fn bucket_pixel_size(ideal: f32) -> i32 {
    (((ideal + 2.0) / 4.0) as i32).clamp(2, 40) * 4
}

#[cfg(test)]
mod tests {
    use super::*;

    fn legacy(name: &str) -> FontData {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/font/legacy.fxy");
        FontData::parse(&mut InStream::new(&std::fs::read(path).unwrap()), name.as_bytes())
    }

    fn parse(records: &[[u16; 6]], extra: &[u8]) -> FontData {
        let mut data: Vec<u8> =
            records.iter().flatten().flat_map(|field| field.to_le_bytes()).collect();
        data.extend(extra);
        FontData::parse(&mut InStream::new(&data), b"f")
    }

    #[test]
    fn legacy_font() {
        let font = legacy("legacy");
        assert!(font.is_valid());
        assert_eq!((font.glyphs.len(), font.max_width, font.max_height), (224, 3, 3));
        assert_eq!(font.texture_names(), [b"legacy-01.paa"]);
        assert_eq!(font.glyphs[0].width, 2, "3/4 of the widest");
        for glyph in &font.glyphs[1..] {
            if glyph.width <= 0 && glyph.height <= 0 {
                continue;
            }
            assert!(glyph.x >= 0 && glyph.y >= 0 && glyph.width > 0 && glyph.height > 0);
            assert!(glyph.texture_number >= 1);
            assert!(glyph.texture_width >= glyph.width && glyph.texture_height >= glyph.height);
        }
    }

    #[test]
    fn names() {
        assert_eq!(legacy("TaHoMaB24").name, b"tahomab24");
        let font = legacy(&"N".repeat(300));
        assert_eq!(font.name, [b'n'; 255]);
        assert_eq!(font.texture_names(), [[b'n'; 255]]);
        let font = legacy(&"N".repeat(250));
        assert!(font.texture_names()[0].ends_with(b"n-01.p"));
    }

    #[test]
    fn no_whole_record_is_invalid() {
        assert!(!parse(&[], b"").is_valid());
        let font = parse(&[], &[1, 0, 7, 0, 0]);
        assert!(!font.is_valid());
        assert_eq!((font.max_width, font.texture_names()), (65534, vec![b"f-07.paa".to_vec()]));
    }

    #[test]
    fn unusual_records() {
        // Code 0 missing, 1 given twice, 9 out of range.
        let font = parse(&[[1, 1, 0, 0, 5, 5], [9, 120, 0, 0, 33, 2], [1, 2, 3, 4, 0, 8]], &[]);
        let space = Glyph { width: 32 * 3 / 4, ..Glyph::default() };
        let one = Glyph {
            char_code: 1,
            texture_number: 2,
            x: 3,
            y: 4,
            width: -1,
            height: 7,
            texture_width: 1,
            texture_height: 8,
            texture_name: b"f-02.paa".to_vec(),
        };
        assert_eq!(font.glyphs, [space, one, Glyph::default()]);
        assert_eq!(font.texture_names(), [&b"f-01.paa"[..], b"f-02.paa", b"f-120.paa"]);
    }

    #[test]
    fn buckets() {
        let cases = [(14.0, 16), (15.9, 16), (17.9, 16), (18.0, 20), (22.0, 24), (82.5, 84)];
        let limits = [(0.0, 8), (7.9, 8), (160.0, 160), (9999.0, 160), (-1e30, 8), (1e30, 160)];
        for (ideal, bucket) in cases.into_iter().chain(limits) {
            assert_eq!(bucket_pixel_size(ideal), bucket, "{ideal}");
        }
        assert_eq!(bucket_pixel_size(f32::NAN), 8);
    }
}
