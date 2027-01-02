use std::path::Path;

use poseidon_world::terrain::{
    Occlusion, OcclusionPoly, CLIP_BACK, CLIP_BOTTOM, CLIP_FRONT, CLIP_LEFT, CLIP_RIGHT, CLIP_TOP,
    MAX_POLY,
};

use super::{no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const TERRAIN_OCCLUSION: Op =
    Op { name: "terrain_occlusion", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_i8(&mut self) -> Option<i8> {
        Some(self.read_u8()? as i8)
    }

    fn read_i32(&mut self) -> Option<i32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_u32(&mut self) -> Option<u32> {
        Some(self.read_i32()? as u32)
    }

    fn read_finite_f32(&mut self) -> Option<f32> {
        let v = f32::from_bits(self.read_u32()?);
        Some(if v.is_finite() { v } else { 0.0 })
    }

    fn read_vec3(&mut self) -> Option<[f32; 3]> {
        Some([self.read_finite_f32()?, self.read_finite_f32()?, self.read_finite_f32()?])
    }
}

fn push_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

fn push_i8(buf: &mut Vec<u8>, v: i8) {
    buf.push(v as u8);
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_vec3(buf: &mut Vec<u8>, v: [f32; 3]) {
    push_f32(buf, v[0]);
    push_f32(buf, v[1]);
    push_f32(buf, v[2]);
}

fn dump_poly(out: &mut Dump, prefix: &str, poly: &OcclusionPoly) {
    out.int(&format!("{prefix}.n"), poly.len() as i32);
    for (i, v) in poly.vertices().iter().enumerate() {
        out.float(&format!("{prefix}.v{i}.x"), v[0]);
        out.float(&format!("{prefix}.v{i}.y"), v[1]);
        out.float(&format!("{prefix}.v{i}.z"), v[2]);
    }
}

fn dump_buffer(out: &mut Dump, prefix: &str, occ: &Occlusion) {
    let raw: Vec<u8> = occ.data().iter().map(|&b| b as u8).collect();
    out.blob(prefix, &raw);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Deterministic edge-case script covering every OcclusionPoly and Occlusion op.
    {
        let mut b = Vec::new();
        push_i32(&mut b, 16); // w
        push_i32(&mut b, 16); // h

        // Op 0: set poly (quad in front of camera)
        push_u8(&mut b, 0);
        push_u8(&mut b, 4);
        push_vec3(&mut b, [-2.0, -1.5, 0.5]);
        push_vec3(&mut b, [2.0, -1.5, 0.5]);
        push_vec3(&mut b, [2.0, 2.0, 3.0]);
        push_vec3(&mut b, [-2.0, 2.0, 3.0]);

        // Op 1: clip_plane
        push_u8(&mut b, 1);
        push_vec3(&mut b, [0.0, 0.0, 1.0]);
        push_f32(&mut b, -1.0);

        // Op 2: clip (6-plane frustum)
        push_u8(&mut b, 2);
        push_f32(&mut b, 1.0);
        push_f32(&mut b, 10.0);
        push_u32(&mut b, CLIP_FRONT | CLIP_BACK | CLIP_LEFT | CLIP_RIGHT | CLIP_TOP | CLIP_BOTTOM);

        // Op 4: transform
        push_u8(&mut b, 4);
        let m = [1.0, 0.0, 0.0, 0.1, 0.0, 1.0, 0.0, -0.2, 0.0, 0.0, 1.0, 2.0];
        for v in m {
            push_f32(&mut b, v);
        }

        // Op 5: sum_xy_volume
        push_u8(&mut b, 5);
        // Op 6: sum_cross_products
        push_u8(&mut b, 6);
        // Op 7: sum_positions
        push_u8(&mut b, 7);

        // Op 3: perspective
        push_u8(&mut b, 3);

        // Op 8: occ clear
        push_u8(&mut b, 8);

        // Op 9: render_span
        push_u8(&mut b, 9);
        push_i32(&mut b, 2);
        push_i32(&mut b, 3);
        push_i32(&mut b, 5);
        push_i8(&mut b, 12);

        // Op 10: render_projected_poly (valid screen-space triangle)
        push_u8(&mut b, 0);
        push_u8(&mut b, 3);
        push_vec3(&mut b, [-0.5, -0.5, 40.0]);
        push_vec3(&mut b, [0.5, 0.0, 40.0]);
        push_vec3(&mut b, [-0.5, 0.5, 40.0]);
        push_u8(&mut b, 10);

        // Op 11: test_rect
        push_u8(&mut b, 11);
        push_i32(&mut b, 6);
        push_i32(&mut b, 6);
        push_i32(&mut b, 4);
        push_i32(&mut b, 4);
        push_i8(&mut b, 117);

        // Op 12: test_projected_bbox
        push_u8(&mut b, 12);
        push_vec3(&mut b, [-0.1, -0.1, 20.0]);
        push_vec3(&mut b, [0.1, 0.1, 20.0]);

        // Op 13: test_point (visible + negative Z)
        push_u8(&mut b, 13);
        push_vec3(&mut b, [0.0, 0.0, 20.0]);
        push_u8(&mut b, 13);
        push_vec3(&mut b, [0.0, 0.0, -5.0]);

        // Op 14: sample_coverage
        push_u8(&mut b, 14);
        push_i32(&mut b, 8);
        push_i32(&mut b, 8);
        push_i32(&mut b, 2);
        push_i32(&mut b, 2);
        push_i8(&mut b, 120);

        out.push(b);
    }

    // Randomized scripts.
    let mut rng = Rng::new(0x7e57_0cc1);
    for _ in 0..8 {
        let mut b = Vec::new();
        let w = 8 + (rng.below(17) as i32);
        let h = w; // keep square so C++ RenderProjectedPoly restTotal=_h-curC stays in bounds
        push_i32(&mut b, w);
        push_i32(&mut b, h);
        let ops = 12 + rng.below(16);
        for _ in 0..ops {
            let op = rng.below(15) as u8;
            push_u8(&mut b, op);
            match op {
                0 => {
                    let count = rng.below(8) as u8;
                    push_u8(&mut b, count);
                    for _ in 0..count {
                        let x = (rng.below(200) as f32 - 100.0) * 0.02;
                        let y = (rng.below(200) as f32 - 100.0) * 0.02;
                        let z = (rng.below(100) as f32) * 0.5 + 0.5;
                        push_vec3(&mut b, [x, y, z]);
                    }
                }
                1 => {
                    push_vec3(
                        &mut b,
                        [(rng.below(3) as f32) - 1.0, (rng.below(3) as f32) - 1.0, 1.0],
                    );
                    push_f32(&mut b, (rng.below(20) as f32 - 10.0) * 0.25);
                }
                2 => {
                    push_f32(&mut b, 0.1 + (rng.below(5) as f32) * 0.2);
                    push_f32(&mut b, 5.0 + (rng.below(20) as f32));
                    push_u32(&mut b, (rng.next() & 0x3f) as u32);
                }
                3 | 5 | 6 | 7 | 8 | 10 => {}
                4 => {
                    for _ in 0..12 {
                        push_f32(&mut b, (rng.below(200) as f32 - 100.0) * 0.02);
                    }
                }
                9 => {
                    push_i32(&mut b, rng.below(w as usize) as i32);
                    push_i32(&mut b, rng.below(h as usize) as i32);
                    push_i32(&mut b, rng.below(h as usize) as i32);
                    push_i8(&mut b, (rng.below(256) as i32 - 128) as i8);
                }
                11 => {
                    let x = rng.below(w as usize) as i32;
                    let y = rng.below(h as usize) as i32;
                    let rw = 1 + rng.below((w - x).max(1) as usize) as i32;
                    let rh = 1 + rng.below((h - y).max(1) as usize) as i32;
                    push_i32(&mut b, x);
                    push_i32(&mut b, y);
                    push_i32(&mut b, rw);
                    push_i32(&mut b, rh);
                    push_i8(&mut b, (rng.below(256) as i32 - 128) as i8);
                }
                12 => {
                    let x0 = (rng.below(200) as f32 - 100.0) * 0.01;
                    let y0 = (rng.below(200) as f32 - 100.0) * 0.01;
                    let x1 = x0 + (rng.below(50) as f32) * 0.01;
                    let y1 = y0 + (rng.below(50) as f32) * 0.01;
                    let z = (rng.below(200) as f32) * 0.5;
                    push_vec3(&mut b, [x0, y0, z]);
                    push_vec3(&mut b, [x1, y1, z + 1.0]);
                }
                13 => {
                    let x = (rng.below(200) as f32 - 100.0) * 0.02;
                    let y = (rng.below(200) as f32 - 100.0) * 0.02;
                    let z = (rng.below(200) as f32 - 20.0) * 0.5;
                    push_vec3(&mut b, [x, y, z]);
                }
                14 => {
                    push_i32(&mut b, rng.below(w as usize) as i32);
                    push_i32(&mut b, rng.below(h as usize) as i32);
                    push_i32(&mut b, rng.below(5) as i32);
                    push_i32(&mut b, rng.below(5) as i32);
                    push_i8(&mut b, (rng.below(256) as i32 - 128) as i8);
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
    let w = cur.read_i32().unwrap_or(8).clamp(1, 64) as usize;
    let h = cur.read_i32().unwrap_or(8).clamp(1, 64) as usize;

    let mut poly = OcclusionPoly::new();
    let mut occ = Occlusion::new(w, h);
    let mut span_occ = Occlusion::new(w, h);
    let mut step = 0usize;

    while let Some(op) = cur.read_u8() {
        if step >= 128 {
            break;
        }
        let key = format!("op{step}");
        step += 1;
        match op % 15 {
            0 => {
                let Some(n) = cur.read_u8() else { return };
                poly.clear();
                let count = usize::from(n).min(MAX_POLY);
                for _ in 0..count {
                    let Some(v) = cur.read_vec3() else { return };
                    poly.add(v);
                }
                dump_poly(out, &key, &poly);
            }
            1 => {
                let (Some(normal), Some(d)) = (cur.read_vec3(), cur.read_finite_f32()) else {
                    return;
                };
                let mut res = OcclusionPoly::new();
                let changed = poly.clip_plane(&mut res, normal, d);
                out.int(&format!("{key}.changed"), i32::from(changed));
                dump_poly(out, &key, &res);
            }
            2 => {
                let (Some(c_near), Some(c_far), Some(flags)) =
                    (cur.read_finite_f32(), cur.read_finite_f32(), cur.read_u32())
                else {
                    return;
                };
                poly.clip(c_near, c_far, flags);
                dump_poly(out, &key, &poly);
            }
            3 => {
                // Guard against exact zero Z to avoid inf/NaN differences on degenerate fuzz inputs.
                let safe = poly.vertices().iter().all(|v| v[2].abs() > 1e-6);
                if safe {
                    poly.perspective();
                }
                dump_poly(out, &key, &poly);
            }
            4 => {
                let mut m = [0.0_f32; 12];
                for slot in &mut m {
                    let Some(v) = cur.read_finite_f32() else { return };
                    *slot = v;
                }
                poly.transform(&m);
                dump_poly(out, &key, &poly);
            }
            5 => {
                let mut vol = 0.0_f32;
                let mut cov = [0.0_f32; 3];
                poly.sum_xy_volume(&mut vol, &mut cov);
                out.float(&format!("{key}.vol"), vol);
                out.float(&format!("{key}.cov.x"), cov[0]);
                out.float(&format!("{key}.cov.y"), cov[1]);
                out.float(&format!("{key}.cov.z"), cov[2]);
            }
            6 => {
                let mut sum = [0.0_f32; 3];
                poly.sum_cross_products(&mut sum);
                out.float(&format!("{key}.cx"), sum[0]);
                out.float(&format!("{key}.cy"), sum[1]);
                out.float(&format!("{key}.cz"), sum[2]);
            }
            7 => {
                let mut sum = [0.0_f32; 3];
                let mut count = 0i32;
                poly.sum_positions(&mut sum, &mut count);
                out.float(&format!("{key}.sx"), sum[0]);
                out.float(&format!("{key}.sy"), sum[1]);
                out.float(&format!("{key}.sz"), sum[2]);
                out.int(&format!("{key}.count"), count);
            }
            8 => {
                occ.clear();
                span_occ.clear();
                dump_buffer(out, &format!("{key}.buf"), &occ);
            }
            9 => {
                let (Some(x), Some(y_beg), Some(height), Some(z)) =
                    (cur.read_i32(), cur.read_i32(), cur.read_i32(), cur.read_i8())
                else {
                    return;
                };
                if x >= 0 && (x as usize) < w && y_beg >= 0 && height >= 0 {
                    span_occ.render_span(x as usize, y_beg as usize, height as usize, z);
                }
                dump_buffer(out, &format!("{key}.buf"), &span_occ);
            }
            10 => {
                occ.render_projected_poly(&poly);
                dump_buffer(out, &format!("{key}.buf"), &occ);
            }
            11 => {
                let (Some(x), Some(y), Some(rw), Some(rh), Some(max_z)) =
                    (cur.read_i32(), cur.read_i32(), cur.read_i32(), cur.read_i32(), cur.read_i8())
                else {
                    return;
                };
                if x >= 0 && y >= 0 && rw > 0 && rh > 0 {
                    let ux = (x as usize).min(w.saturating_sub(1));
                    let uy = (y as usize).min(h.saturating_sub(1));
                    let urw = (rw as usize).min(w - ux);
                    let urh = (rh as usize).min(h - uy);
                    out.int(
                        &format!("{key}.rect"),
                        i32::from(span_occ.test_rect(ux, uy, urw, urh, max_z)),
                    );
                }
            }
            12 => {
                let (Some(min_v), Some(max_v)) = (cur.read_vec3(), cur.read_vec3()) else { return };
                out.int(&format!("{key}.bbox"), i32::from(occ.test_projected_bbox(min_v, max_v)));
            }
            13 => {
                let Some(pos) = cur.read_vec3() else { return };
                out.int(&format!("{key}.pt"), i32::from(occ.test_point(pos)));
            }
            14 => {
                let (Some(x), Some(y), Some(sx), Some(sy), Some(nz)) =
                    (cur.read_i32(), cur.read_i32(), cur.read_i32(), cur.read_i32(), cur.read_i8())
                else {
                    return;
                };
                out.float(&format!("{key}.cov"), occ.sample_coverage(x, y, sx, sy, nz));
            }
            _ => unreachable!(),
        }
    }
}
