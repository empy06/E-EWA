//! Comparisons of `poseidon-input`; the C++ side is in `oracle/ops/input*.cpp`.
//!
//! The input of each op is a script: bytes that are read as steps with their numbers. Both sides
//! take the same steps and describe the state after each.

use std::path::Path;

use super::{no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

mod actions;
mod devices;
mod menus;
mod pad;
mod viewer;

pub const OPS: &[Op] = &[
    op("input_keyboard", devices::keyboard),
    op("input_mouse", devices::mouse),
    op("input_small", devices::small),
    op("input_pad", pad::pad),
    op("input_actions", actions::actions),
    op("input_bindings", actions::bindings),
    op("input_menus", menus::menus),
    op("input_viewer", viewer::viewer),
];

const fn op(name: &'static str, run: fn(&Path, &[u8], &mut Dump)) -> Op {
    Op { name, extension: "bin", seeds: scripts, prepare: no_setup, run }
}

/// Random steps. As a number takes few bytes, all steps come up, in all orders.
fn scripts() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut rng = Rng::new(0x5c21);
    let sizes = [40, 200, 200, 600, 600, 1500, 1500, 4000];
    Ok(sizes.iter().map(|&size| (0..size).map(|_| rng.next() as u8).collect()).collect())
}

/// Keep in step with `oracle/ops/input_script.hpp`. Behind the end, all bytes are 0.
struct Script<'a>(&'a [u8]);

impl Script<'_> {
    fn done(&self) -> bool {
        self.0.is_empty()
    }

    fn byte(&mut self) -> u8 {
        let Some((&byte, rest)) = self.0.split_first() else { return 0 };
        self.0 = rest;
        byte
    }

    fn flag(&mut self) -> bool {
        self.byte() & 1 != 0
    }

    fn below(&mut self, count: u8) -> i32 {
        (self.byte() % count).into()
    }

    /// Milliseconds, often close to one of the limits that the game has.
    fn passed(&mut self) -> i32 {
        const LIMITS: [i32; 12] = [99, 100, 101, 199, 200, 201, 399, 400, 401, 50, 1, 0];
        let byte = self.byte();
        if byte < 160 {
            byte.into()
        } else {
            LIMITS[usize::from(byte) % 12]
        }
    }

    fn short(&mut self) -> i16 {
        i16::from_le_bytes([self.byte(), self.byte()])
    }

    fn int(&mut self) -> i32 {
        i32::from_le_bytes([self.byte(), self.byte(), self.byte(), self.byte()])
    }

    /// From -4 to 4.
    fn unit(&mut self) -> f32 {
        f32::from(self.short()) / 8192.0
    }

    /// Mostly like [`unit`](Self::unit), sometimes any number that is finite.
    fn number(&mut self) -> f32 {
        if self.below(8) != 0 {
            return self.unit();
        }
        let value = f32::from_bits(self.int() as u32);
        if value.is_finite() {
            value
        } else {
            0.0
        }
    }
}

/// Bits in an integer, the first one lowest.
fn bits(flags: &[bool]) -> i32 {
    flags.iter().rev().fold(0, |bits, &flag| bits << 1 | i32::from(flag))
}
