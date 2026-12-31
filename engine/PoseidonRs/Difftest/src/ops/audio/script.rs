//! Reading an input as a script; the counterpart of `oracle/ops/audio_script.hpp`.

use crate::mutate::Rng;

/// Reads steps and their numbers from the bytes of an input. Gives zeros when they run out.
pub struct Script<'a> {
    data: &'a [u8],
}

impl<'a> Script<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    pub fn done(&self) -> bool {
        self.data.is_empty()
    }

    pub fn byte(&mut self) -> i32 {
        let Some((&first, rest)) = self.data.split_first() else { return 0 };
        self.data = rest;
        first.into()
    }

    pub fn flag(&mut self) -> bool {
        self.byte() % 2 != 0
    }

    pub fn below(&mut self, limit: i32) -> i32 {
        self.byte() % limit
    }

    pub fn bits(&mut self) -> u32 {
        (0..4).fold(0, |bits, i| bits | (self.byte() as u32) << (8 * i))
    }

    /// Mostly plain numbers that are often equal, sometimes anything at all.
    pub fn float(&mut self) -> f32 {
        const ODD: [f32; 16] = [
            0.0, -0.0, 1.0, -1.0, 1e-9, 1e-8, 1e-20, 1e30, 100.0, 0.01, 2.5, 10.0, 1e6, 3e9, 0.1,
            -100.0,
        ];
        let kind = self.byte();
        match kind {
            0..=15 => ODD[kind as usize],
            16..=23 => {
                let value = f32::from_bits(self.bits());
                if value.is_nan() {
                    0.5
                } else {
                    value
                }
            }
            _ => (kind - 24) as f32 / 64.0,
        }
    }
}

/// The bits of a number. Which NaN comes out of a calculation is up to the compiler.
pub fn hex(value: f32) -> String {
    let bits = if value.is_nan() { 0x7fc0_0000 } else { value.to_bits() };
    format!("{bits:08x}")
}

/// Random scripts of these lengths. The bytes of some come from a small range, so that what
/// needs several equal numbers happens too.
pub fn random(lengths: &[usize]) -> Vec<Vec<u8>> {
    let make = |(i, &length): (usize, &usize)| {
        let mut rng = Rng::new((i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let narrow = i % 3 == 1;
        (0..length).map(|_| if narrow { rng.below(64) as u8 } else { rng.next() as u8 }).collect()
    };
    lengths.iter().enumerate().map(make).collect()
}
