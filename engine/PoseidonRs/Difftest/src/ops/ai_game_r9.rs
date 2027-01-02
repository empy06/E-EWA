//! Difftest op for Round 9 Slice 2 (AI & Game):
//! `RankToSkill`, shared `Arcade*::Rotate` XZ + degree-angle math,
//! and stateful `ASOIterator` door + 8-direction neighbor traversal.

use std::path::Path;

use poseidon_game::ai;
use poseidon_game::mission::{AsoDoor, AsoIteratorState};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[AI_GAME_R9];

pub const AI_GAME_R9: Op =
    Op { name: "ai_game_r9", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_u64(&mut self) -> Option<u64> {
        let slice = self.data.get(self.pos..self.pos + 8)?;
        self.pos += 8;
        Some(u64::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_f32(&mut self) -> Option<f32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(f32::from_le_bytes(slice.try_into().ok()?))
    }
}

fn push_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u64(buf: &mut Vec<u8>, v: u64) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn dump_f32_hex(out: &mut Dump, key: &str, v: f32) {
    let bits = if v.is_nan() { 0x7fc0_0000_u32 } else { v.to_bits() };
    out.text(key, format!("{bits:08x}").as_bytes());
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 0: RankToSkill (negative, private..colonel, above colonel).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        let ranks: &[i32] = &[-5, -1, 0, 1, 2, 3, 4, 5, 6, 7, 100];
        push_i32(&mut b, ranks.len() as i32);
        for &r in ranks {
            push_i32(&mut b, r);
        }
        out.push(b);
    }

    // Seed 1: rotate_arcade_xz (zero, center, quarter turns, negative & >2pi angles).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        let cases: &[(f32, f32, f32, f32, f32, f32)] = &[
            (10.0, 20.0, 45.0, 5.0, 5.0, 0.0),
            (3.0, -4.0, 10.0, 3.0, -4.0, std::f32::consts::PI),
            (10.0, 0.0, 0.0, 0.0, 0.0, std::f32::consts::FRAC_PI_2),
            (10.0, 0.0, 90.0, 0.0, 0.0, -std::f32::consts::FRAC_PI_2),
            (12.5, -7.25, 180.0, -2.5, 4.75, 0.73),
            (2.0, 3.0, 350.0, 1.0, 1.0, 3.5 * std::f32::consts::PI),
            (2.0, 3.0, -10.0, 1.0, 1.0, -2.5 * std::f32::consts::PI),
            (1000.0, -500.0, 0.125, 999.0, -499.0, 1.234_567),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(px, pz, ang, cx, cz, alpha) in cases {
            push_f32(&mut b, px);
            push_f32(&mut b, pz);
            push_f32(&mut b, ang);
            push_f32(&mut b, cx);
            push_f32(&mut b, cz);
            push_f32(&mut b, alpha);
        }
        out.push(b);
    }

    // Seed 2: ASOIterator (no map, empty doors, null house_id=0, self skip, multiple doors).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        type IterCase<'a> = (i32, i32, bool, &'a [(u64, i32, i32)]);
        let cases: &[IterCase<'_>] = &[
            (10, 20, false, &[(1, 10, 20), (1, 50, 60)]),
            (10, 20, true, &[]),
            (
                5,
                5,
                true,
                &[
                    (0, 5, 5),
                    (0, 99, 99),
                    (100, 5, 5),
                    (200, 5, 5),
                    (100, 1, 2),
                    (200, 7, 8),
                    (100, 5, 5),
                    (300, 5, 5),
                ],
            ),
            (0, 0, true, &[(42, 0, 0)]),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(x, z, has_map, doors) in cases {
            push_i32(&mut b, x);
            push_i32(&mut b, z);
            push_u8(&mut b, if has_map { 1 } else { 0 });
            push_i32(&mut b, doors.len() as i32);
            for &(hid, dx, dz) in doors {
                push_u64(&mut b, hid);
                push_i32(&mut b, dx);
                push_i32(&mut b, dz);
            }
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
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let Some(rank) = cur.read_i32() else { return };
                dump_f32_hex(out, &format!("s{i}"), ai::rank_to_skill(rank));
            }
        }
        1 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(px), Some(pz), Some(ang), Some(cx), Some(cz), Some(alpha)) = (
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                ) else {
                    return;
                };
                let r = ai::rotate_arcade_xz(px, pz, ang, cx, cz, alpha);
                dump_f32_hex(out, &format!("r{i}.x"), r.x);
                dump_f32_hex(out, &format!("r{i}.z"), r.z);
                dump_f32_hex(out, &format!("r{i}.a"), r.angle_deg);
            }
        }
        2 => {
            let Some(nc) = cur.read_i32() else { return };
            if !(0..=16).contains(&nc) {
                return;
            }
            for c in 0..nc {
                let (Some(x), Some(z), Some(hm), Some(nd)) =
                    (cur.read_i32(), cur.read_i32(), cur.read_u8(), cur.read_i32())
                else {
                    return;
                };
                if !(0..=64).contains(&nd) {
                    return;
                }
                let mut doors = Vec::with_capacity(nd as usize);
                for _ in 0..nd {
                    let (Some(hid), Some(dx), Some(dz)) =
                        (cur.read_u64(), cur.read_i32(), cur.read_i32())
                    else {
                        return;
                    };
                    doors.push(AsoDoor { house_id: hid, x: dx, z: dz });
                }
                let mut it = AsoIteratorState::new(x, z, &doors, hm != 0);
                let mut idx = 0_usize;
                while it.is_valid() {
                    let f = it.current(&doors);
                    out.int(&format!("c{c}.i{idx}.x"), f.x as i64);
                    out.int(&format!("c{c}.i{idx}.z"), f.z as i64);
                    out.int(&format!("c{c}.i{idx}.d"), f.dir as i64);
                    out.int(&format!("c{c}.i{idx}.o"), if f.is_door { 1 } else { 0 });
                    it.advance(&doors);
                    idx += 1;
                }
                out.int(&format!("c{c}.n"), idx as i64);
            }
        }
        _ => {}
    }
}
