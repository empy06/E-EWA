//! Difftest op for Round 14 Slice 2 (AI & Game):
//! `AIMap::AddChange` cancellation scan, `AICenter::GetLanguage` / `IsFriendly` / `IsEnemy`,
//! `OperMap::CreateMap` range clamp, `OperItem` `<` / `<=`, and `OperField::CreateField`
//! sample center & water classification.

use std::path::Path;

use poseidon_game::ai::{self, AiTargetChangeKey};
use poseidon_game::mission;

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[AI_GAME_R14];

pub const AI_GAME_R14: Op =
    Op { name: "ai_game_r14", extension: "bin", seeds, prepare: no_setup, run };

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

fn canon_f32_hex(v: f32) -> String {
    let bits = if v.is_nan() { 0x7fc0_0000_u32 } else { v.to_bits() };
    format!("{bits:08x}")
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 0: ai_map_find_cancel_change.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        let q: &[(u64, u64, u8, u8)] = &[
            (10, 1, 0, 1),
            (20, 2, 0, 0),
            (10, 1, 1, 1),
            (30, 3, 0, 1),
        ];
        push_i32(&mut b, q.len() as i32);
        for &(id, ty, er, en) in q {
            push_u64(&mut b, id);
            push_u64(&mut b, ty);
            push_u8(&mut b, er);
            push_u8(&mut b, en);
        }
        let queries: &[(u8, u8, u64, u64)] = &[
            (0, 1, 10, 1),
            (1, 1, 0, 1),
            (1, 0, 20, 2),
            (1, 1, 20, 2),
            (1, 0, 20, 99),
            (1, 1, 10, 1),
            (1, 1, 30, 3),
            (1, 1, 999, 1),
        ];
        push_i32(&mut b, queries.len() as i32);
        for &(er, en, id, ty) in queries {
            push_u8(&mut b, er);
            push_u8(&mut b, en);
            push_u64(&mut b, id);
            push_u64(&mut b, ty);
        }
        out.push(b);
    }

    // Seed 1: ai_center_get_language, is_friendly, is_enemy.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        let friends = [f32::from_bits(0x3f19_9999), 0.6_f32, 0.0_f32, f32::NAN];
        for &f in &friends {
            push_f32(&mut b, f);
        }
        let sides: &[i32] = &[-1, 0, 1, 2, 3, 4, 5, 6, 7, 99];
        push_i32(&mut b, sides.len() as i32);
        for &s in sides {
            push_i32(&mut b, s);
        }
        out.push(b);
    }

    // Seed 2: oper_map_clamp_create_range & oper_item_less / less_or_equal.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        let ranges: &[(i32, i32, i32, i32, i32)] = &[
            (2, 3, 5, 7, 256),
            (-5, -10, 300, 260, 256),
            (-10, 0, -1, 5, 256),
            (256, 0, 260, 5, 256),
            (5, 0, 4, 5, 256),
            (0, 0, 5, 5, 0),
        ];
        push_i32(&mut b, ranges.len() as i32);
        for &(x0, z0, x1, z1, lr) in ranges {
            push_i32(&mut b, x0);
            push_i32(&mut b, z0);
            push_i32(&mut b, x1);
            push_i32(&mut b, z1);
            push_i32(&mut b, lr);
        }
        let cmps: &[(f32, f32, f32, f32)] = &[
            (1.0, 2.0, 1.5, 2.0),
            (1.5, 1.5, 2.0, 1.0),
            (3.0, 1.0, 1.0, 2.0),
            (f32::NAN, 1.0, 2.0, 1.0),
            (f32::INFINITY, 0.0, f32::INFINITY, 0.0),
            (f32::NEG_INFINITY, 0.0, f32::INFINITY, 0.0),
            (f32::INFINITY, f32::NEG_INFINITY, 0.0, 0.0),
        ];
        push_i32(&mut b, cmps.len() as i32);
        for &(ac, ah, bc, bh) in cmps {
            push_f32(&mut b, ac);
            push_f32(&mut b, ah);
            push_f32(&mut b, bc);
            push_f32(&mut b, bh);
        }
        out.push(b);
    }

    // Seed 3: oper_field_sample_center & oper_field_classify_water.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 3);
        let centers: &[(i32, i32, i32, i32, f32, f32)] = &[
            (0, 0, 0, 0, 50.0, 3.125),
            (2, 3, 1, 4, 50.0, 3.125),
            (12, 34, 15, 7, 50.0, 3.125),
        ];
        push_i32(&mut b, centers.len() as i32);
        for &(fx, fz, ix, iz, lg, oig) in centers {
            push_i32(&mut b, fx);
            push_i32(&mut b, fz);
            push_i32(&mut b, ix);
            push_i32(&mut b, iz);
            push_f32(&mut b, lg);
            push_f32(&mut b, oig);
        }
        let ys: &[f32] = &[-10.0, -0.500_000_1, -0.5, 0.0, 12.5, f32::NAN, f32::NEG_INFINITY];
        push_i32(&mut b, ys.len() as i32);
        for &y in ys {
            push_f32(&mut b, y);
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
            let Some(qlen) = cur.read_i32() else { return };
            if !(0..=64).contains(&qlen) {
                return;
            }
            let mut queue = Vec::with_capacity(qlen as usize);
            for _ in 0..qlen {
                let (Some(id), Some(ty), Some(er), Some(en)) =
                    (cur.read_u64(), cur.read_u64(), cur.read_u8(), cur.read_u8())
                else {
                    return;
                };
                queue.push(AiTargetChangeKey {
                    id_exact: id,
                    type_id: ty,
                    erase: er != 0,
                    enemy: en != 0,
                });
            }
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let (Some(er), Some(en), Some(id), Some(ty)) =
                    (cur.read_u8(), cur.read_u8(), cur.read_u64(), cur.read_u64())
                else {
                    return;
                };
                let idx = ai::ai_map_find_cancel_change(&queue, er != 0, en != 0, id, ty);
                out.int(&format!("q{i}"), idx as i64);
            }
        }
        1 => {
            let mut friends = [0.0_f32; 4];
            for slot in &mut friends {
                let Some(f) = cur.read_f32() else { return };
                *slot = f;
            }
            let Some(n) = cur.read_i32() else { return };
            if !(0..=64).contains(&n) {
                return;
            }
            for i in 0..n {
                let Some(side) = cur.read_i32() else { return };
                out.int(&format!("s{i}.lang"), ai::ai_center_get_language(side) as i64);
                out.int(&format!("s{i}.fr"), i64::from(ai::ai_center_is_friendly(&friends, side)));
                out.int(&format!("s{i}.en"), i64::from(ai::ai_center_is_enemy(&friends, side)));
            }
        }
        2 => {
            let Some(nr) = cur.read_i32() else { return };
            if !(0..=64).contains(&nr) {
                return;
            }
            for i in 0..nr {
                let (Some(x0), Some(z0), Some(x1), Some(z1), Some(lr)) = (
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                ) else {
                    return;
                };
                match mission::oper_map_clamp_create_range(x0, z0, x1, z1, lr) {
                    Some(r) => {
                        out.int(&format!("r{i}.ok"), 1);
                        out.text(
                            &format!("r{i}.v"),
                            format!("{},{},{},{}", r.x_min, r.z_min, r.x_max, r.z_max).as_bytes(),
                        );
                    }
                    None => {
                        out.int(&format!("r{i}.ok"), 0);
                    }
                }
            }
            let Some(nc) = cur.read_i32() else { return };
            if !(0..=64).contains(&nc) {
                return;
            }
            for i in 0..nc {
                let (Some(ac), Some(ah), Some(bc), Some(bh)) =
                    (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32())
                else {
                    return;
                };
                out.int(&format!("c{i}.lt"), i64::from(mission::oper_item_less(ac, ah, bc, bh)));
                out.int(
                    &format!("c{i}.le"),
                    i64::from(mission::oper_item_less_or_equal(ac, ah, bc, bh)),
                );
            }
        }
        3 => {
            let Some(nc) = cur.read_i32() else { return };
            if !(0..=64).contains(&nc) {
                return;
            }
            for i in 0..nc {
                let (Some(fx), Some(fz), Some(ix), Some(iz), Some(lg), Some(oig)) = (
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_f32(),
                    cur.read_f32(),
                ) else {
                    return;
                };
                let [xt, zt] = mission::oper_field_sample_center(fx, fz, ix, iz, lg, oig);
                out.text(&format!("p{i}.x"), canon_f32_hex(xt).as_bytes());
                out.text(&format!("p{i}.z"), canon_f32_hex(zt).as_bytes());
            }
            let Some(ny) = cur.read_i32() else { return };
            if !(0..=64).contains(&ny) {
                return;
            }
            for i in 0..ny {
                let Some(y) = cur.read_f32() else { return };
                out.int(&format!("w{i}"), mission::oper_field_classify_water(y) as i64);
            }
        }
        _ => {}
    }
}
