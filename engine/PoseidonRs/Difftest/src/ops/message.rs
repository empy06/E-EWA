//! Comparisons of `poseidon_net::message`; the C++ side is in `oracle/ops/message*.cpp`.
//!
//! The input of each op is a script: bytes that are read as values, formats and damage. Both
//! sides make the same messages of it.

use std::fmt::Write;
use std::path::Path;

use poseidon_core::math::{Matrix3, Vector3};
use poseidon_net::message::{Id, Problem};

use super::{no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

mod single;
mod whole;

pub const OPS: &[Op] = &[
    Op {
        name: "message_formats",
        extension: "bin",
        seeds: || Ok(vec![Vec::new()]),
        prepare: no_setup,
        run: whole::formats,
    },
    op("message_game", whole::game),
    op("message_any", whole::any),
    op("message_packet", whole::packet),
    op("message_bytes", whole::bytes),
    op("message_single", single::values),
    Op {
        name: "message_names",
        extension: "bin",
        seeds: || Ok(vec![Vec::new()]),
        prepare: no_setup,
        run: single::names,
    },
    op("message_rotation", single::rotation),
    op("message_crc", single::checksum),
    op("message_bounds", single::bounds),
];

const fn op(name: &'static str, run: fn(&Path, &[u8], &mut Dump)) -> Op {
    Op { name, extension: "bin", seeds: scripts, prepare: no_setup, run }
}

fn scripts() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut rng = Rng::new(0x3e55);
    let sizes = [30, 100, 300, 300, 1000, 1000, 3000, 3000, 8000];
    Ok(sizes.iter().map(|&size| (0..size).map(|_| rng.next() as u8).collect()).collect())
}

/// Keep in step with `oracle/ops/message.hpp`. Behind the end, all bytes are 0.
struct Script {
    data: Vec<u8>,
    pos: usize,
}

impl Script {
    fn new(data: Vec<u8>) -> Self {
        Self { data, pos: 0 }
    }

    fn done(&self) -> bool {
        self.pos >= self.data.len()
    }

    fn byte(&mut self) -> u8 {
        let byte = self.data.get(self.pos).copied();
        self.pos += usize::from(byte.is_some());
        byte.unwrap_or(0)
    }

    fn below(&mut self, count: u8) -> u8 {
        self.byte() % count
    }

    fn bits(&mut self) -> u32 {
        u32::from_le_bytes([self.byte(), self.byte(), self.byte(), self.byte()])
    }

    fn int(&mut self) -> i32 {
        const ODD: [i32; 14] =
            [0, 1, -1, 63, 64, -64, 127, 128, 8191, 8192, -8192, 65536, i32::MAX, i32::MIN + 1];
        match self.byte() {
            kind @ ..=99 => (kind % 10).into(),
            100..=169 => (self.byte() as i8).into(),
            kind @ 170..=219 => ODD[usize::from(kind) % 14],
            _ => self.bits() as i32,
        }
    }

    /// Always finite.
    fn float(&mut self) -> f32 {
        const H_PI: f32 = std::f32::consts::PI;
        const ODD: [f32; 16] = [
            0.0, -0.0, 1.0, -1.0, 0.5, 2.0, H_PI, -H_PI, 1e-9, 1e9, -1e9, 1e30, 100.0, 2.01, -0.01,
            6.5,
        ];
        match self.byte() {
            kind @ ..=127 => f32::from(kind) / 127.0,
            128..=199 => f32::from(self.bits() as i16) / 4096.0,
            kind @ 200..=239 => ODD[usize::from(kind) % 16],
            _ => Some(f32::from_bits(self.bits())).filter(|v| v.is_finite()).unwrap_or(0.25),
        }
    }

    /// Often a name of the tables.
    fn text(&mut self) -> Vec<u8> {
        const NAMES: [&str; 12] = [
            "M16",
            "supplying",
            "stand",
            "binoc",
            "m16",
            "",
            "Stand",
            "AK74",
            "id",
            "civil",
            "binoclying",
            "position",
        ];
        match self.byte() {
            kind @ ..=179 => NAMES[usize::from(kind) % 12].into(),
            kind => (0..kind % 24).map(|_| self.byte().max(1)).collect(),
        }
    }

    fn bytes(&mut self) -> Vec<u8> {
        let size = match self.byte() {
            ..=99 => 48,
            100..=179 => 4,
            kind @ 180..=249 => kind % 7,
            kind => kind,
        };
        (0..size).map(|_| self.byte()).collect()
    }

    fn vector(&mut self) -> Vector3 {
        Vector3::new(self.float(), self.float(), self.float())
    }

    fn matrix(&mut self) -> Matrix3 {
        let any = self.below(4) == 0;
        let mut axis = || {
            let Vector3 { x, y, z } = self.vector();
            let limit = |v: f32| if any { v } else { v.clamp(-1.0005, 1.0005) };
            Vector3::new(limit(x), limit(y), limit(z))
        };
        Matrix3 { aside: axis(), up: axis(), direction: axis() }
    }

    fn id(&mut self) -> Id {
        Id { creator: self.below(3).into(), id: self.int() }
    }

    /// Some of the bytes from `start` on, which another script reads, changed as this one says.
    fn changed(&mut self, start: usize) -> Self {
        let mut part = self.data[start..self.pos].to_vec();
        self.damage(&mut part);
        Self::new(part)
    }

    fn damage(&mut self, bytes: &mut [u8]) {
        for _ in 0..self.below(4) {
            if bytes.is_empty() {
                break;
            }
            let at = self.bits() as usize % bytes.len();
            bytes[at] = self.byte();
        }
    }

    /// Damages `bytes` and sometimes cuts them off.
    fn damage_and_cut(&mut self, bytes: &mut Vec<u8>) {
        self.damage(bytes);
        if self.below(3) == 0 {
            bytes.truncate(self.bits() as usize % (bytes.len() + 1));
        }
    }
}

/// Which NaN comes out of a calculation is up to the compiler.
fn plain(value: f32) -> f32 {
    if value.is_nan() {
        f32::from_bits(0x7fc0_0000)
    } else {
        value
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").expect("writing to a String");
        text
    })
}

fn hex_float(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

fn hex_vector(v: Vector3) -> String {
    [v.x, v.y, v.z].map(|v| hex_float(plain(v))).join(",")
}

fn hex_matrix(m: &Matrix3) -> String {
    [m.aside, m.up, m.direction].map(hex_vector).join(",")
}

/// What C++ writes into the log.
fn log_line(problem: &Problem) -> String {
    match problem {
        Problem::Unsupported(compression) => {
            format!("Unsupported compression method {}", compression.0)
        }
        Problem::NotFinite => "std::isfinite(x)".into(),
        Problem::TooSmall => "x >= -1.0f - networkOrientationTolerance".into(),
        Problem::TooLarge => "x <= +1.0f + networkOrientationTolerance".into(),
    }
}

fn note(lines: &[String], out: &mut Dump) {
    out.int("errors", lines.len() as i64);
    let text: String = lines.iter().take(12).map(|line| format!("{line};")).collect();
    out.text("log", text.as_bytes());
}

fn note_problems(problems: &mut Vec<Problem>, out: &mut Dump) {
    let lines: Vec<_> = problems.drain(..).map(|problem| log_line(&problem)).collect();
    note(&lines, out);
}
