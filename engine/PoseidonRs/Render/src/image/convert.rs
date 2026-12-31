use poseidon_formats::paa::{self, compress_dxt1, compress_dxt5, Format};

use super::PixelFormat;

/// `ComputeDataSize`. As in C++, a size below 0 gives a very large number.
pub fn data_size(width: i32, height: i32, format: PixelFormat) -> usize {
    let info = format.info();
    let product = |a: i32, b: i32| (a as usize).wrapping_mul(b as usize);
    if info.is_compressed {
        // DIVERGENCE: a size close to the largest int is undefined in C++. It wraps.
        let blocks = |size: i32| size.wrapping_add(3) / 4;
        let block = if format == PixelFormat::Dxt1 { 8 } else { 16 };
        product(blocks(width), blocks(height)).wrapping_mul(block)
    } else {
        product(width, height).wrapping_mul(info.bits_per_pixel.into()) / 8
    }
}

/// `ConvertPixels`. Goes by way of RGBA8888, for which no palette index and, as a target, no
/// DXT3 is supported. A picture without pixels gives nothing.
///
/// DIVERGENCE: C++ reads past the end of `source` if that is shorter than the size says. Here
/// this is `None`, like a conversion that is not supported.
pub fn convert_pixels(
    source: &[u8],
    width: usize,
    height: usize,
    from: PixelFormat,
    to: PixelFormat,
) -> Option<Vec<u8>> {
    let size = data_size(width.try_into().ok()?, height.try_into().ok()?, from);
    let source = source.get(..size)?;
    if from == to {
        return Some(source.to_vec());
    }
    if from == PixelFormat::Rgba8888 {
        encode(source, width, height, to)
    } else {
        let rgba = decode(source, width, height, from)?;
        if to == PixelFormat::Rgba8888 {
            return Some(rgba);
        }
        encode(&rgba, width, height, to)
    }
}

fn encode(rgba: &[u8], width: usize, height: usize, to: PixelFormat) -> Option<Vec<u8>> {
    let pixels = rgba.chunks_exact(4).map(|p| [p[0], p[1], p[2], p[3]]);
    let words = |word: fn([u16; 4]) -> u16| {
        pixels.clone().flat_map(|pixel| word(pixel.map(u16::from)).to_le_bytes()).collect()
    };
    Some(match to {
        PixelFormat::Argb4444 => {
            words(|[r, g, b, a]| a >> 4 << 12 | r >> 4 << 8 | g >> 4 << 4 | b >> 4)
        }
        PixelFormat::Argb1555 => {
            words(|[r, g, b, a]| a >> 7 << 15 | r >> 3 << 10 | g >> 3 << 5 | b >> 3)
        }
        PixelFormat::Rgb565 => words(|[r, g, b, _]| r >> 3 << 11 | g >> 2 << 5 | b >> 3),
        PixelFormat::Ai88 => words(|[r, g, b, a]| a << 8 | (r * 77 + g * 150 + b * 29) >> 8),
        PixelFormat::Argb8888 => pixels.flat_map(|[r, g, b, a]| [b, g, r, a]).collect(),
        PixelFormat::Dxt1 => compress_dxt1(rgba, width, height),
        PixelFormat::Dxt5 => compress_dxt5(rgba, width, height),
        _ => return None,
    })
}

fn decode(source: &[u8], width: usize, height: usize, from: PixelFormat) -> Option<Vec<u8>> {
    let words = |rgba: fn(u16) -> [u8; 4]| {
        source.chunks_exact(2).flat_map(|p| rgba(u16::from_le_bytes([p[0], p[1]]))).collect()
    };
    Some(match from {
        PixelFormat::Argb4444 => {
            words(|p| [p >> 8, p >> 4, p, p >> 12].map(|c| (c & 0xf) as u8 * 0x11))
        }
        PixelFormat::Argb1555 => {
            words(|p| [five(p >> 10), five(p >> 5), five(p), if p >> 15 != 0 { 255 } else { 0 }])
        }
        PixelFormat::Rgb565 => words(|p| {
            let green = p >> 5 & 0x3f;
            [five(p >> 11), (green << 2 | green >> 4) as u8, five(p), 255]
        }),
        PixelFormat::Ai88 => words(|p| {
            let [grey, alpha] = p.to_le_bytes();
            [grey, grey, grey, alpha]
        }),
        PixelFormat::Argb8888 => {
            source.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect()
        }
        PixelFormat::Dxt1 => decompress(source, width, height, Format::Dxt1),
        PixelFormat::Dxt3 => decompress(source, width, height, Format::Dxt3),
        PixelFormat::Dxt5 => decompress(source, width, height, Format::Dxt5),
        _ => return None,
    })
}

/// The lowest five bits as eight.
const fn five(bits: u16) -> u8 {
    ((bits & 0x1f) << 3 | (bits & 0x1f) >> 2) as u8
}

/// Decompresses blocks with the decoder of textures. That one reads whole files with sides from 2
/// to 4096, so it gets the blocks as files that are one block wide.
fn decompress(blocks: &[u8], width: usize, height: usize, format: Format) -> Vec<u8> {
    const BLOCKS: usize = 1024;
    const PIXELS: usize = 16 * 4;

    let block_size = if format == Format::Dxt1 { 8 } else { 16 };
    let blocks_wide = width.div_ceil(4);
    let mut rgba = vec![0; width * height * 4];
    for (part, data) in blocks.chunks(BLOCKS * block_size).enumerate() {
        let rows = data.len() / block_size * 4;
        let mut file = Vec::with_capacity(data.len() + 11);
        // Format, no palette, width and height.
        let header = [format.magic().unwrap_or(0), 0, 4, rows as u16];
        file.extend(header.iter().flat_map(|word| word.to_le_bytes()));
        file.extend(&(data.len() as u32).to_le_bytes()[..3]);
        file.extend(data);
        let strip = paa::decode(&file, true).expect("the file has every block").rgba;
        for (i, pixels) in strip.chunks_exact(PIXELS).enumerate() {
            let block = part * BLOCKS + i;
            let (left, top) = (block % blocks_wide * 4, block / blocks_wide * 4);
            let visible = (width - left).min(4) * 4;
            for (y, row) in (top..height).zip(pixels.chunks_exact(16)) {
                let at = (y * width + left) * 4;
                rgba[at..at + visible].copy_from_slice(&row[..visible]);
            }
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    const RGBA: PixelFormat = PixelFormat::Rgba8888;

    fn one(pixel: &[u8], from: PixelFormat, to: PixelFormat) -> Option<Vec<u8>> {
        convert_pixels(pixel, 1, 1, from, to)
    }

    #[test]
    fn single_pixels() {
        let pixel = [0xf8, 0x84, 0x12, 0x80];
        for (format, bytes) in [
            (PixelFormat::Argb4444, vec![0x81, 0x8f]),
            (PixelFormat::Argb1555, vec![0x02, 0xfe]),
            (PixelFormat::Rgb565, vec![0x22, 0xfc]),
            (PixelFormat::Ai88, vec![0x99, 0x80]),
            (PixelFormat::Argb8888, vec![0x12, 0x84, 0xf8, 0x80]),
        ] {
            assert_eq!(one(&pixel, RGBA, format), Some(bytes), "{format:?}");
        }
        assert_eq!(one(&[0x81, 0x8f], PixelFormat::Argb4444, RGBA), Some(vec![255, 136, 17, 136]));
        assert_eq!(one(&[0x02, 0x7e], PixelFormat::Argb1555, RGBA), Some(vec![255, 132, 16, 0]));
        assert_eq!(one(&[0x22, 0xfc], PixelFormat::Rgb565, RGBA), Some(vec![255, 134, 16, 255]));
        assert_eq!(one(&[5, 9], PixelFormat::Ai88, RGBA), Some(vec![5, 5, 5, 9]));
    }

    #[test]
    fn what_is_not_supported() {
        assert_eq!(one(&[0; 4], RGBA, PixelFormat::Dxt3), None);
        assert_eq!(one(&[0; 4], RGBA, PixelFormat::P8), None);
        assert_eq!(one(&[0; 4], PixelFormat::P8, RGBA), None);
        assert_eq!(one(&[7], PixelFormat::P8, PixelFormat::P8), Some(vec![7]));
        assert_eq!(one(&[0; 3], RGBA, RGBA), None);
        assert_eq!(convert_pixels(&[], 0, 4, RGBA, PixelFormat::Dxt1), Some(vec![]));
    }

    #[test]
    fn blocks_are_put_in_place() {
        // More blocks than fit in one strip, in a picture whose sides are not multiples of 4.
        let (width, height) = (130, 141);
        let pixel = |i: usize| [(i % width) as u8 & 0xfc, (i / width) as u8 & 0xfc, 0, 255];
        let picture: Vec<u8> = (0..width * height).flat_map(pixel).collect();
        let packed = convert_pixels(&picture, width, height, RGBA, PixelFormat::Dxt1).unwrap();
        let back = convert_pixels(&packed, width, height, PixelFormat::Dxt1, RGBA).unwrap();
        for (i, (a, b)) in picture.iter().zip(&back).enumerate() {
            assert!(a.abs_diff(*b) < 8, "{i}: {a} {b}");
        }
    }

    #[test]
    fn sizes() {
        assert_eq!(data_size(5, 9, PixelFormat::Dxt1), 2 * 3 * 8);
        assert_eq!(data_size(5, 9, PixelFormat::Dxt5), 2 * 3 * 16);
        assert_eq!(data_size(5, 9, PixelFormat::Rgb565), 90);
        assert_eq!(data_size(5, 9, PixelFormat::Unknown), 0);
    }
}
