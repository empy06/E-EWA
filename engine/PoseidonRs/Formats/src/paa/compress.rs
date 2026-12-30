//! The original texture tool's DXT compressor: `DXTCompressor.cpp`. Byte-exact.
//!
//! C++ adds up errors in `double`, but they are sums of integers below 2^27, so integers give
//! the same comparisons.

/// Red, green, blue, alpha.
type Rgba = [u8; 4];
type Rgb = [i32; 3];

/// Size of a compressed picture. Partial blocks at the edges count in full.
pub const fn compressed_size(width: usize, height: usize, is_dxt1: bool) -> usize {
    width.div_ceil(4) * height.div_ceil(4) * if is_dxt1 { 8 } else { 16 }
}

/// Compress to DXT1. Pixels with alpha below 128 become transparent.
///
/// Blocks that stick out of the picture are filled up with transparent black, so in a picture
/// whose size is not a multiple of 4 they use the transparent mode even if it is opaque.
///
/// Panics if `rgba` is shorter than `width * height * 4`, as do the other two.
pub fn compress_dxt1(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
    blocks(rgba, width, height).flat_map(|pixels| color_block(&pixels, false)).collect()
}

/// Compress to DXT3, with four bits of alpha for each pixel.
pub fn compress_dxt3(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
    blocks(rgba, width, height)
        .flat_map(|pixels| [explicit_alpha(&pixels), color_block(&pixels, true)].concat())
        .collect()
}

/// Compress to DXT5, with alpha interpolated between two values for each block.
pub fn compress_dxt5(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
    blocks(rgba, width, height)
        .flat_map(|pixels| [interpolated_alpha(&pixels), color_block(&pixels, true)].concat())
        .collect()
}

fn blocks(rgba: &[u8], width: usize, height: usize) -> impl Iterator<Item = [Rgba; 16]> + '_ {
    assert!(rgba.len() >= width * height * 4, "pixel buffer too short");
    let origins =
        (0..height).step_by(4).flat_map(move |y| (0..width).step_by(4).map(move |x| (x, y)));
    origins.map(move |(left, top)| {
        std::array::from_fn(|i| {
            let (x, y) = (left + i % 4, top + i / 4);
            if x < width && y < height {
                let at = (y * width + x) * 4;
                [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
            } else {
                [0; 4]
            }
        })
    })
}

/// Change a colour component from one number of bits to another.
fn convert_bits(x: i32, from_max: f32, to_max: f32) -> i32 {
    to_int(x as f32 * (to_max / from_max))
}

fn to_int(x: f32) -> i32 {
    (x + 0.5) as i32
}

fn to_565([r, g, b]: Rgb) -> u16 {
    let r = convert_bits(r, 255.0, 31.0);
    let g = convert_bits(g, 255.0, 63.0);
    let b = convert_bits(b, 255.0, 31.0);
    (r << 11 | g << 5 | b) as u16
}

fn from_565(c: u16) -> Rgb {
    let c = i32::from(c);
    [
        convert_bits(c >> 11, 31.0, 255.0),
        convert_bits(c >> 5 & 0x3f, 63.0, 255.0),
        convert_bits(c & 0x1f, 31.0, 255.0),
    ]
}

const EYE: Rgb = [5, 9, 2];

fn distance(a: Rgb, b: Rgb) -> i32 {
    (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i]) * EYE[i] * EYE[i]).sum()
}

fn rgb(pixel: Rgba) -> Rgb {
    [pixel[0].into(), pixel[1].into(), pixel[2].into()]
}

/// Values with how often they occur, in order of first appearance.
struct Counts<T>(Vec<(T, i32)>);

impl<T: PartialEq> Counts<T> {
    fn add(&mut self, value: T, count: i32) {
        match self.0.iter_mut().find(|(known, _)| *known == value) {
            Some((_, n)) => *n += count,
            None => self.0.push((value, count)),
        }
    }

    /// Most frequent first. The order of equally frequent values shows in the output. C++
    /// leaves it to `qsort`, which keeps their order in glibc but need not elsewhere.
    fn sort(&mut self) {
        self.0.sort_by_key(|&(_, count)| -count);
    }
}

/// The two ends of a line through the average hue, from the darkest to the brightest colour.
fn heuristic_ends(colors: &[(Rgba, i32)]) -> (u16, u16) {
    let mut sum = [0; 3];
    let (mut darkest, mut brightest) = (i32::MAX, 0);
    for &(color, count) in colors {
        let color = rgb(color);
        for i in 0..3 {
            sum[i] += color[i] * count;
        }
        let brightness = (0..3).map(|i| color[i] * EYE[i]).sum();
        darkest = darkest.min(brightness);
        brightest = brightest.max(brightness);
    }
    // C++ has a second attempt for a black sum that looks at colours with a count of zero.
    // There are none.
    let mut total = sum[0] as f32 * 5.0 + sum[1] as f32 * 9.0 + sum[2] as f32 * 2.0;
    if f64::from(total) <= 0.1 {
        total = 0.1;
    }
    let end = |brightness: i32| {
        let factor = brightness as f32 / total;
        to_565(sum.map(|component| to_int(factor * component as f32).clamp(0, 255)))
    };
    (end(darkest), end(brightest))
}

/// `x / 3` rounded to nearest. The decoder rounds the colours, not their difference, so the
/// two can disagree by one.
const fn third(x: i32) -> i32 {
    if x >= 0 {
        (x + 1) / 3
    } else {
        -((1 - x) / 3)
    }
}

struct Search<'a> {
    colors: &'a [(Rgba, i32)],
    error: i32,
    ends: (u16, u16),
}

impl Search<'_> {
    /// Four colours: the first end must not be smaller. If the ends are equal the block is
    /// read as three colours.
    fn try_opaque(&mut self, a: u16, b: u16) {
        let ends = (a.max(b), a.min(b));
        self.keep_if_better(ends, &opaque_colors(ends));
    }

    /// Three colours and transparency: the first end must not be greater.
    fn try_transparent(&mut self, a: u16, b: u16) {
        let ends = (a.min(b), a.max(b));
        self.keep_if_better(ends, &transparent_colors(ends));
    }

    fn keep_if_better(&mut self, ends: (u16, u16), palette: &[Rgb]) {
        let mut error = 0;
        for &(color, count) in self.colors {
            let color = rgb(color);
            let nearest = palette.iter().map(|&p| distance(p, color)).min().unwrap_or(0);
            error += nearest * count;
            if error >= self.error {
                return;
            }
        }
        (self.error, self.ends) = (error, ends);
    }
}

fn opaque_colors((c0, c1): (u16, u16)) -> [Rgb; 4] {
    let (a, b) = (from_565(c0), from_565(c1));
    let step: Rgb = std::array::from_fn(|i| third(b[i] - a[i]));
    [a, b, std::array::from_fn(|i| a[i] + step[i]), std::array::from_fn(|i| b[i] - step[i])]
}

fn transparent_colors((c0, c1): (u16, u16)) -> [Rgb; 3] {
    let (a, b) = (from_565(c0), from_565(c1));
    [a, b, std::array::from_fn(|i| (a[i] + b[i]) >> 1)]
}

/// Compress the colours of a block. With `ignore_alpha` transparent pixels count like others
/// and the transparent mode is not used.
fn color_block(pixels: &[Rgba; 16], ignore_alpha: bool) -> [u8; 8] {
    let is_clear = |pixel: Rgba| !ignore_alpha && pixel[3] < 128;
    let transparent = pixels.iter().any(|&pixel| is_clear(pixel));
    // Alpha takes part in the comparison, even when it is ignored otherwise.
    let mut colors = Counts(Vec::with_capacity(16));
    for &pixel in pixels.iter().filter(|&&pixel| !is_clear(pixel)) {
        colors.add(pixel, 1);
    }

    let (c0, c1) = if colors.0.is_empty() {
        let (a, b) = heuristic_ends(&[(pixels[0], 1)]);
        (a.min(b), a.max(b))
    } else {
        colors.sort();
        best_ends(&colors.0, transparent, ignore_alpha)
    };

    let four;
    let three;
    let palette: &[Rgb] = if c0 > c1 {
        four = opaque_colors((c0, c1));
        &four
    } else {
        three = transparent_colors((c0, c1));
        &three
    };
    let mut codes = 0u32;
    for (i, &pixel) in pixels.iter().enumerate() {
        let code = if is_clear(pixel) {
            3
        } else {
            let color = rgb(pixel);
            nearest(palette.iter().map(|&p| distance(p, color)))
        };
        codes |= (code as u32) << (i * 2);
    }
    let mut block = [0; 8];
    block[..2].copy_from_slice(&c0.to_le_bytes());
    block[2..4].copy_from_slice(&c1.to_le_bytes());
    block[4..].copy_from_slice(&codes.to_le_bytes());
    block
}

/// Index of the first smallest value.
fn nearest(distances: impl Iterator<Item = i32>) -> usize {
    distances.enumerate().min_by_key(|&(_, distance)| distance).map_or(0, |(i, _)| i)
}

/// Try the heuristic, then every pair of colours in the block, then the surroundings of the
/// best pair. The first of several equally good ones wins.
fn best_ends(colors: &[(Rgba, i32)], transparent: bool, ignore_alpha: bool) -> (u16, u16) {
    let mut search = Search { colors, error: i32::MAX, ends: (0, 0) };
    let try_both = |search: &mut Search<'_>, a, b| {
        if !transparent {
            search.try_opaque(a, b);
        }
        // Sometimes three colours fit better even without transparency.
        if !ignore_alpha {
            search.try_transparent(a, b);
        }
    };

    let (a, b) = heuristic_ends(colors);
    if transparent {
        search.try_transparent(a, b);
    } else {
        search.try_opaque(a, b);
    }

    let mut exact = Counts(Vec::with_capacity(16));
    for &(color, count) in colors {
        exact.add(to_565(rgb(color)), count);
    }
    exact.sort();
    'pairs: for i in 0..exact.0.len() {
        for j in 0..=i {
            if search.error == 0 {
                break 'pairs;
            }
            try_both(&mut search, exact.0[i].0, exact.0[j].0);
        }
    }
    if search.error == 0 {
        return search.ends;
    }

    // Widen the range of each component by one step at either end.
    let (c0, c1) = search.ends;
    let split = |c: u16| [i32::from(c >> 11), i32::from(c >> 5 & 0x3f), i32::from(c & 0x1f)];
    let (a, b) = (split(c0), split(c1));
    let ranges: [_; 3] = std::array::from_fn(|i| {
        let max = [0x1f, 0x3f, 0x1f][i];
        let (a, b) = (a[i], b[i]);
        if a > b {
            (a..=(a + 1).min(max), (b - 1).max(0)..=b)
        } else {
            ((a - 1).max(0)..=a, b..=(b + 1).min(max))
        }
    });
    let [(r0, r1), (g0, g1), (b0, b1)] = ranges;
    let second = all_colors(r1, g1, b1);
    for c0 in all_colors(r0, g0, b0) {
        for &c1 in &second {
            try_both(&mut search, c0, c1);
        }
    }
    search.ends
}

type Range = std::ops::RangeInclusive<i32>;

fn all_colors(r: Range, g: Range, b: Range) -> Vec<u16> {
    let mut colors = Vec::with_capacity(8);
    for r in r {
        for g in g.clone() {
            for b in b.clone() {
                colors.push((r << 11 | g << 5 | b) as u16);
            }
        }
    }
    colors
}

fn explicit_alpha(pixels: &[Rgba; 16]) -> [u8; 8] {
    std::array::from_fn(|i| pixels[i * 2][3] >> 4 | pixels[i * 2 + 1][3] & 0xf0)
}

/// The eight alpha values that ends `a0` and `a1` stand for. The integer division of the
/// decoder is a float multiplication here.
fn alpha_steps(a0: i32, a1: i32, eight: bool) -> [i32; 8] {
    std::array::from_fn(|i| {
        let k = i as i32 - 1;
        match i {
            0 => a0,
            1 => a1,
            _ if eight => (((7 - k) * a0 + k * a1 + 3) as f32 * (1.0 / 7.0)) as i32,
            6 => 0,
            7 => 255,
            _ => (((5 - k) * a0 + k * a1 + 2) as f32 * (1.0 / 5.0)) as i32,
        }
    })
}

fn interpolated_alpha(pixels: &[Rgba; 16]) -> [u8; 8] {
    let mut alphas = Counts(Vec::with_capacity(16));
    for pixel in pixels {
        alphas.add(i32::from(pixel[3]), 1);
    }
    let mut alphas = alphas.0;
    alphas.sort_by_key(|&(alpha, _)| -alpha);

    let mut best = (alphas[alphas.len() - 1].0, alphas[0].0);
    let mut best_error = i32::MAX;
    'pairs: for end in (2..=alphas.len()).rev() {
        for start in 0..=end - 2 {
            let (high, low) = (alphas[start].0, alphas[end - 1].0);
            for (a0, a1) in [(high, low), (low, high)] {
                let steps = alpha_steps(a0, a1, a0 > a1);
                let error = alphas
                    .iter()
                    .map(|&(a, count)| {
                        steps.iter().map(|&s| (s - a).abs()).min().unwrap_or(0) * count
                    })
                    .sum();
                if error < best_error {
                    (best, best_error) = ((a0, a1), error);
                }
            }
            if best_error == 0 {
                break 'pairs;
            }
        }
    }

    let (a0, a1) = best;
    let steps = alpha_steps(a0, a1, a0 > a1);
    let mut codes = 0u64;
    for (i, pixel) in pixels.iter().enumerate() {
        let alpha = i32::from(pixel[3]);
        codes |= (nearest(steps.iter().map(|&s| (s - alpha).abs())) as u64) << (i * 3);
    }
    (codes << 16 | (a1 << 8 | a0) as u64).to_le_bytes()
}
