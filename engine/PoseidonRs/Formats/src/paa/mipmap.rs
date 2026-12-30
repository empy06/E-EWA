//! Mipmap generation: `generateMipmaps` and the part of `stb_image_resize2` v2.10 it uses,
//! `stbir_resize_uint8_linear` with `STBIR_RGBA` halving a picture. Byte-exact, which takes the
//! same float operations in the same order.
//!
//! For that call the library always
//! * uses the Mitchell filter with clamped edges on an axis that shrinks, and copies an axis
//!   that is already one pixel long;
//! * carries seven values for each pixel: colour, alpha and colour times alpha. The last three
//!   are filtered so that transparent pixels do not bleed into others; the plain colour is
//!   only used where the result is fully transparent;
//! * collects the inputs for each output ("gather"), because the scale is never below 1/3.
//!
//! Its SIMD and scalar code give the same bits as long as it is built without fused
//! multiply-add, the default. Not ported: everything else in the library.

use super::Image;

const CHANNELS: usize = 7;
type Pixel = [f32; CHANNELS];

/// Below this a value counts as zero: 2^-120.
const SMALL: f32 = 1.0 / (1u128 << 120) as f32;

/// The picture and its smaller versions down to 1 x 1, at most `max_levels` in total. An odd
/// size is halved rounding down.
pub(super) fn mipmaps(image: Image, max_levels: usize) -> Vec<Image> {
    let mut levels = vec![image];
    while levels.len() < max_levels {
        let last = &levels[levels.len() - 1];
        if last.width <= 1 && last.height <= 1 {
            break;
        }
        levels.push(halve(last));
    }
    levels
}

fn halve(image: &Image) -> Image {
    let (width, height) = ((image.width / 2).max(1), (image.height / 2).max(1));
    let horizontal = Axis::new(image.width, width);
    let vertical = Axis::new(image.height, height);
    let rows: Vec<Vec<Pixel>> = image
        .rgba
        .chunks_exact(image.width * 4)
        .map(|row| row.chunks_exact(4).map(load).collect())
        .collect();

    // The order of the two passes shows in the rounding.
    let mut rgba = Vec::with_capacity(width * height * 4);
    if vertical_first(&horizontal, &vertical) {
        for output in &vertical.outputs {
            let row = horizontal.resample_row(&blend_rows(&rows, output));
            rgba.extend(row.iter().flat_map(store));
        }
    } else {
        let rows: Vec<_> = rows.iter().map(|row| horizontal.resample_row(row)).collect();
        for output in &vertical.outputs {
            rgba.extend(blend_rows(&rows, output).iter().flat_map(store));
        }
    }
    Image { width, height, rgba }
}

/// `stbir__decode_uint8_linear_scaled` and `stbir__fancy_alpha_weight_4ch`.
fn load(pixel: &[u8]) -> Pixel {
    let [r, g, b, a] = [0, 1, 2, 3].map(|i| f32::from(pixel[i]) * (1.0 / 255.0));
    [r, g, b, a, r * a, g * a, b * a]
}

/// `stbir__fancy_alpha_unweight_4ch` and `stbir__encode_uint8_linear_scaled`.
fn store(&[r, g, b, a, weighted_r, weighted_g, weighted_b]: &Pixel) -> [u8; 4] {
    let color = if a < SMALL {
        [r, g, b]
    } else {
        let inverse = 1.0 / a;
        [weighted_r * inverse, weighted_g * inverse, weighted_b * inverse]
    };
    // The conversion cuts off what is outside 0..=255.
    [color[0], color[1], color[2], a].map(|value| (0.5 + 255.0 * value) as u8)
}

/// `stbir__vertical_gather_with_N_coeffs`: adds up the rows in order.
fn blend_rows(rows: &[Vec<Pixel>], output: &Output) -> Vec<Pixel> {
    let inputs = rows[output.first..].iter().zip(&output.weights);
    let mut sum = vec![[0.0; CHANNELS]; rows[0].len()];
    for (row, &weight) in inputs {
        for (sum, pixel) in sum.iter_mut().zip(row) {
            add_weighted(sum, pixel, weight);
        }
    }
    sum
}

fn add_weighted(sum: &mut Pixel, pixel: &Pixel, weight: f32) {
    for (sum, value) in sum.iter_mut().zip(pixel) {
        *sum += value * weight;
    }
}

/// `stbir__should_do_vertical_first`: which order costs less according to weights that were
/// fitted to measurements.
fn vertical_first(horizontal: &Axis, vertical: &Axis) -> bool {
    // The rows of `stbir__compute_weights` for seven channels that a reduction can reach.
    let weights = if vertical.outputs.len() > 4 && horizontal.outputs.len() > 4 {
        [0.0625, 0.8125, 0.0625, 0.59375]
    } else if vertical.outputs.len() < horizontal.outputs.len() {
        [0.0625, 0.125, 0.0, 1.0]
    } else {
        [0.0, 1.0, 0.03125, 0.34375]
    };
    let (h, v) = (horizontal.filter_width as f32, vertical.filter_width as f32);
    let horizontal_cost: f32 = h * weights[0] + horizontal.scale * v * weights[1];
    let vertical_cost = v * weights[2] + vertical.scale * h * weights[3];
    vertical_cost <= horizontal_cost
}

/// Which inputs make up one output pixel.
#[derive(Clone)]
struct Output {
    first: usize,
    weights: Vec<f32>,
}

struct Axis {
    scale: f32,
    filter_width: usize,
    /// The largest number of weights any output has.
    widest: usize,
    outputs: Vec<Output>,
    /// `outputs` as the horizontal pass uses them.
    packed: Vec<Output>,
}

/// An output while its weights are computed: inputs can lie outside the picture.
struct Gathered {
    first: i32,
    weights: Vec<f32>,
}

impl Axis {
    /// `stbir__set_sampler` and `stbir__calculate_filters`.
    fn new(input_size: usize, output_size: usize) -> Self {
        if input_size == 1 {
            let outputs = vec![Output { first: 0, weights: vec![1.0] }];
            let packed = outputs.clone();
            return Self { scale: 1.0, filter_width: 1, widest: 1, outputs, packed };
        }
        let exact_scale = output_size as f64 / input_size as f64;
        let scale = exact_scale as f32;
        let filter_width = (4.0 / scale).ceil() as usize;
        let mut gathered = gather(input_size, output_size, exact_scale, filter_width);
        gathered.iter_mut().for_each(normalize);

        // The weights repeat with the numerator of the scale as period.
        let (numerator, denominator) = as_fraction(exact_scale, output_size as u64);
        let known = gathered.len();
        for i in known..output_size {
            let source = &gathered[i - numerator];
            let next = Gathered {
                first: source.first + denominator as i32,
                weights: source.weights.clone(),
            };
            gathered.push(next);
        }

        let outputs: Vec<_> =
            gathered.into_iter().map(|output| clamp_edges(output, input_size)).collect();
        let widest = outputs.iter().map(|output| output.weights.len()).max().unwrap_or(0);
        let packed = outputs.iter().map(|output| pack(output, widest, input_size)).collect();
        Self { scale, filter_width, widest, outputs, packed }
    }

    /// `stbir__horizontal_gather_7_channels_with_N_coeffs`: from four weights on, even and odd
    /// inputs are added up separately.
    fn resample_row(&self, row: &[Pixel]) -> Vec<Pixel> {
        let resample = |output: &Output| {
            let mut sums = [[0.0; CHANNELS]; 2];
            let inputs = row[output.first..].iter().zip(&output.weights);
            for (i, (pixel, &weight)) in inputs.enumerate() {
                let sum = if self.widest < 4 { 0 } else { i % 2 };
                add_weighted(&mut sums[sum], pixel, weight);
            }
            std::array::from_fn(|channel| sums[0][channel] + sums[1][channel])
        };
        self.packed.iter().map(resample).collect()
    }
}

/// `stbir__filter_mitchell`.
fn mitchell(x: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        (16.0 + x * x * (21.0 * x - 36.0)) / 18.0
    } else if x < 2.0 {
        (32.0 + x * (-60.0 + x * (36.0 - 7.0 * x))) / 18.0
    } else {
        0.0
    }
}

/// `stbir__calculate_coefficients_for_gather_downsample`: spread each input over the outputs
/// it reaches. Gives only the first period of the weights.
fn gather(
    input_size: usize,
    output_size: usize,
    exact_scale: f64,
    filter_width: usize,
) -> Vec<Gathered> {
    let scale = exact_scale as f32;
    let radius = 2.0 * (1.0 / exact_scale) as f32;
    let period = as_fraction(exact_scale, output_size as u64).0.min(output_size) as i32;
    let margin = (filter_width / 2) as i32;
    let mut outputs: Vec<Gathered> = Vec::with_capacity(output_size);
    for input in -margin..input_size as i32 + margin {
        let center = input as f32 + 0.5;
        let first = ((center - radius) * scale + 0.5).floor().max(0.0) as i32;
        let last = (((center + radius) * scale - 0.5).floor() as i32).min(output_size as i32 - 1);
        if first > last {
            continue;
        }
        if first >= period {
            break;
        }
        for output in first..=last.min(period - 1) {
            let mut weight = mitchell(output as f32 + 0.5 - center * scale) * scale;
            if weight.abs() < SMALL {
                weight = 0.0;
            }
            match outputs.get_mut(output as usize) {
                None => outputs.push(Gathered { first: input, weights: vec![weight] }),
                Some(output) => {
                    // A leading zero is dropped.
                    if output.weights[0] == 0.0 {
                        output.first = input;
                        output.weights.clear();
                    }
                    output.weights.push(weight);
                }
            }
        }
    }
    outputs
}

/// Make the weights add up to one.
fn normalize(output: &mut Gathered) {
    let total: f64 = output.weights.iter().map(|&weight| f64::from(weight)).sum();
    if total != 1.0 {
        let factor = 1.0 / total;
        for weight in &mut output.weights {
            *weight = (f64::from(*weight) * factor) as f32;
        }
    }
}

/// `stbir__double_to_rational` for a scale up to 1: numerator and denominator, the numerator
/// being at most `limit`.
fn as_fraction(value: f64, limit: u64) -> (usize, usize) {
    let (mut top, mut bottom) = ((value * f64::from(1 << 25)) as u64, 1u64 << 25);
    let (mut last_numerator, mut last_denominator) = (0, 1);
    let (mut numerator, mut denominator) = (1, 0);
    while numerator < limit {
        if denominator != 0 {
            let error = numerator as f64 / denominator as f64 - value;
            if error.abs() < 1.0 / f64::from(1 << 24) {
                return (numerator as usize, denominator as usize);
            }
        }
        if bottom == 0 {
            break;
        }
        let quotient = top / bottom;
        (top, bottom) = (bottom, top % bottom);
        (last_denominator, denominator) = (denominator, quotient * denominator + last_denominator);
        (last_numerator, numerator) = (numerator, quotient * numerator + last_numerator);
    }
    (limit as usize, (limit as f64 / value + 0.5) as usize)
}

/// `stbir__cleanup_gathered_coefficients`: give the weights of inputs outside the picture to
/// the pixels at its edges. The order of the additions matters.
fn clamp_edges(output: Gathered, input_size: usize) -> Output {
    let Gathered { first, mut weights } = output;
    let last_input = input_size as i32 - 1;
    let inside = (last_input - first + 1).min(weights.len() as i32) as usize;
    for i in inside..weights.len() {
        weights[inside - 1] += weights[i];
    }
    weights.truncate(inside);

    let before = (-first).max(0) as usize;
    for i in (0..before).rev() {
        weights[before] += weights[i];
    }
    weights.drain(..before);
    let used = weights.iter().rposition(|&weight| weight != 0.0).map_or(0, |last| last + 1);
    weights.truncate(used);
    Output { first: first.max(0) as usize, weights }
}

/// `stbir__pack_coefficients`: the library always reads `widest` inputs. Near the right edge
/// it therefore starts further left, with leading zeros, and that decides which inputs are
/// even and which are odd.
fn pack(output: &Output, widest: usize, input_size: usize) -> Output {
    let shift = (output.first + widest).saturating_sub(input_size);
    let mut weights = vec![0.0; shift];
    weights.extend(&output.weights);
    Output { first: output.first - shift, weights }
}
