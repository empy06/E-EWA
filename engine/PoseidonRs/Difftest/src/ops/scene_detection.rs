//! Difftest op for `poseidon_world::scene` and `poseidon_world::detection`.

use std::path::Path;

use poseidon_core::math::Vector3;
use poseidon_world::detection::{
    detector_is_inside, detector_set_area, target_fading_accuracy, target_fading_spotability,
    target_limit_error,
};
use poseidon_world::scene::{
    alpha_object_depth, compare_alpha_depth, compare_surface_draw, indicator_angle,
    indicator_watch_angles, select_object_2d_quad_corners, surface_pass_order, SurfaceDrawKey,
};

use super::{no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const SCENE_DETECTION: Op =
    Op { name: "scene_detection", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_bool(&mut self) -> Option<bool> {
        Some((self.read_u8()? & 1) != 0)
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
        let v = f32::from_bits(self.read_i32()? as u32);
        Some(if v.is_finite() { v } else { 0.0 })
    }

    fn read_vec3(&mut self) -> Option<Vector3> {
        Some(Vector3::new(self.read_f32()?, self.read_f32()?, self.read_f32()?))
    }
}

fn push_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

fn push_bool(buf: &mut Vec<u8>, v: bool) {
    buf.push(u8::from(v));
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

fn push_vec3(buf: &mut Vec<u8>, v: Vector3) {
    push_f32(buf, v.x);
    push_f32(buf, v.y);
    push_f32(buf, v.z);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Seed 1: deterministic edge cases covering all 12 ops.
    {
        let mut b = Vec::new();

        // Op 0: alpha_object_depth (zero, negative, NaN/inf sanitized to 0)
        for (cz, r) in [(10.0_f32, 2.5), (0.0, 0.0), (-5.0, 5.0), (f32::NAN, f32::INFINITY)] {
            push_u8(&mut b, 0);
            push_f32(&mut b, cz);
            push_f32(&mut b, r);
        }

        // Op 1: compare_alpha_depth
        for (za, zb) in [(20.0_f32, 10.0), (5.0, 10.0), (10.0, 10.0), (-1.0, -2.0), (0.0, -0.0)] {
            push_u8(&mut b, 1);
            push_f32(&mut b, za);
            push_f32(&mut b, zb);
        }

        // Op 2: surface_pass_order
        for d in [false, true] {
            push_u8(&mut b, 2);
            push_bool(&mut b, d);
        }

        // Op 3: compare_surface_draw
        let keys = [
            (1, 100u64, 1.0_f32, 2, 50u64, 0.0_f32),
            (1, 100, 1.0, 1, 200, 1.0),
            (1, 100, 50.0, 1, 100, 1.0),
            (1, 100, 1.0, 1, 100, 50.0),
            (1, 100, 10.0, 1, 100, 10.0),
        ];
        for (pa, sa, da, pb, sb, db) in keys {
            push_u8(&mut b, 3);
            push_i32(&mut b, pa);
            push_u64(&mut b, sa);
            push_f32(&mut b, da);
            push_i32(&mut b, pb);
            push_u64(&mut b, sb);
            push_f32(&mut b, db);
        }

        // Op 4: select_object_2d_quad_corners (normal + degenerate same-point + rotated)
        let quads = [
            [
                Vector3::new(10.0, 20.0, 0.0),
                Vector3::new(0.0, 20.0, 0.0),
                Vector3::new(10.0, 0.0, 0.0),
                Vector3::new(0.0, 0.0, 0.0),
            ],
            [Vector3::new(1.0, 1.0, 0.0); 4],
            [
                Vector3::new(0.0, 5.0, 0.0),
                Vector3::new(5.0, 0.0, 0.0),
                Vector3::new(0.0, -5.0, 0.0),
                Vector3::new(-5.0, 0.0, 0.0),
            ],
        ];
        for q in quads {
            push_u8(&mut b, 4);
            for p in q {
                push_vec3(&mut b, p);
            }
        }

        // Op 5: indicator_angle (below, zero, mid, one, above, negative range)
        for (val, min_v, inv_r, full) in [
            (-50.0_f32, 0.0, 0.01, 2.0),
            (0.0, 0.0, 0.01, 2.0),
            (50.0, 0.0, 0.01, 2.0),
            (100.0, 0.0, 0.01, 2.0),
            (200.0, 0.0, 0.01, 2.0),
            (5.0, 10.0, -0.1, std::f32::consts::PI),
        ] {
            push_u8(&mut b, 5);
            push_f32(&mut b, val);
            push_f32(&mut b, min_v);
            push_f32(&mut b, inv_r);
            push_f32(&mut b, full);
        }

        // Op 6: indicator_watch_angles (wraparound, negative, reversed)
        for (tod, rev) in [
            (0.0_f32, false),
            (0.25, false),
            (0.25, true),
            (0.999, false),
            (1.0, false),
            (1.5, true),
            (-0.1, false),
        ] {
            push_u8(&mut b, 6);
            push_f32(&mut b, tod);
            push_bool(&mut b, rev);
        }

        // Op 7: detector_set_area (a>b, a<b swap, circle a==b, zero, negative angle)
        for (a, bv, ang, rect) in [
            (5.0_f32, 3.0, 0.0, false),
            (3.0, 5.0, 0.0, true),
            (10.0, 10.0, 45.0, false),
            (2.0, 2.0, -90.0, true),
            (0.0, 0.0, 0.0, false),
            (12.0, 4.0, 33.5, false),
        ] {
            push_u8(&mut b, 7);
            push_f32(&mut b, a);
            push_f32(&mut b, bv);
            push_f32(&mut b, ang);
            push_bool(&mut b, rect);
        }

        // Op 8: detector_is_inside (rect inside/boundary/outside, ellipse inside/boundary/outside, degenerate)
        let origin = Vector3::new(10.0, 0.0, 20.0);
        let rf1 = origin + Vector3::new(5.0, 0.0, 0.0);
        let rf2 = origin + Vector3::new(0.0, 0.0, 3.0);
        for pos in [
            origin,
            origin + Vector3::new(5.0, 0.0, 3.0),
            origin + Vector3::new(5.1, 0.0, 0.0),
            origin + Vector3::new(-5.0, 10.0, -3.0),
        ] {
            push_u8(&mut b, 8);
            push_vec3(&mut b, origin);
            push_f32(&mut b, 5.0);
            push_bool(&mut b, true);
            push_vec3(&mut b, pos);
            push_vec3(&mut b, rf1);
            push_vec3(&mut b, rf2);
        }
        let ef1 = origin - Vector3::new(4.0, 0.0, 0.0);
        let ef2 = origin + Vector3::new(4.0, 0.0, 0.0);
        for pos in [
            origin,
            origin + Vector3::new(5.0, 0.0, 0.0),
            origin + Vector3::new(5.1, 0.0, 0.0),
            origin + Vector3::new(0.0, 50.0, 3.0),
        ] {
            push_u8(&mut b, 8);
            push_vec3(&mut b, origin);
            push_f32(&mut b, 5.0);
            push_bool(&mut b, false);
            push_vec3(&mut b, pos);
            push_vec3(&mut b, ef1);
            push_vec3(&mut b, ef2);
        }

        // Op 9: target_fading_spotability (thresholds + >4 clamp + wraparound)
        for (now, then, spot) in [
            (0i32, 0i32, 2.5_f32),
            (5999, 0, 9.0),
            (6000, 0, 9.0),
            (6000, 0, 2.5),
            (6001, 0, 2.5),
            (36_000, 0, 2.5),
            (300_000, 0, 2.5),
            (i32::MIN + 1000, i32::MAX - 5000, 3.0),
        ] {
            push_u8(&mut b, 9);
            push_i32(&mut b, now);
            push_i32(&mut b, then);
            push_f32(&mut b, spot);
        }

        // Op 10: target_fading_accuracy (thresholds + wraparound)
        for (now, then, acc) in [
            (0i32, 0i32, 4.0_f32),
            (5999, 0, 4.0),
            (6000, 0, 4.0),
            (126_000, 0, 4.0),
            (246_000, 0, 4.0),
            (300_000, 0, 4.0),
            (i32::MIN + 1000, i32::MAX - 5000, 2.0),
        ] {
            push_u8(&mut b, 10);
            push_i32(&mut b, now);
            push_i32(&mut b, then);
            push_f32(&mut b, acc);
        }

        // Op 11: target_limit_error (below, equal, above, zero)
        for (v, err) in [
            (Vector3::new(1.0, 0.0, 0.0), 2.0_f32),
            (Vector3::new(2.0, 0.0, 0.0), 2.0),
            (Vector3::new(10.0, -5.0, 3.0), 4.0),
            (Vector3::ZERO, 0.0),
            (Vector3::new(1.0, 2.0, 3.0), 0.0),
        ] {
            push_u8(&mut b, 11);
            push_vec3(&mut b, v);
            push_f32(&mut b, err);
        }

        out.push(b);
    }

    // Seed 2..4: randomized coverage across all 12 ops.
    let mut rng = Rng::new(0x5c3e_d37c);
    for _ in 0..3 {
        let mut b = Vec::new();
        for _ in 0..48 {
            let op = rng.below(12) as u8;
            push_u8(&mut b, op);
            match op {
                0 | 1 => {
                    push_f32(&mut b, (rng.below(2000) as f32 - 1000.0) * 0.1);
                    push_f32(&mut b, (rng.below(2000) as f32 - 1000.0) * 0.1);
                }
                2 => {
                    push_bool(&mut b, (rng.next() & 1) != 0);
                }
                3 => {
                    push_i32(&mut b, rng.below(3) as i32);
                    push_u64(&mut b, rng.below(5) as u64);
                    push_f32(&mut b, (rng.below(500) as f32) * 0.5);
                    push_i32(&mut b, rng.below(3) as i32);
                    push_u64(&mut b, rng.below(5) as u64);
                    push_f32(&mut b, (rng.below(500) as f32) * 0.5);
                }
                4 => {
                    for _ in 0..4 {
                        let x = (rng.below(200) as f32 - 100.0) * 0.25;
                        let y = (rng.below(200) as f32 - 100.0) * 0.25;
                        push_vec3(&mut b, Vector3::new(x, y, 0.0));
                    }
                }
                5 => {
                    push_f32(&mut b, (rng.below(400) as f32 - 100.0) * 0.5);
                    push_f32(&mut b, (rng.below(100) as f32 - 50.0) * 0.5);
                    push_f32(&mut b, (rng.below(100) as f32) * 0.01);
                    push_f32(&mut b, (rng.below(628) as f32) * 0.01);
                }
                6 => {
                    push_f32(&mut b, (rng.below(2000) as f32 - 200.0) * 0.001);
                    push_bool(&mut b, (rng.next() & 1) != 0);
                }
                7 => {
                    push_f32(&mut b, (rng.below(100) as f32) * 0.5);
                    push_f32(&mut b, (rng.below(100) as f32) * 0.5);
                    push_f32(&mut b, (rng.below(720) as f32 - 360.0) * 0.5);
                    push_bool(&mut b, (rng.next() & 1) != 0);
                }
                8 => {
                    let ox = (rng.below(100) as f32 - 50.0) * 0.5;
                    let oz = (rng.below(100) as f32 - 50.0) * 0.5;
                    let origin = Vector3::new(ox, 0.0, oz);
                    push_vec3(&mut b, origin);
                    push_f32(&mut b, 1.0 + (rng.below(20) as f32) * 0.5);
                    push_bool(&mut b, (rng.next() & 1) != 0);
                    push_vec3(
                        &mut b,
                        Vector3::new(
                            ox + (rng.below(40) as f32 - 20.0) * 0.5,
                            (rng.below(20) as f32) * 0.5,
                            oz + (rng.below(40) as f32 - 20.0) * 0.5,
                        ),
                    );
                    push_vec3(&mut b, origin + Vector3::new(1.0 + rng.below(10) as f32, 0.0, 0.0));
                    push_vec3(&mut b, origin + Vector3::new(0.0, 0.0, 1.0 + rng.below(10) as f32));
                }
                9 | 10 => {
                    let then_ms = rng.below(100_000) as i32;
                    let now_ms = then_ms + rng.below(300_000) as i32;
                    push_i32(&mut b, now_ms);
                    push_i32(&mut b, then_ms);
                    push_f32(&mut b, (rng.below(500) as f32) * 0.01);
                }
                11 => {
                    push_vec3(
                        &mut b,
                        Vector3::new(
                            (rng.below(200) as f32 - 100.0) * 0.25,
                            (rng.below(200) as f32 - 100.0) * 0.25,
                            (rng.below(200) as f32 - 100.0) * 0.25,
                        ),
                    );
                    push_f32(&mut b, (rng.below(100) as f32) * 0.25);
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
    let mut step = 0usize;

    while let Some(op) = cur.read_u8() {
        if step >= 128 {
            break;
        }
        let key = format!("op{step}");
        step += 1;
        match op % 12 {
            0 => {
                let (Some(cz), Some(r)) = (cur.read_f32(), cur.read_f32()) else { return };
                out.float(&key, alpha_object_depth(cz, r));
            }
            1 => {
                let (Some(za), Some(zb)) = (cur.read_f32(), cur.read_f32()) else { return };
                out.int(&key, compare_alpha_depth(za, zb));
            }
            2 => {
                let Some(is_decal) = cur.read_bool() else { return };
                out.int(&key, surface_pass_order(is_decal));
            }
            3 => {
                let (Some(pa), Some(sa), Some(da), Some(pb), Some(sb), Some(db)) = (
                    cur.read_i32(),
                    cur.read_u64(),
                    cur.read_f32(),
                    cur.read_i32(),
                    cur.read_u64(),
                    cur.read_f32(),
                ) else {
                    return;
                };
                let a = SurfaceDrawKey { pass_order: pa, shape: sa, distance2: da };
                let b = SurfaceDrawKey { pass_order: pb, shape: sb, distance2: db };
                out.int(&key, compare_surface_draw(&a, &b));
            }
            4 => {
                let (Some(p0), Some(p1), Some(p2), Some(p3)) =
                    (cur.read_vec3(), cur.read_vec3(), cur.read_vec3(), cur.read_vec3())
                else {
                    return;
                };
                let pos = [p0, p1, p2, p3];
                let c = select_object_2d_quad_corners(&pos, &[0, 1, 2, 3]);
                out.int(&format!("{key}.bl"), c.bottom_left);
                out.int(&format!("{key}.br"), c.bottom_right);
                out.int(&format!("{key}.tl"), c.top_left);
                out.int(&format!("{key}.tr"), c.top_right);
            }
            5 => {
                let (Some(val), Some(min_v), Some(inv_r), Some(full)) =
                    (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32())
                else {
                    return;
                };
                out.float(&key, indicator_angle(val, min_v, inv_r, full));
            }
            6 => {
                let (Some(tod), Some(rev)) = (cur.read_f32(), cur.read_bool()) else { return };
                let w = indicator_watch_angles(tod, rev);
                out.floats(&key, &[w.hour, w.minute]);
            }
            7 => {
                let (Some(a), Some(bv), Some(ang), Some(rect)) =
                    (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_bool())
                else {
                    return;
                };
                let area = detector_set_area(a, bv, ang, rect);
                out.floats(&key, &[area.a, area.b, area.e, area.sin_angle, area.cos_angle]);
                out.int(&format!("{key}.rect"), i64::from(area.rectangular));
            }
            8 => {
                let (Some(origin), Some(a), Some(rect), Some(pos), Some(f1), Some(f2)) = (
                    cur.read_vec3(),
                    cur.read_f32(),
                    cur.read_bool(),
                    cur.read_vec3(),
                    cur.read_vec3(),
                    cur.read_vec3(),
                ) else {
                    return;
                };
                out.int(&key, i64::from(detector_is_inside(origin, a, rect, pos, f1, f2)));
            }
            9 => {
                let (Some(now), Some(then), Some(spot)) =
                    (cur.read_i32(), cur.read_i32(), cur.read_f32())
                else {
                    return;
                };
                out.float(&key, target_fading_spotability(now, then, spot));
            }
            10 => {
                let (Some(now), Some(then), Some(acc)) =
                    (cur.read_i32(), cur.read_i32(), cur.read_f32())
                else {
                    return;
                };
                out.float(&key, target_fading_accuracy(now, then, acc));
            }
            11 => {
                let (Some(v), Some(err)) = (cur.read_vec3(), cur.read_f32()) else { return };
                let lim = target_limit_error(v, err);
                out.floats(&key, &[lim.x, lim.y, lim.z]);
            }
            _ => unreachable!(),
        }
    }
}
