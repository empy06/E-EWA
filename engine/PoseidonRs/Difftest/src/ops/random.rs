use std::path::Path;

use poseidon_core::random::{RandomGenerator, RandomTable};

use super::{no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const RANDOM: Op = Op { name: "random", extension: "bin", seeds, prepare: no_setup, run };

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn read_u8(&mut self) -> Option<u8> {
        let &b = self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_i32(&mut self) -> Option<i32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_finite_f32(&mut self) -> Option<f32> {
        let bits = self.read_i32()? as u32;
        let v = f32::from_bits(bits);
        // Keep inputs finite so NaN payload differences are not reported.
        Some(if v.is_finite() { v } else { 0.0 })
    }
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Edge-case script hitting every op and boundary integer values.
    {
        let mut b = Vec::new();
        push_i32(&mut b, 42);
        push_i32(&mut b, i32::MAX - 2);
        for i in [0, 1, 32767, 32768, -1, -32769, i32::MIN, i32::MAX] {
            b.push(0);
            push_i32(&mut b, i);
        }
        b.push(1);
        push_i32(&mut b, -123);
        push_i32(&mut b, 456);
        b.push(2);
        push_i32(&mut b, -123);
        push_i32(&mut b, 456);
        b.push(3);
        push_i32(&mut b, 7);
        push_i32(&mut b, -8);
        push_i32(&mut b, i32::MAX);
        for s in [0, 1, -1, i32::MIN, i32::MAX] {
            b.push(4);
            push_i32(&mut b, s);
        }
        b.extend_from_slice(&[5; 6]);
        b.push(6);
        push_i32(&mut b, -1);
        b.push(7);
        push_f32(&mut b, -10.5);
        push_f32(&mut b, 0.25);
        push_f32(&mut b, 99.75);
        b.push(8);
        push_f32(&mut b, 10.0);
        push_f32(&mut b, 3.5);
        out.push(b);
    }

    // Randomized scripts.
    let mut rng = Rng::new(0x5eed_2102);
    for _ in 0..12 {
        let mut b = Vec::new();
        push_i32(&mut b, rng.next() as i32);
        push_i32(&mut b, rng.next() as i32);
        let ops = 20 + rng.below(40);
        for _ in 0..ops {
            let op = (rng.below(9)) as u8;
            b.push(op);
            match op {
                0 | 4 | 6 => push_i32(&mut b, rng.next() as i32),
                1 | 2 => {
                    push_i32(&mut b, rng.next() as i32);
                    push_i32(&mut b, rng.next() as i32);
                }
                3 => {
                    push_i32(&mut b, rng.next() as i32);
                    push_i32(&mut b, rng.next() as i32);
                    push_i32(&mut b, rng.next() as i32);
                }
                5 => {}
                7 => {
                    for _ in 0..3 {
                        let f = (rng.next() as i32 as f32) * 1e-6;
                        push_f32(&mut b, f);
                    }
                }
                8 => {
                    for _ in 0..2 {
                        let f = (rng.next() as i32 as f32) * 1e-6;
                        push_f32(&mut b, f);
                    }
                }
                _ => unreachable!(),
            }
        }
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let seed1 = cur.read_i32().unwrap_or(0);
    let seed2 = cur.read_i32().unwrap_or(0);

    let table = RandomTable::new(seed1);
    let mut gen = RandomGenerator::new(seed1, seed2);

    let mut step = 0usize;
    while let Some(op) = cur.read_u8() {
        if step >= 256 {
            break;
        }
        let key = format!("op{step}");
        step += 1;
        match op % 9 {
            0 => {
                let Some(i) = cur.read_i32() else { return };
                out.int(&format!("{key}.tbl"), table.get(i));
            }
            1 => {
                let (Some(x), Some(z)) = (cur.read_i32(), cur.read_i32()) else { return };
                out.int(&format!("{key}.seed2"), table.seed2(x, z));
            }
            2 => {
                let (Some(x), Some(z)) = (cur.read_i32(), cur.read_i32()) else { return };
                out.int(&format!("{key}.seed2_ref"), table.seed2_ref(x, z));
            }
            3 => {
                let (Some(x), Some(z), Some(y)) = (cur.read_i32(), cur.read_i32(), cur.read_i32())
                else {
                    return;
                };
                out.int(&format!("{key}.seed3"), table.seed3(x, z, y));
            }
            4 => {
                let Some(s) = cur.read_i32() else { return };
                out.float(&format!("{key}.val_s"), gen.random_value_seeded(s));
            }
            5 => {
                out.float(&format!("{key}.next"), gen.random_value());
            }
            6 => {
                let Some(s) = cur.read_i32() else { return };
                gen.set_seed(s);
                out.int(&format!("{key}.set_seed"), s);
            }
            7 => {
                let (Some(a), Some(b), Some(c)) =
                    (cur.read_finite_f32(), cur.read_finite_f32(), cur.read_finite_f32())
                else {
                    return;
                };
                out.float(&format!("{key}.gauss"), gen.gauss(a, b, c));
            }
            8 => {
                let (Some(a), Some(b)) = (cur.read_finite_f32(), cur.read_finite_f32()) else {
                    return;
                };
                out.float(&format!("{key}.pm"), gen.plus_minus(a, b));
            }
            _ => unreachable!(),
        }
    }
}
