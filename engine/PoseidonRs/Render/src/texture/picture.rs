use super::TextureFormat;

/// How many levels a picture has as a texture: `TextureSourceJPEG::InitFromMemory`. They end
/// before a side gets shorter than 4 pixels, but there is always one. `None` if a side is not a
/// power of two.
pub fn picture_level_count(width: i32, height: i32) -> Option<u32> {
    let is_power = |side: i32| u32::try_from(side).is_ok_and(u32::is_power_of_two);
    if !is_power(width) || !is_power(height) {
        return None;
    }
    let steps = width.min(height).ilog2();
    Some(steps.saturating_sub(1).max(1))
}

/// The average colour of RGBA pixels as ARGB8888, or black if there are none.
pub fn picture_average(rgba: &[u8]) -> u32 {
    let mut sums = [0u64; 4];
    let pixels = rgba.chunks_exact(4);
    let count = pixels.len() as u64;
    if count == 0 {
        return 0xff00_0000;
    }
    for pixel in pixels {
        sums.iter_mut().zip(pixel).for_each(|(sum, &byte)| *sum += u64::from(byte));
    }
    let [r, g, b, a] = sums.map(|sum| (sum / count) as u32);
    a << 24 | r << 16 | g << 8 | b
}

/// RGBA pixels as an opaque texture: the end of `TextureSourceJPEG::GetMipmapData`. Rows are not
/// padded, although `PacLevelMem` can want that. `None` if the format is not supported.
pub fn picture_to_texture(rgba: &[u8], format: TextureFormat) -> Option<Vec<u8>> {
    let words = |word: fn([u16; 3]) -> u16| {
        let pixels = rgba.chunks_exact(4).map(|p| [p[0], p[1], p[2]].map(u16::from));
        pixels.flat_map(|pixel| word(pixel).to_le_bytes()).collect()
    };
    Some(match format {
        TextureFormat::Argb1555 => words(|[r, g, b]| 0x8000 | r >> 3 << 10 | g >> 3 << 5 | b >> 3),
        TextureFormat::Rgb565 => words(|[r, g, b]| r >> 3 << 11 | g >> 2 << 5 | b >> 3),
        TextureFormat::Argb8888 => {
            rgba.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 0xff]).collect()
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels() {
        let count = picture_level_count;
        assert_eq!([count(32, 32), count(64, 8), count(8, 4)], [Some(4), Some(2), Some(1)]);
        assert_eq!([count(1, 1), count(2, 1024), count(16, 1)], [Some(1); 3]);
        assert_eq!([count(33, 32), count(32, 0), count(-4, 4), count(4, i32::MIN)], [None; 4]);
    }

    #[test]
    fn colors() {
        assert_eq!(picture_average(&[1, 2, 3, 255, 4, 2, 9, 0]), 0x7f02_0206);
        assert_eq!(picture_average(&[]), 0xff00_0000);
        let texture = |format| picture_to_texture(&[0xf8, 0x84, 0x12, 7], format);
        assert_eq!(texture(TextureFormat::Argb1555), Some(vec![0x02, 0xfe]));
        assert_eq!(texture(TextureFormat::Rgb565), Some(vec![0x22, 0xfc]));
        assert_eq!(texture(TextureFormat::Argb8888), Some(vec![0x12, 0x84, 0xf8, 0xff]));
        assert_eq!(texture(TextureFormat::Ai88), None);
    }
}
