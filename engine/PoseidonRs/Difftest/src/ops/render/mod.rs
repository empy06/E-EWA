//! Comparisons of `poseidon-render`; the C++ side is in `oracle/ops/render*.cpp`.
//!
//! Inputs are scripts: bytes that both sides read as a list of steps with their numbers.

use crate::dump::Dump;
use crate::mutate::Rng;

use super::{no_setup, Op};

mod clip;
mod frame;
mod pass;
mod shadow;
mod sizes;

mod light;
mod math;
mod mesh;
mod scene;
mod shape;
mod shape_body;
mod shape_load;
mod shape_split;
mod table;
// Pictures and text (G4).
mod image;
mod text;
mod texture;
mod texture_names;

pub const OPS: &[Op] = &[
    shadow::SHADOW,
    pass::PASS,
    frame::FRAME,
    sizes::SIZES,
    clip::CLIP,
    math::MATH,
    mesh::MESH,
    light::LIGHT,
    table::TABLE,
    shape::SHAPE,
    shape_body::SHAPE_BODY,
    shape_load::SHAPE_LOAD,
    shape_split::SHAPE_SPLIT,
    // Pictures and text (G4).
    image::IMAGE,
    image::DDS,
    image::PAA_DDS,
    image::PAC_DDS,
    texture::PAA,
    texture::PAC,
    texture::PIXELS,
    texture_names::NAMES,
    texture_names::PICTURES,
    text::TEXT,
    text::FONT_NAMES,
];

/// Reads a script, or writes one: with `recorded`, every number asked for is made up and kept.
/// The counterpart of `Script` in `render.hpp`.
struct Script<'a> {
    rest: &'a [u8],
    recorded: Option<(Rng, Vec<u8>)>,
}

impl Script<'_> {
    fn number(&mut self, make: impl FnOnce(&mut Rng) -> u32, size: usize) -> u32 {
        let mut bytes = [0; 4];
        if let Some((rng, script)) = &mut self.recorded {
            bytes = make(rng).to_le_bytes();
            script.extend(&bytes[..size]);
        } else {
            // What is missing at the end counts as 0.
            let (now, rest) = self.rest.split_at(size.min(self.rest.len()));
            bytes[..now.len()].copy_from_slice(now);
            self.rest = rest;
        }
        u32::from_le_bytes(bytes)
    }

    /// Below `limit`, which is at most 256.
    fn choice(&mut self, limit: u32) -> usize {
        ((self.number(|rng| rng.below(limit as usize) as u32, 1) & 0xff) % limit) as usize
    }

    fn flag(&mut self) -> bool {
        self.choice(2) == 1
    }

    /// Mostly between `low` and `high`.
    fn int(&mut self, low: i32, high: i32) -> i32 {
        let make = |rng: &mut Rng| match rng.below(40) {
            0 => [i32::MIN, i32::MIN + 1, -1, 0, 1, i32::MAX - 1, i32::MAX][rng.below(7)],
            _ => low + rng.below((i64::from(high) - i64::from(low) + 1) as usize) as i32,
        };
        self.number(|rng| make(rng) as u32, 4) as i32
    }

    /// Flags.
    fn bits(&mut self) -> u32 {
        // Few of them, some of them and many of them.
        self.number(
            |rng| match rng.below(4) {
                0 => 0,
                1 => 1 << rng.below(32),
                2 => (rng.next() & rng.next() & rng.next()) as u32,
                _ => rng.next() as u32,
            },
            4,
        )
    }

    /// Mostly between `low` and `high`, sometimes one of them.
    fn float(&mut self, low: f32, high: f32) -> f32 {
        const ODD: [f32; 12] = [
            0.0,
            -0.0,
            1.0,
            -1.0,
            0.5,
            1e-6,
            1e-22,
            3e9,
            1e30,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
        ];
        let make = |rng: &mut Rng| match rng.below(100) {
            0 => ODD[rng.below(ODD.len())],
            1..=3 => low,
            4..=6 => high,
            7..=9 => 0.0,
            10..=19 => (low + (high - low) * rng.below(257) as f32 / 256.0).round(),
            _ => low + (high - low) * (rng.below(1 << 24) as f32 / (1 << 24) as f32),
        };
        f32::from_bits(self.number(|rng| make(rng).to_bits(), 4))
    }

    /// Mostly up to `near` away from 0, sometimes up to `far`.
    fn coordinate(&mut self, near: f32, far: f32) -> f32 {
        let make = |rng: &mut Rng| {
            let reach = if rng.below(8) == 0 { far } else { near };
            reach * (rng.below(1 << 24) as f32 / (1 << 23) as f32 - 1.0)
        };
        f32::from_bits(self.number(|rng| make(rng).to_bits(), 4))
    }

    fn floats<const N: usize>(&mut self, low: f32, high: f32) -> [f32; N] {
        std::array::from_fn(|_| self.float(low, high))
    }

    fn more(&self) -> bool {
        self.recorded.is_some() || !self.rest.is_empty()
    }
}

/// Dumps results of arithmetic. Which sign and which bits a computed NaN has depends in both
/// languages on the order in which the compiler puts the operands of `+` and `*`, so all of them
/// are written alike. Everything else is compared bit for bit.
fn computed(out: &mut Dump, key: &str, values: &[f32]) {
    let alike = |&value: &f32| if value.is_nan() { f32::from_bits(0x7fc0_0000) } else { value };
    out.floats(key, &values.iter().map(alike).collect::<Vec<_>>());
}

fn ints<T: Into<i64>>(out: &mut Dump, key: &str, values: impl IntoIterator<Item = T>) {
    values.into_iter().for_each(|value| out.int(key, value));
}

/// Both sides stop after this many steps.
const MAX_STEPS: usize = 64;

fn play(script: &[u8], out: &mut Dump, mut step: impl FnMut(&mut Script, &mut Dump)) {
    let mut script = Script { rest: script, recorded: None };
    for _ in 0..MAX_STEPS {
        if script.more() {
            step(&mut script, out);
        }
    }
}

/// `count` scripts of `steps` steps with made up numbers.
fn record(count: u64, steps: usize, mut step: impl FnMut(&mut Script, &mut Dump)) -> Vec<Vec<u8>> {
    (1..=count)
        .map(|seed| {
            let rng = Rng::new(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let mut script = Script { rest: &[], recorded: Some((rng, Vec::new())) };
            (0..steps).for_each(|_| step(&mut script, &mut Dump::default()));
            script.recorded.expect("a recorded script stays one").1
        })
        .collect()
}
