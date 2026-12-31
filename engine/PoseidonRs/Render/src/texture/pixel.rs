use crate::number::round;

use super::TextureFormat;

/// The colours of a DXT1 block as RGB565, and whether the last one is transparent.
pub(super) fn block_colors(c0: u16, c1: u16) -> ([u16; 4], bool) {
    let parts = |c: u16| [c >> 11, c >> 5 & 0x3f, c & 0x1f].map(i32::from);
    let mix = |from: u16, to: u16, part: fn(i32) -> i32| {
        let ([r, g, b], [r1, g1, b1]) = (parts(from), parts(to));
        let mixed = (r + part(r1 - r)) << 11 | (g + part(g1 - g)) << 5 | (b + part(b1 - b));
        mixed as u16
    };
    if c0 > c1 {
        let third = |difference| difference / 3;
        ([c0, c1, mix(c0, c1, third), mix(c1, c0, third)], false)
    } else if c0 == c1 {
        ([c0; 4], true)
    } else {
        let middle = mix(c0, c1, |difference| difference >> 1);
        ([c0, c1, middle, middle], true)
    }
}

/// `toIntFloor`
fn floor(value: f32) -> i32 {
    round(value - 0.5)
}

/// `PacLevelMem::GetPixel`: the pixel at a place from 0 to 1, as ARGB8888.
pub fn pixel(
    format: TextureFormat,
    data: &[u8],
    width: usize,
    height: usize,
    u: f32,
    v: f32,
) -> Option<u32> {
    let place = |at: f32, size: usize| floor(at * size as f32).max(0).min(size as i32 - 1).max(0);
    pixel_at(format, data, width, place(u, width) as usize, place(v, height) as usize)
}

/// `PacLevelMem::GetPixelInt`. `None` is a format that it does not support, for which C++ gives 0
/// and a message.
///
/// Rows count as not padded, although those in memory can be. ARGB8888 and all of DXT but DXT1 are
/// not supported.
///
/// DIVERGENCE: a pixel past the end of `data` is 0. C++ reads there.
pub fn pixel_at(
    format: TextureFormat,
    data: &[u8],
    width: usize,
    x: usize,
    y: usize,
) -> Option<u32> {
    let argb = |a: u16, r: u16, g: u16, b: u16| {
        u32::from(a) << 24 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
    };
    let word =
        |at: usize| data.get(at..at + 2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]));
    let word_here = word((y * width + x) * 2);
    let five = |bits: u16| (bits & 0x1f) * (255 / 31);
    let color = match format {
        TextureFormat::Dxt1 => {
            let block = (y / 4 * (width / 4) + x / 4) * 8;
            let colors = word(block).zip(word(block + 2));
            colors.zip(word(block + 4 + y % 4 / 2 * 2)).map(|((c0, c1), texels)| {
                let texel = usize::from(texels >> (y % 2 * 8 + x % 4 * 2) & 3);
                let (colors, has_hole) = block_colors(c0, c1);
                let hole = has_hole && texel == 3;
                wide(colors[texel]) | if hole { 0 } else { 0xff00_0000 }
            })
        }
        TextureFormat::Rgb565 => {
            word_here.map(|p| argb(255, five(p >> 11), (p >> 5 & 0x3f) * (255 / 63), five(p)))
        }
        TextureFormat::Argb1555 => {
            word_here.map(|p| argb((p >> 15) * 255, five(p >> 10), five(p >> 5), five(p)))
        }
        TextureFormat::Argb4444 => word_here.map(|p| {
            let [a, r, g, b] = [p >> 12, p >> 8, p >> 4, p].map(|bits| (bits & 0xf) * 0x11);
            argb(a, r, g, b)
        }),
        TextureFormat::Ai88 => word_here.map(|p| argb(p >> 8, p & 0xff, p & 0xff, p & 0xff)),
        _ => return None,
    };
    Some(color.unwrap_or(0))
}

/// `Convert565To8888`, without alpha.
fn wide(color: u16) -> u32 {
    let five = |bits: u16| (u32::from(bits & 0x1f) * 8424) >> 10;
    let green = (u32::from(color >> 5 & 0x3f) * 8290) >> 11;
    five(color >> 11) << 16 | green << 8 | five(color)
}

/// `PacLevelMem::Interpolate`: mixes the pixels of `with`, which has the same size and format, into
/// `data`. False if the format is not supported.
///
/// A mix with itself gets a bit darker, because the two parts add up to 255 of 256. The result is
/// opaque.
pub fn interpolate(
    format: TextureFormat,
    data: &mut [u8],
    with: &[u8],
    width: usize,
    pitch: usize,
    factor: f32,
) -> bool {
    let (green_bits, opaque) = match format {
        TextureFormat::Argb1555 => (5, 0x8000),
        TextureFormat::Rgb565 => (6, 0),
        _ => return false,
    };
    let part = floor(factor * 256.0).clamp(0, 255) as u32;
    let mix = |to: u16, from: u16, shift: u32, bits: u32| {
        let value = |word: u16| u32::from(word >> shift) & ((1 << bits) - 1);
        ((value(from) * part + value(to) * (255 - part) + 128) >> 8 << shift) as u16
    };
    let pitch = pitch.max(1);
    for (row, with) in data.chunks_mut(pitch).zip(with.chunks(pitch)) {
        for (to, from) in row.chunks_exact_mut(2).zip(with.chunks_exact(2)).take(width) {
            let word = u16::from_le_bytes([to[0], to[1]]);
            let from = u16::from_le_bytes([from[0], from[1]]);
            let mixed = mix(word, from, 5 + green_bits, 5)
                | mix(word, from, 5, green_bits)
                | mix(word, from, 0, 5);
            to.copy_from_slice(&(opaque | mixed).to_le_bytes());
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_of_words() {
        let at = |format, word: u16| pixel_at(format, &word.to_le_bytes(), 1, 0, 0);
        assert_eq!(at(TextureFormat::Rgb565, 0xffff), Some(0xfff8_fcf8));
        assert_eq!(at(TextureFormat::Argb1555, 0x7c01), Some(0x00f8_0008));
        assert_eq!(at(TextureFormat::Argb4444, 0x1234), Some(0x1122_3344));
        assert_eq!(at(TextureFormat::Ai88, 0x1234), Some(0x1234_3434));
        assert_eq!(at(TextureFormat::Dxt5, 0x1234), None);
        assert_eq!(pixel_at(TextureFormat::Ai88, &[1, 2], 1, 0, 1), Some(0));
    }

    #[test]
    fn pixels_of_blocks() {
        let block = [0x1f, 0x00, 0x00, 0xf8, 0b11_10_01_00, 0, 0, 0xff];
        let at = |x, y| pixel_at(TextureFormat::Dxt1, &block, 4, x, y).unwrap();
        assert_eq!([at(0, 0), at(1, 0), at(2, 0)], [0xff00_00ff, 0xffff_0000, 0xff7b_007b]);
        assert_eq!([at(3, 0), at(0, 1), at(3, 3)], [0x007b_007b, 0xff00_00ff, 0x007b_007b]);
    }

    #[test]
    fn places() {
        let data: Vec<u8> = (0..8).collect();
        let at = |u, v| pixel(TextureFormat::Ai88, &data, 2, 2, u, v).unwrap() >> 24;
        assert_eq!([at(0.0, 0.0), at(0.8, 0.0), at(0.2, 0.9), at(1.0, 1.0)], [1, 3, 5, 7]);
        assert_eq!([at(-5.0, f32::NAN), at(9.0, 0.0)], [1, 3]);
    }

    #[test]
    fn mixing() {
        let mix = |format, to: u16, from: u16, factor| {
            let mut data = to.to_le_bytes();
            assert!(interpolate(format, &mut data, &from.to_le_bytes(), 1, 2, factor));
            u16::from_le_bytes(data)
        };
        assert_eq!(mix(TextureFormat::Argb1555, 0, 0x7fff, 0.5), 0xc210);
        assert_eq!(mix(TextureFormat::Argb1555, 0x7fff, 0, -3.0), 0xffff);
        assert_eq!(mix(TextureFormat::Rgb565, 0, 0xffff, 7.0), 0xffff);
        assert!(!interpolate(TextureFormat::Ai88, &mut [], &[], 1, 2, 0.5));
    }
}
