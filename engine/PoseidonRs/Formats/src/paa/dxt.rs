//! DXT decompression to RGBA8888.

use super::Format;

type Block = [[u8; 4]; 16];

pub(super) const fn block_size(format: Format) -> usize {
    if matches!(format, Format::Dxt1) {
        8
    } else {
        16
    }
}

/// Decompress a `width` x `height` picture. `data` must hold every block. DXT2 is read as DXT3
/// and DXT4 as DXT5: their premultiplied colours are not divided by alpha.
pub(super) fn decompress(data: &[u8], width: usize, height: usize, format: Format) -> Vec<u8> {
    let mut rgba = vec![0; width * height * 4];
    let blocks_wide = width.div_ceil(4);
    for (i, block) in data.chunks_exact(block_size(format)).enumerate() {
        let (left, top) = (i % blocks_wide * 4, i / blocks_wide * 4);
        if top >= height {
            break;
        }
        let pixels = match format {
            Format::Dxt1 => color_block(block, true),
            Format::Dxt2 | Format::Dxt3 => explicit_alpha_block(block),
            _ => interpolated_alpha_block(block),
        };
        for (n, pixel) in pixels.iter().enumerate() {
            let (x, y) = (left + n % 4, top + n / 4);
            if x < width && y < height {
                let at = (y * width + x) * 4;
                rgba[at..at + 4].copy_from_slice(pixel);
            }
        }
    }
    rgba
}

const fn expand_565(c: u16) -> [i32; 3] {
    let (r, g, b) = ((c >> 11) as i32, (c >> 5 & 0x3f) as i32, (c & 0x1f) as i32);
    [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]
}

/// `punch_through` enables the three-colour mode with a transparent fourth entry.
fn color_block(block: &[u8], punch_through: bool) -> Block {
    let c0 = u16::from_le_bytes([block[0], block[1]]);
    let c1 = u16::from_le_bytes([block[2], block[3]]);
    let codes = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    let (a, b) = (expand_565(c0), expand_565(c1));
    let mix = |f: fn(i32, i32) -> i32| {
        [f(a[0], b[0]) as u8, f(a[1], b[1]) as u8, f(a[2], b[2]) as u8, 255]
    };
    let (c2, c3) = if c0 > c1 || !punch_through {
        (mix(|a, b| (2 * a + b + 1) / 3), mix(|a, b| (a + 2 * b + 1) / 3))
    } else {
        (mix(|a, b| (a + b) / 2), [0; 4])
    };
    let colors = [mix(|a, _| a), mix(|_, b| b), c2, c3];
    std::array::from_fn(|i| colors[(codes >> (i * 2) & 3) as usize])
}

fn explicit_alpha_block(block: &[u8]) -> Block {
    let mut pixels = color_block(&block[8..], false);
    for (i, pixel) in pixels.iter_mut().enumerate() {
        pixel[3] = (block[i / 2] >> (i % 2 * 4) & 0xf) * 0x11;
    }
    pixels
}

fn interpolated_alpha_block(block: &[u8]) -> Block {
    let (a0, a1) = (i32::from(block[0]), i32::from(block[1]));
    let alphas: [i32; 8] = std::array::from_fn(|i| {
        let k = i as i32 - 1;
        match i {
            0 => a0,
            1 => a1,
            _ if a0 > a1 => ((7 - k) * a0 + k * a1 + 3) / 7,
            6 => 0,
            7 => 255,
            _ => ((5 - k) * a0 + k * a1 + 2) / 5,
        }
    });
    let codes = block[2..8].iter().rev().fold(0u64, |codes, &b| codes << 8 | u64::from(b));
    let mut pixels = color_block(&block[8..], false);
    for (i, pixel) in pixels.iter_mut().enumerate() {
        pixel[3] = alphas[(codes >> (i * 3) & 7) as usize] as u8;
    }
    pixels
}
