//! Difftest op for Round 5 `poseidon_game::mission` additions:
//! `OperMap::FindDoor`, `OperMap::ResultPath` same-house collapse,
//! and `MissionTemplateCatalog` helpers.

use std::path::Path;

use poseidon_game::mission::{self, OperDoor, OperPathStep};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[GAME_R5];

pub const GAME_R5: Op = Op { name: "game_r5", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let slice = self.data.get(self.pos..self.pos + len)?;
        self.pos += len;
        Some(slice)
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

fn push_str(buf: &mut Vec<u8>, s: &[u8]) {
    push_i32(buf, s.len() as i32);
    buf.extend_from_slice(s);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 0: OperMap::FindDoor overloads (empty, zero house_id, pairs, misses, PRNG).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        let doors: &[(i32, i32, u64, i32)] = &[
            (1, 2, 0, 10),
            (1, 2, 100, 1),
            (3, 4, 200, 2),
            (3, 4, 100, 3),
            (5, 6, 200, 4),
            (-2, 7, 300, 5),
            (-2, 7, 300, 6),
            (0, 0, 0, 99),
        ];
        push_i32(&mut b, doors.len() as i32);
        for &(x, z, h, exit) in doors {
            push_i32(&mut b, x);
            push_i32(&mut b, z);
            push_u64(&mut b, h);
            push_i32(&mut b, exit);
        }
        let queries: &[(i32, i32, u64, i32, i32)] = &[
            (1, 2, 0, 3, 4),
            (1, 2, 100, 5, 6),
            (3, 4, 100, 5, 6),
            (3, 4, 999, 1, 2),
            (9, 9, 0, 0, 0),
            (-2, 7, 300, -2, 7),
            (0, 0, 0, 1, 2),
        ];
        push_i32(&mut b, queries.len() as i32);
        for &(x, z, h, xe, ze) in queries {
            push_i32(&mut b, x);
            push_i32(&mut b, z);
            push_u64(&mut b, h);
            push_i32(&mut b, xe);
            push_i32(&mut b, ze);
        }
        out.push(b);
    }

    // Seed 1: OperMap::ResultPath same-house collapse (empty, single, double, triple, zero runs).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        let cases: &[&[(u64, i32)]] = &[
            &[],
            &[(10, 3)],
            &[(0, 0), (0, 1), (0, 2)],
            &[(42, 1), (42, 2), (42, 3)],
            &[(0, 0), (42, 1), (42, 2), (42, 3), (0, 4), (0, 5), (7, 6), (42, 7)],
            &[(5, 10), (5, 20), (6, 30), (6, 40), (6, 50), (5, 60)],
        ];
        push_i32(&mut b, cases.len() as i32);
        for case in cases {
            push_i32(&mut b, case.len() as i32);
            for &(h, from) in *case {
                push_u64(&mut b, h);
                push_i32(&mut b, from);
            }
        }
        out.push(b);
    }

    // Seed 2: MissionTemplateCatalog helpers (empty, case-mismatch, longer suffix, MP/SP).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        type CatalogCase<'a> = (u8, &'a [u8], &'a [u8], &'a [u8], &'a [u8]);
        let cases: &[CatalogCase<'_>] = &[
            (0, b"", b"", b"", b"abel"),
            (1, b"coop.eden.PBO", b".Eden.pbo", b"coop", b"eden"),
            (0, b"short", b"longer_suffix", b"m1", b"cain"),
            (1, b"dm.malden.pbo", b".eden.pbo", b"dm", b"malden"),
            (1, b"MISSION.NOE", b".noe", b"MISSION", b"NOE"),
            (0, b"abc", b"", b"a_b", b"intro"),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(mp, value, suffix, templ, world) in cases {
            push_u8(&mut b, mp);
            push_str(&mut b, value);
            push_str(&mut b, suffix);
            push_str(&mut b, templ);
            push_str(&mut b, world);
        }
        out.push(b);
    }

    Ok(out)
}

fn c_slice(bytes: &[u8]) -> &[u8] {
    let n = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..n]
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let Some(n_doors) = cur.read_i32() else { return };
            if !(0..=64).contains(&n_doors) {
                return;
            }
            let mut doors = Vec::with_capacity(n_doors as usize);
            for _ in 0..n_doors {
                let (Some(x), Some(z), Some(h), Some(exit)) =
                    (cur.read_i32(), cur.read_i32(), cur.read_u64(), cur.read_i32())
                else {
                    return;
                };
                doors.push(OperDoor { x, z, house_id: h as usize, exit });
            }
            let Some(n_queries) = cur.read_i32() else { return };
            if !(0..=64).contains(&n_queries) {
                return;
            }
            for i in 0..n_queries {
                let (Some(x), Some(z), Some(h), Some(xe), Some(ze)) = (
                    cur.read_i32(),
                    cur.read_i32(),
                    cur.read_u64(),
                    cur.read_i32(),
                    cur.read_i32(),
                ) else {
                    return;
                };
                let d = mission::find_door(&doors, x, z).map_or(-1, |idx| idx as i64);
                let dh =
                    mission::find_door_house(&doors, x, z, h as usize).map_or(-1, |idx| idx as i64);
                let (p1, p2) = mission::find_door_pair(&doors, x, z, xe, ze)
                    .map_or((-1, -1), |(a, b)| (a as i64, b as i64));
                let k = format!("q{i}");
                out.int(&format!("{k}.d"), d);
                out.int(&format!("{k}.dh"), dh);
                out.int(&format!("{k}.p1"), p1);
                out.int(&format!("{k}.p2"), p2);
            }
        }
        1 => {
            let Some(n_cases) = cur.read_i32() else { return };
            if !(0..=32).contains(&n_cases) {
                return;
            }
            for c in 0..n_cases {
                let Some(len) = cur.read_i32() else { return };
                if !(0..=64).contains(&len) {
                    return;
                }
                let mut steps = Vec::with_capacity(len as usize);
                for _ in 0..len {
                    let (Some(h), Some(from)) = (cur.read_u64(), cur.read_i32()) else { return };
                    steps.push(OperPathStep { house_id: h as usize, from });
                }
                let mut kept = vec![0_usize; steps.len()];
                let new_len = mission::collapse_same_house_steps_indexed(&mut steps, &mut kept);
                let k = format!("c{c}");
                out.int(&format!("{k}.n"), new_len as i64);
                for i in 0..new_len {
                    out.int(&format!("{k}.{i}.h"), steps[i].house_id as i64);
                    out.int(&format!("{k}.{i}.f"), i64::from(steps[i].from));
                    out.int(&format!("{k}.{i}.k"), kept[i] as i64);
                }
            }
        }
        2 => {
            let Some(n_cases) = cur.read_i32() else { return };
            if !(0..=32).contains(&n_cases) {
                return;
            }
            for c in 0..n_cases {
                let Some(mp) = cur.read_u8() else { return };
                let Some(v_len) = cur.read_i32() else { return };
                if !(0..=128).contains(&v_len) {
                    return;
                }
                let Some(value) = cur.read_bytes(v_len as usize) else { return };
                let Some(s_len) = cur.read_i32() else { return };
                if !(0..=128).contains(&s_len) {
                    return;
                }
                let Some(suffix) = cur.read_bytes(s_len as usize) else { return };
                let Some(t_len) = cur.read_i32() else { return };
                if !(0..=128).contains(&t_len) {
                    return;
                }
                let Some(templ) = cur.read_bytes(t_len as usize) else { return };
                let Some(w_len) = cur.read_i32() else { return };
                if !(0..=128).contains(&w_len) {
                    return;
                }
                let Some(world) = cur.read_bytes(w_len as usize) else { return };

                let value = c_slice(value);
                let suffix = c_slice(suffix);
                let templ = c_slice(templ);
                let world = c_slice(world);
                let multiplayer = (mp & 1) != 0;

                let k = format!("m{c}");
                out.int(
                    &format!("{k}.ew"),
                    i64::from(mission::ends_with_ignore_case(value, suffix)),
                );
                out.int(
                    &format!("{k}.sl"),
                    mission::strip_suffix_len(value.len(), suffix.len()) as i64,
                );
                out.text(&format!("{k}.rt"), mission::get_mission_template_root(multiplayer));
                out.text(
                    &format!("{k}.bp"),
                    &mission::get_mission_template_base_path(multiplayer, templ, world),
                );
            }
        }
        _ => {}
    }
}
