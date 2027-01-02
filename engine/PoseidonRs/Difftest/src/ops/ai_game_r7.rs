//! Difftest op for Round 7 Slice 2 (AI & Game):
//! `AITimeRelative` encode/decode, `AI::ExpForRank`, `AI::RankFromExp`,
//! `Poseidon::ExperienceForDestroyedCost`, `ASSCostFunction::operator()` step costs,
//! `VoNChatChannelToChatChannel`, and `ChatList::BrowseUp` / `BrowseDown`.

use std::path::Path;

use poseidon_game::ai::{self, ExperienceDestroyInfo};
use poseidon_game::mission;

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[AI_GAME_R7];

pub const AI_GAME_R7: Op =
    Op { name: "ai_game_r7", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_u16(&mut self) -> Option<u16> {
        let slice = self.data.get(self.pos..self.pos + 2)?;
        self.pos += 2;
        Some(u16::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_le_bytes(slice.try_into().ok()?))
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

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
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

    // Seed 0: AITimeRelative encode/decode.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        let enc_cases: &[(i32, i32)] = &[
            (0, 0),
            (1, 5),
            (-1, 63),
            (63, 12),
            (-63, 0),
            (0x40, 3),
            (-0x40, 7),
            (0x3ff, 21),
            (-0x3ff, 22),
            (31_536_000, 15),
            (-31_536_000, 42),
            (12345, 64),
            (-12345, -1),
        ];
        push_i32(&mut b, enc_cases.len() as i32);
        for &(delta, owner) in enc_cases {
            push_i32(&mut b, delta);
            push_i32(&mut b, owner);
        }
        let dec_cases: &[u16] = &[0x0000, 0x003f, 0x0040, 0x007f, 0x0440, 0x03bf, 0xfc3f, 0xffff];
        push_i32(&mut b, dec_cases.len() as i32);
        for &packed in dec_cases {
            push_u16(&mut b, packed);
        }
        out.push(b);
    }

    // Seed 1: ExpForRank & RankFromExp.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        let table: &[f32] = &[0.0, 500.0, 1500.0, 2500.0, 3500.0, 5000.0, 7500.0];
        push_i32(&mut b, table.len() as i32);
        for &v in table {
            push_f32(&mut b, v);
        }
        let rank_cases: &[(i32, u8)] = &[
            (-10, 0),
            (-1, 1),
            (0, 0),
            (0, 1),
            (1, 0),
            (1, 1),
            (2, 0),
            (2, 1),
            (6, 0),
            (6, 1),
            (7, 0),
            (99, 1),
        ];
        push_i32(&mut b, rank_cases.len() as i32);
        for &(rank, ingame) in rank_cases {
            push_i32(&mut b, rank);
            push_u8(&mut b, ingame);
        }
        let exp_cases: &[(f32, u8)] = &[
            (-100.0, 0),
            (0.0, 0),
            (399.9, 1),
            (400.0, 1),
            (499.9, 0),
            (500.0, 0),
            (1200.0, 1),
            (1500.0, 0),
            (5999.9, 1),
            (6000.0, 1),
            (7500.0, 0),
            (100_000.0, 1),
        ];
        push_i32(&mut b, exp_cases.len() as i32);
        for &(exp, ingame) in exp_cases {
            push_f32(&mut b, exp);
            push_u8(&mut b, ingame);
        }
        out.push(b);
    }

    // Seed 2: ExperienceForDestroyedCost (multi-entry, single-entry, empty).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        type DestroyCase<'a> = (&'a [(f32, f32)], &'a [f32]);
        let tables: &[DestroyCase<'_>] = &[
            (
                &[(1000.0, 1.0), (5000.0, 2.0), (20000.0, 3.0), (100000.0, 5.0)],
                &[-10.0, 0.0, 1000.0, 1000.1, 5000.0, 19999.5, 20000.0, 20000.1, 999999.0],
            ),
            (&[(100.0, 42.0)], &[0.0, 50.0, 100.0, 500.0]),
            (&[], &[0.0, 100.0]),
        ];
        push_i32(&mut b, tables.len() as i32);
        for &(tbl, costs) in tables {
            push_i32(&mut b, tbl.len() as i32);
            for &(max_cost, exp) in tbl {
                push_f32(&mut b, max_cost);
                push_f32(&mut b, exp);
            }
            push_i32(&mut b, costs.len() as i32);
            for &cost in costs {
                push_f32(&mut b, cost);
            }
        }
        out.push(b);
    }

    // Seed 3: ASSCostFunction::operator() step costs across all 20 valid + unused (dx, dz).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        let dirs: &[(i32, i32)] = &[
            (-2, -2),
            (-2, -1),
            (-2, 0),
            (-2, 1),
            (-2, 2),
            (-1, -2),
            (-1, -1),
            (-1, 0),
            (-1, 1),
            (-1, 2),
            (0, -2),
            (0, -1),
            (0, 0),
            (0, 1),
            (0, 2),
            (1, -2),
            (1, -1),
            (1, 0),
            (1, 1),
            (1, 2),
            (2, -2),
            (2, -1),
            (2, 0),
            (2, 1),
            (2, 2),
            (3, -1),
        ];
        push_i32(&mut b, dirs.len() as i32);
        for &(dx, dz) in dirs {
            push_i32(&mut b, dx);
            push_i32(&mut b, dz);
            push_f32(&mut b, 1.25);
            push_f32(&mut b, 2.5);
            push_f32(&mut b, 3.75);
            push_f32(&mut b, 5.125);
        }
        out.push(b);
    }

    // Seed 4: VoNChatChannelToChatChannel + ChatList::BrowseUp / BrowseDown.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 4);
        let chans: &[i32] = &[-10, -1, 0, 1, 2, 3, 4, 5, 255, 256, 257, 259, 260];
        push_i32(&mut b, chans.len() as i32);
        for &c in chans {
            push_i32(&mut b, c);
        }
        let browse: &[(i32, i32)] = &[
            (-1, 0),
            (-1, 1),
            (0, 0),
            (0, 1),
            (0, 5),
            (3, 5),
            (4, 5),
            (10, 5),
            (1, 100),
            (i32::MIN, 5),
        ];
        push_i32(&mut b, browse.len() as i32);
        for &(offset, size) in browse {
            push_i32(&mut b, offset);
            push_i32(&mut b, size);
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
            let Some(n_enc) = cur.read_i32() else { return };
            if !(0..=64).contains(&n_enc) {
                return;
            }
            for i in 0..n_enc {
                let (Some(delta), Some(owner)) = (cur.read_i32(), cur.read_i32()) else { return };
                let enc = ai::ai_time_relative_encode(delta, owner);
                out.int(&format!("e{i}.p"), enc as i64);
                out.int(&format!("e{i}.d"), ai::ai_time_relative_decode(enc) as i64);
            }
            let Some(n_dec) = cur.read_i32() else { return };
            if !(0..=64).contains(&n_dec) {
                return;
            }
            for i in 0..n_dec {
                let Some(packed) = cur.read_u16() else { return };
                out.int(&format!("d{i}"), ai::ai_time_relative_decode(packed) as i64);
            }
        }
        1 => {
            let Some(tlen) = cur.read_i32() else { return };
            if !(0..=32).contains(&tlen) {
                return;
            }
            let mut table = Vec::with_capacity(tlen as usize);
            for _ in 0..tlen {
                let Some(v) = cur.read_f32() else { return };
                table.push(v);
            }
            let Some(nr) = cur.read_i32() else { return };
            if !(0..=64).contains(&nr) {
                return;
            }
            for i in 0..nr {
                let (Some(rank), Some(ingame)) = (cur.read_i32(), cur.read_u8()) else { return };
                dump_f32_hex(out, &format!("er{i}"), ai::exp_for_rank(rank, ingame != 0, &table));
            }
            let Some(ne) = cur.read_i32() else { return };
            if !(0..=64).contains(&ne) {
                return;
            }
            for i in 0..ne {
                let (Some(exp), Some(ingame)) = (cur.read_f32(), cur.read_u8()) else { return };
                out.int(&format!("re{i}"), ai::rank_from_exp(exp, ingame != 0, &table) as i64);
            }
        }
        2 => {
            let Some(nt) = cur.read_i32() else { return };
            if !(0..=16).contains(&nt) {
                return;
            }
            for t in 0..nt {
                let Some(tlen) = cur.read_i32() else { return };
                if !(0..=32).contains(&tlen) {
                    return;
                }
                let mut table = Vec::with_capacity(tlen as usize);
                for _ in 0..tlen {
                    let (Some(max_cost), Some(exp)) = (cur.read_f32(), cur.read_f32()) else {
                        return;
                    };
                    table.push(ExperienceDestroyInfo { max_cost, exp });
                }
                let Some(nc) = cur.read_i32() else { return };
                if !(0..=64).contains(&nc) {
                    return;
                }
                for c in 0..nc {
                    let Some(cost) = cur.read_f32() else { return };
                    dump_f32_hex(
                        out,
                        &format!("t{t}.c{c}"),
                        ai::experience_for_destroyed_cost(cost, &table),
                    );
                }
            }
        }
        3 => {
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(dx), Some(dz), Some(cf), Some(ct), Some(m1), Some(m2)) = (
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                ) else {
                    return;
                };
                dump_f32_hex(out, &format!("s{i}"), ai::ass_step_cost(dx, dz, cf, ct, m1, m2));
            }
        }
        4 => {
            let Some(nc) = cur.read_i32() else { return };
            if !(0..=64).contains(&nc) {
                return;
            }
            for i in 0..nc {
                let Some(ch) = cur.read_i32() else { return };
                out.int(&format!("c{i}"), mission::von_chat_channel_to_chat_channel(ch) as i64);
            }
            let Some(nb) = cur.read_i32() else { return };
            if !(0..=64).contains(&nb) {
                return;
            }
            for i in 0..nb {
                let (Some(offset), Some(size)) = (cur.read_i32(), cur.read_i32()) else { return };
                out.int(&format!("u{i}"), mission::chat_browse_up(offset, size) as i64);
                out.int(&format!("d{i}"), mission::chat_browse_down(offset) as i64);
            }
        }
        _ => {}
    }
}
