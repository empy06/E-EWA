//! Difftest op for Round 6 Slice B (AI & Game deeper leaves):
//! `BuildLicensePlateTextFrame`, `JoinUnitNumbers`, and
//! `MissionPathLoader::Loader::DescribeMissionFile`.

use std::path::Path;

use poseidon_game::ai::{self, LicensePlateTextTuning};
use poseidon_game::mission;

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[AI_GAME_R6];

pub const AI_GAME_R6: Op =
    Op { name: "ai_game_r6", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_f32(&mut self) -> Option<f32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(f32::from_le_bytes(slice.try_into().ok()?))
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

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_vec3(buf: &mut Vec<u8>, v: [f32; 3]) {
    for c in v {
        push_f32(buf, c);
    }
}

fn push_str(buf: &mut Vec<u8>, s: &[u8]) {
    push_i32(buf, s.len() as i32);
    buf.extend_from_slice(s);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 0: BuildLicensePlateTextFrame (normal, tilted, zero normal, zero up, collinear).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        #[allow(clippy::type_complexity)]
        let cases: &[([f32; 3], [f32; 3], [f32; 3], f32, [f32; 5])] = &[
            ([1.0, 2.0, 3.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], 0.25, [0.8, -3.0, 0.5, 0.01, 0.0]),
            (
                [-5.25, 1.5, 12.75],
                [0.3, -0.4, 0.85],
                [0.1, 0.98, 0.15],
                0.42,
                [1.25, -2.5, 0.35, 0.02, 0.5],
            ),
            ([1.0, 2.0, 3.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0, [0.8, -3.0, 0.5, 0.01, 0.0]),
            ([4.0, 5.0, 6.0], [0.0, 1.0, 0.0], [0.0, 1.0, 0.0], 2.0, [0.8, -3.0, 0.5, 0.01, 0.0]),
            ([0.0, 0.0, 0.0], [0.0, 0.0, 2.0], [0.0, 0.0, 0.0], 1.5, [0.9, 1.0, -1.0, 0.05, 0.0]),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(center, normal, model_up, size, tuning) in cases {
            push_vec3(&mut b, center);
            push_vec3(&mut b, normal);
            push_vec3(&mut b, model_up);
            push_f32(&mut b, size);
            for t in tuning {
                push_f32(&mut b, t);
            }
        }
        out.push(b);
    }

    // Seed 1: JoinUnitNumbers (negative/zero count, empty, sparse, all 32 bits).
    {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        let cases: &[(i32, &[u8])] = &[
            (-5, &[]),
            (0, &[1, 1, 1]),
            (4, &[0, 0, 0, 0]),
            (8, &[0, 1, 1, 0, 0, 1, 1, 1]),
            (1, &[1]),
            (2, &[1, 0, 1, 1]),
            (
                32,
                &[
                    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
                    1, 1, 1, 1, 1, 1,
                ],
            ),
            (16, &[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 1]),
        ];
        push_i32(&mut b, cases.len() as i32);
        for &(count, bits) in cases {
            push_i32(&mut b, count);
            push_i32(&mut b, bits.len() as i32);
            b.extend_from_slice(bits);
        }
        out.push(b);
    }

    // Seed 2: MissionPathLoader::Loader::DescribeMissionFile.
    {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        let cases: &[&[u8]] = &[
            b"C:\\Missions\\MyMission.Eden\\mission.sqm",
            b"/tmp/demo.noe/MiSsIoN.sQm",
            b"coop.malden\\MISSION.SQM",
            b"a/b.v1.2.abel/mission.sqm",
            b"",
            b"mission.sqm",
            b"folder.eden/other.sqm",
            b"dir/nodot/mission.sqm",
            b"dir/.eden/mission.sqm",
            b"dir/name./mission.sqm",
            b"dir/./mission.sqm",
            b"/mission.sqm",
        ];
        push_i32(&mut b, cases.len() as i32);
        for s in cases {
            push_str(&mut b, s);
        }
        out.push(b);
    }

    Ok(out)
}

fn dump_vec3_hex(out: &mut Dump, prefix: &str, v: [f32; 3]) {
    out.text(&format!("{prefix}.x"), format!("{:08x}", v[0].to_bits()).as_bytes());
    out.text(&format!("{prefix}.y"), format!("{:08x}", v[1].to_bits()).as_bytes());
    out.text(&format!("{prefix}.z"), format!("{:08x}", v[2].to_bits()).as_bytes());
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let Some(n_cases) = cur.read_i32() else { return };
            if !(0..=64).contains(&n_cases) {
                return;
            }
            for i in 0..n_cases {
                let (
                    Some(cx),
                    Some(cy),
                    Some(cz),
                    Some(nx),
                    Some(ny),
                    Some(nz),
                    Some(ux),
                    Some(uy),
                    Some(uz),
                    Some(size),
                    Some(width_scale),
                    Some(horizontal_offset),
                    Some(vertical_offset),
                    Some(surface_offset),
                    Some(softness),
                ) = (
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                    cur.read_f32(),
                )
                else {
                    return;
                };
                let tuning = LicensePlateTextTuning {
                    width_scale,
                    horizontal_offset,
                    vertical_offset,
                    surface_offset,
                    softness,
                };
                let frame = ai::build_license_plate_text_frame(
                    [cx, cy, cz],
                    [nx, ny, nz],
                    [ux, uy, uz],
                    size,
                    tuning,
                );
                let k = format!("f{i}");
                dump_vec3_hex(out, &format!("{k}.o"), frame.origin);
                dump_vec3_hex(out, &format!("{k}.u"), frame.up);
                dump_vec3_hex(out, &format!("{k}.r"), frame.right);
            }
        }
        1 => {
            let Some(n_cases) = cur.read_i32() else { return };
            if !(0..=64).contains(&n_cases) {
                return;
            }
            for i in 0..n_cases {
                let (Some(count), Some(len)) = (cur.read_i32(), cur.read_i32()) else { return };
                if !(0..=64).contains(&len) {
                    return;
                }
                let Some(bits) = cur.read_bytes(len as usize) else { return };
                let clamped_bits = &bits[..bits.len().min(32)];
                let joined = if count <= 0 {
                    String::new()
                } else {
                    ai::join_unit_numbers(clamped_bits, count as usize)
                };
                out.text(&format!("u{i}"), joined.as_bytes());
            }
        }
        2 => {
            let Some(n_cases) = cur.read_i32() else { return };
            if !(0..=64).contains(&n_cases) {
                return;
            }
            for i in 0..n_cases {
                let Some(len) = cur.read_i32() else { return };
                if !(0..=256).contains(&len) {
                    return;
                }
                let Some(bytes) = cur.read_bytes(len as usize) else { return };
                let k = format!("m{i}");
                if let Some(spans) = mission::describe_mission_file_spans(bytes) {
                    let normalized: Vec<u8> =
                        bytes.iter().map(|&b| if b == b'\\' { b'/' } else { b }).collect();
                    out.int(&format!("{k}.ok"), 1);
                    out.text(&format!("{k}.fp"), &normalized);
                    out.text(
                        &format!("{k}.pd"),
                        &normalized[spans.parent_dir.0..spans.parent_dir.1],
                    );
                    out.text(
                        &format!("{k}.mn"),
                        &normalized[spans.mission_name.0..spans.mission_name.1],
                    );
                    out.text(
                        &format!("{k}.wn"),
                        &normalized[spans.world_name.0..spans.world_name.1],
                    );
                } else {
                    out.int(&format!("{k}.ok"), 0);
                }
            }
        }
        _ => {}
    }
}
