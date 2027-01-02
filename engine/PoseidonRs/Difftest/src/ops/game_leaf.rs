//! Difftest op for `poseidon_game::mission` (`OperHeuristic`, `AI::CalcDirection`,
//! `ASOHeuristicFunction`, `TitleEffectTimed`, `SubtitleShadowOffset`,
//! `SplitTitleLines`, `EndingsFromSensorFlags`).

use std::path::Path;

use poseidon_game::mission::{self, TitleEffectTimed};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[GAME_LEAF];

pub const GAME_LEAF: Op = Op { name: "game_leaf", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_i16(&mut self) -> Option<i16> {
        let slice = self.data.get(self.pos..self.pos + 2)?;
        self.pos += 2;
        Some(i16::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_f32(&mut self) -> Option<f32> {
        let v = f32::from_bits(self.read_i32()? as u32);
        Some(if v.is_finite() { v } else { 0.0 })
    }

    fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let slice = self.data.get(self.pos..self.pos + len)?;
        self.pos += len;
        Some(slice)
    }
}

fn push_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

fn push_i16(buf: &mut Vec<u8>, v: i16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 0: OperHeuristic including zero, axis-aligned, diagonal, negative, and PRNG pairs.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        let mut pairs = vec![
            (0.0_f32, 0.0_f32),
            (3.0, 0.0),
            (-3.0, 0.0),
            (0.0, -4.5),
            (2.0, 2.0),
            (1.0, 4.0),
            (-7.25, 3.125),
            (123.456, 789.012),
        ];
        let mut rng = 0x1234_5678_9abc_def0_u64;
        for _ in 0..24 {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let dx = ((rng >> 32) as i32 as f32) / 1_000_000.0;
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let dz = ((rng >> 32) as i32 as f32) / 1_000_000.0;
            pairs.push((dx, dz));
        }
        push_i32(&mut b, pairs.len() as i32);
        for (dx, dz) in pairs {
            push_f32(&mut b, dx);
            push_f32(&mut b, dz);
        }
        out.push(b);
    }

    // Seed 1: AI::CalcDirection quadrants, axes, diagonals, and PRNG vectors.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        let mut dirs = vec![
            [0.0_f32, 0.0, -1.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [-0.0, 0.0, -1.0],
            [1.0, 0.0, 1.0],
            [-1.0, 5.0, 1.0],
            [1.0, -3.0, -1.0],
            [-1.0, 0.0, -1.0],
            [0.0, 0.0, 0.0],
        ];
        let mut rng = 0xdead_beef_cafe_babe_u64;
        for _ in 0..24 {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let x = ((rng >> 32) as i32 as f32) / 10_000.0;
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let z = ((rng >> 32) as i32 as f32) / 10_000.0;
            dirs.push([x, 0.0, z]);
        }
        push_i32(&mut b, dirs.len() as i32);
        for d in dirs {
            push_f32(&mut b, d[0]);
            push_f32(&mut b, d[1]);
            push_f32(&mut b, d[2]);
        }
        out.push(b);
    }

    // Seed 2: ASOHeuristicFunction (same coord, dir=0xee, wrap cases, PRNG).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        let cases: &[(i16, i16, u8, i16, i16, f32, f32)] = &[
            (5, 7, 3, 5, 7, 2.0, 1.5),
            (5, 7, 0xee, 5, 7, 2.0, 1.5),
            (0, 0, 0xee, 3, 4, 1.0, 10.0),
            (0, 0, 0, 0, 4, 1.0, 2.5),
            (10, -5, 15, 12, -8, 1.25, 0.75),
            (-100, 200, 2, -97, 196, 0.8, 3.0),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(xs, zs, dir, xe, ze, coef, tc) in cases {
            push_i16(&mut b, xs);
            push_i16(&mut b, zs);
            push_u8(&mut b, dir);
            push_i16(&mut b, xe);
            push_i16(&mut b, ze);
            push_f32(&mut b, coef);
            push_f32(&mut b, tc);
        }
        out.push(b);
    }

    // Seed 3: TitleEffectTimed all phases (fade-in, live, prolong, terminate, fade-out, done).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        push_f32(&mut b, 1.5); // speed
        push_f32(&mut b, 2.0); // fade_in
        push_f32(&mut b, 3.0); // live
        push_f32(&mut b, 1.0); // fade_out
        let ops: &[(u8, f32)] = &[
            (0, 1.0),  // simulate fade-in
            (0, 2.5),  // cross into live
            (1, 5.0),  // prolong during live
            (1, 2.0),  // prolong shorter (ignored)
            (2, 0.0),  // terminate
            (0, 0.75), // enter fade-out
            (0, 0.65), // alpha < 0.2
            (1, 2.0),  // prolong during fade-out (saturateMax 0.2)
            (0, 1.5),  // continue fade-out
            (0, 3.0),  // past end
        ];
        push_i32(&mut b, ops.len() as i32);
        for &(op, val) in ops {
            push_u8(&mut b, op);
            push_f32(&mut b, val);
        }
        out.push(b);
    }

    // Seed 4: SubtitleShadowOffset (positive, zero, negative viewports).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 4);
        let dims: &[(i32, i32)] =
            &[(1920, 1080), (1280, 720), (800, 600), (0, 1080), (-640, 480), (3440, 1440)];
        push_i32(&mut b, dims.len() as i32);
        for &(w, h) in dims {
            push_i32(&mut b, w);
            push_i32(&mut b, h);
        }
        out.push(b);
    }

    // Seed 5: SplitTitleLines (empty, single line, literal \n, raw 0x0A, consecutive \n).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 5);
        let inputs: &[&[u8]] = &[
            b"",
            b"hello world",
            b"line1\\nline2\\nline3",
            b"keep\nraw\\nsplit",
            b"\\n\\n",
            b"trailing\\",
        ];
        push_i32(&mut b, inputs.len() as i32);
        for s in inputs {
            push_i32(&mut b, s.len() as i32);
            b.extend_from_slice(s);
        }
        out.push(b);
    }

    // Seed 6: EndingsFromSensorFlags (all combinations of loose + 6 end flags).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 6);
        let count = 128_i32;
        push_i32(&mut b, count);
        for bits in 0..count {
            push_u8(&mut b, bits as u8);
        }
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=128).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(dx), Some(dz)) = (cur.read_f32(), cur.read_f32()) else { return };
                out.float(&format!("h{i}"), mission::oper_heuristic(dx, dz));
            }
        }
        1 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=128).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(x), Some(y), Some(z)) = (cur.read_f32(), cur.read_f32(), cur.read_f32())
                else {
                    return;
                };
                out.int(&format!("d{i}"), i64::from(mission::calc_direction([x, y, z])));
            }
        }
        2 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=128).contains(&n) {
                return;
            }
            for i in 0..n {
                let (
                    Some(xs),
                    Some(zs),
                    Some(dir),
                    Some(xe),
                    Some(ze),
                    Some(coef),
                    Some(turn_cost),
                ) = (
                    cur.read_i16(),
                    cur.read_i16(),
                    cur.read_u8(),
                    cur.read_i16(),
                    cur.read_i16(),
                    cur.read_f32(),
                    cur.read_f32(),
                )
                else {
                    return;
                };
                let v = mission::aso_heuristic(
                    i32::from(xs),
                    i32::from(zs),
                    i32::from(dir),
                    i32::from(xe),
                    i32::from(ze),
                    coef,
                    turn_cost,
                );
                out.float(&format!("a{i}"), v);
            }
        }
        3 => {
            let (Some(speed), Some(fade_in), Some(live), Some(fade_out), Some(steps)) =
                (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_i32())
            else {
                return;
            };
            if speed <= 0.0 || !(0..=64).contains(&steps) {
                return;
            }
            let mut eff = TitleEffectTimed::new();
            eff.speed = speed;
            eff.set_times(fade_in, live, fade_out);
            for i in 0..steps {
                let (Some(op), Some(val)) = (cur.read_u8(), cur.read_f32()) else { return };
                match op % 3 {
                    0 => {
                        let dt = if val < 0.0 { 0.0 } else { val };
                        eff.simulate(dt);
                    }
                    1 => eff.prolong(val),
                    2 => eff.terminate(),
                    _ => unreachable!(),
                }
                let k = format!("t{i}");
                out.float(&format!("{k}.alpha"), eff.alpha);
                out.int(&format!("{k}.term"), i64::from(eff.is_terminated()));
            }
        }
        4 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=128).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(w), Some(h)) = (cur.read_i32(), cur.read_i32()) else { return };
                let [x, y] = mission::subtitle_shadow_offset(w, h);
                out.floats(&format!("s{i}"), &[x, y]);
            }
        }
        5 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=32).contains(&n) {
                return;
            }
            for i in 0..n {
                let Some(len) = cur.read_i32() else { return };
                if !(0..=256).contains(&len) {
                    return;
                }
                let Some(bytes) = cur.read_bytes(len as usize) else { return };
                // Match null-terminated C strings passed to `SplitTitleLines`.
                let c_len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                let spans = mission::split_title_lines(&bytes[..c_len]);
                out.int(&format!("l{i}.n"), spans.len() as i64);
                for (j, (st, en)) in spans.iter().enumerate() {
                    out.text(&format!("l{i}.{j}"), &bytes[*st..*en]);
                }
            }
        }
        6 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=128).contains(&n) {
                return;
            }
            for i in 0..n {
                let Some(bits) = cur.read_u8() else { return };
                let has_loose = (bits & 0x40) != 0;
                let has_end = [
                    (bits & 0x01) != 0,
                    (bits & 0x02) != 0,
                    (bits & 0x04) != 0,
                    (bits & 0x08) != 0,
                    (bits & 0x10) != 0,
                    (bits & 0x20) != 0,
                ];
                let mask = mission::endings_from_sensor_flags(has_loose, has_end);
                out.int(&format!("e{i}"), i64::from(mask));
            }
        }
        _ => {}
    }
}
