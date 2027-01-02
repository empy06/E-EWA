//! Difftest op for Round 7 `poseidon-world` slices:
//! - Terrain: `LandscapeLod.hpp` (13 pure LOD/geometry/height functions)
//! - Simulation: `Collisions.cpp` (`ObjRadiusRectangle` both overloads)

use std::path::Path;

use poseidon_world::sim::{obj_radius_rectangle, obj_radius_rectangle_moving};
use poseidon_world::terrain::{
    align_to_segment_beg, align_to_segment_end, compute_effective_subdiv_count, compute_lod_stride,
    compute_lod_thresholds, compute_segment_lod, compute_terrain_normal, compute_vertex_count,
    estimate_cache_size, height_to_short_lod, interpolate_height, interpolate_height_derivatives,
    short_to_height_lod,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[WORLD_R7];

pub const WORLD_R7: Op = Op { name: "world_r7", extension: "bin", seeds, prepare: no_setup, run };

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
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(f32::from_bits(u32::from_le_bytes(slice.try_into().ok()?)))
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

fn push_f32_hex(out: &mut Dump, key: &str, v: f32) {
    let bits = if v.is_nan() { 0x7fc0_0000 } else { v.to_bits() };
    out.text(key, format!("0x{bits:08x}").as_bytes());
}

fn push_seg_lod_seed(
    out: &mut Vec<Vec<u8>>,
    seg_x: i32,
    seg_z: i32,
    cam_x: f32,
    cam_z: f32,
    land_grid: f32,
    max_n: i32,
) {
    let mut b = Vec::new();
    push_u8(&mut b, 0);
    push_i32(&mut b, seg_x);
    push_i32(&mut b, seg_z);
    push_f32(&mut b, cam_x);
    push_f32(&mut b, cam_z);
    push_f32(&mut b, land_grid);
    push_i32(&mut b, max_n);
    out.push(b);
}

fn push_lod_thresh_seed(out: &mut Vec<Vec<u8>>, land_grid: f32, max_n: i32) {
    let mut b = Vec::new();
    push_u8(&mut b, 1);
    push_f32(&mut b, land_grid);
    push_i32(&mut b, max_n);
    out.push(b);
}

fn push_stride_seed(out: &mut Vec<Vec<u8>>, seg_size: i32, subdiv: i32, lod: i32) {
    let mut b = Vec::new();
    push_u8(&mut b, 2);
    push_i32(&mut b, seg_size);
    push_i32(&mut b, subdiv);
    push_i32(&mut b, lod);
    out.push(b);
}

fn push_align_seed(out: &mut Vec<Vec<u8>>, coord: i32) {
    let mut b = Vec::new();
    push_u8(&mut b, 3);
    push_i32(&mut b, coord);
    out.push(b);
}

fn push_cache_seed(out: &mut Vec<Vec<u8>>, horiz: f32, land_grid: f32) {
    let mut b = Vec::new();
    push_u8(&mut b, 4);
    push_f32(&mut b, horiz);
    push_f32(&mut b, land_grid);
    out.push(b);
}

fn push_normal_seed(
    out: &mut Vec<Vec<u8>>,
    x_delta: f32,
    z_delta: f32,
    grid: f32,
    lod_stride: i32,
) {
    let mut b = Vec::new();
    push_u8(&mut b, 5);
    push_f32(&mut b, x_delta);
    push_f32(&mut b, z_delta);
    push_f32(&mut b, grid);
    push_i32(&mut b, lod_stride);
    out.push(b);
}

fn push_height_conv_seed(out: &mut Vec<Vec<u8>>, s: i16, h: f32) {
    let mut b = Vec::new();
    push_u8(&mut b, 6);
    push_i16(&mut b, s);
    push_f32(&mut b, h);
    out.push(b);
}

fn push_interp_seed(out: &mut Vec<Vec<u8>>, x_in: f32, z_in: f32, y4: [f32; 4], inv_grid: f32) {
    let mut b = Vec::new();
    push_u8(&mut b, 7);
    push_f32(&mut b, x_in);
    push_f32(&mut b, z_in);
    for v in y4 {
        push_f32(&mut b, v);
    }
    push_f32(&mut b, inv_grid);
    out.push(b);
}

#[allow(clippy::too_many_arguments)]
fn push_rect_moving_seed(
    out: &mut Vec<Vec<u8>>,
    ox: f32,
    oz: f32,
    nx: f32,
    nz: f32,
    radius: f32,
    inv_grid: f32,
    obj_range: i32,
) {
    let mut b = Vec::new();
    push_u8(&mut b, 8);
    push_f32(&mut b, ox);
    push_f32(&mut b, oz);
    push_f32(&mut b, nx);
    push_f32(&mut b, nz);
    push_f32(&mut b, radius);
    push_f32(&mut b, inv_grid);
    push_i32(&mut b, obj_range);
    out.push(b);
}

fn push_rect_static_seed(
    out: &mut Vec<Vec<u8>>,
    ox: f32,
    oz: f32,
    radius: f32,
    inv_grid: f32,
    obj_range: i32,
) {
    let mut b = Vec::new();
    push_u8(&mut b, 9);
    push_f32(&mut b, ox);
    push_f32(&mut b, oz);
    push_f32(&mut b, radius);
    push_f32(&mut b, inv_grid);
    push_i32(&mut b, obj_range);
    out.push(b);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Tag 0: ComputeSegmentLod
    push_seg_lod_seed(&mut out, 0, 0, 200.0, 200.0, 50.0, 64);
    push_seg_lod_seed(&mut out, 0, 0, 800.0, 200.0, 50.0, 64);
    push_seg_lod_seed(&mut out, 0, 0, 1500.0, 1500.0, 50.0, 64);
    push_seg_lod_seed(&mut out, -8, -8, -200.0, -200.0, 50.0, 64);
    push_seg_lod_seed(&mut out, 0, 0, 200.0, 200.0, 50.0, 0);
    push_seg_lod_seed(&mut out, 0, 0, 201.0, 200.0, 50.0, 0);

    // Tag 1: ComputeLodThresholds
    push_lod_thresh_seed(&mut out, 50.0, 0);
    push_lod_thresh_seed(&mut out, 50.0, 64);
    push_lod_thresh_seed(&mut out, 12.5, 256);

    // Tag 2: ComputeLodStride / ComputeEffectiveSubdivCount / ComputeVertexCount
    push_stride_seed(&mut out, 8, 0, 0);
    push_stride_seed(&mut out, 8, 2, 0);
    push_stride_seed(&mut out, 8, 2, 1);
    push_stride_seed(&mut out, 8, 2, 2);
    push_stride_seed(&mut out, 8, 2, 4);
    push_stride_seed(&mut out, 0, 3, 1);

    // Tag 3: AlignToSegmentBeg / AlignToSegmentEnd
    for c in [0, 1, 7, 8, 9, -1, -7, -8, -9, 1023, -1023] {
        push_align_seed(&mut out, c);
    }

    // Tag 4: EstimateCacheSize
    push_cache_seed(&mut out, 0.0, 50.0);
    push_cache_seed(&mut out, 500.0, 50.0);
    push_cache_seed(&mut out, 1200.0, 50.0);
    push_cache_seed(&mut out, 2500.0, 12.5);
    push_cache_seed(&mut out, 100000.0, 1.0);

    // Tag 5: ComputeTerrainNormal
    push_normal_seed(&mut out, 0.0, 0.0, 50.0, 1);
    push_normal_seed(&mut out, 10.0, -5.0, 10.0, 2);
    push_normal_seed(&mut out, -3.5, 7.25, 25.0, 4);
    push_normal_seed(&mut out, 1.0, 2.0, 0.0, 1);

    // Tag 6: ShortToHeightLod / HeightToShortLod
    push_height_conv_seed(&mut out, 0, 0.0);
    push_height_conv_seed(&mut out, 100, 4.5);
    push_height_conv_seed(&mut out, -123, -0.01);
    push_height_conv_seed(&mut out, 1000, 50.25);

    // Tag 7: InterpolateHeight / InterpolateHeightDerivatives
    push_interp_seed(&mut out, 0.25, 0.5, [0.0, 4.0, 8.0, 100.0], 0.25);
    push_interp_seed(&mut out, 0.5, 0.5, [0.0, 4.0, 8.0, 100.0], 0.25);
    push_interp_seed(&mut out, 0.75, 0.75, [0.0, 4.0, 8.0, 20.0], 0.25);
    push_interp_seed(&mut out, 0.3, 0.7, [-12.5, 3.25, 7.5, -2.0], 0.02);
    push_interp_seed(&mut out, 0.3001, 0.7, [-12.5, 3.25, 7.5, -2.0], 0.02);

    // Tag 8: ObjRadiusRectangle (moving)
    push_rect_moving_seed(&mut out, 100.0, 200.0, 300.0, 50.0, 25.0, 0.02, 256);
    push_rect_moving_seed(&mut out, 300.0, 200.0, 100.0, 50.0, 0.0, 0.02, 256);
    push_rect_moving_seed(&mut out, -500.0, -500.0, -100.0, -100.0, 10.0, 0.02, 256);
    push_rect_moving_seed(&mut out, 20000.0, 20000.0, 20500.0, 19500.0, 50.0, 0.02, 256);

    // Tag 9: ObjRadiusRectangle (static)
    push_rect_static_seed(&mut out, 500.0, 1000.0, 50.0, 0.02, 256);
    push_rect_static_seed(&mut out, -200.0, -50.0, 10.0, 0.02, 256);
    push_rect_static_seed(&mut out, 20000.0, 20000.0, 100.0, 0.02, 256);
    push_rect_static_seed(&mut out, 0.0, 0.0, 0.0, 0.02, 256);

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let (Some(sx), Some(sz), Some(cx), Some(cz), Some(g), Some(max_n)) = (
                cur.read_i32(),
                cur.read_i32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_i32(),
            ) else {
                return;
            };
            out.int("lod", i64::from(compute_segment_lod(sx, sz, cx, cz, g, max_n)));
        }
        1 => {
            let (Some(g), Some(max_n)) = (cur.read_f32(), cur.read_i32()) else { return };
            let t = compute_lod_thresholds(g, max_n);
            push_f32_hex(out, "near", t.near_dist);
            push_f32_hex(out, "mid", t.mid_dist);
        }
        2 => {
            let (Some(seg_size), Some(subdiv), Some(lod)) =
                (cur.read_i32(), cur.read_i32(), cur.read_i32())
            else {
                return;
            };
            if !(0..=30).contains(&subdiv) || !(0..=30).contains(&lod) {
                return;
            }
            out.int("stride", i64::from(compute_lod_stride(lod, subdiv)));
            out.int("eff", i64::from(compute_effective_subdiv_count(subdiv, lod)));
            out.int("verts", i64::from(compute_vertex_count(seg_size, subdiv, lod)));
        }
        3 => {
            let Some(coord) = cur.read_i32() else { return };
            out.int("beg", i64::from(align_to_segment_beg(coord)));
            out.int("end", i64::from(align_to_segment_end(coord)));
        }
        4 => {
            let (Some(horiz), Some(grid)) = (cur.read_f32(), cur.read_f32()) else { return };
            if !horiz.is_finite() || !grid.is_finite() || grid == 0.0 {
                return;
            }
            let max_n = estimate_cache_size(horiz, grid);
            out.int("max_n", i64::from(max_n));
        }
        5 => {
            let (Some(xd), Some(zd), Some(grid), Some(stride)) =
                (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_i32())
            else {
                return;
            };
            let n = compute_terrain_normal(xd, zd, grid, stride);
            push_f32_hex(out, "nx", n.x);
            push_f32_hex(out, "ny", n.y);
            push_f32_hex(out, "nz", n.z);
        }
        6 => {
            let (Some(s), Some(h)) = (cur.read_i16(), cur.read_f32()) else { return };
            push_f32_hex(out, "height", short_to_height_lod(s));
            if h.is_finite() && (-1400.0..=1400.0).contains(&h) {
                out.int("short", i64::from(height_to_short_lod(h)));
            }
        }
        7 => {
            let (
                Some(x_in),
                Some(z_in),
                Some(y00),
                Some(y01),
                Some(y10),
                Some(y11),
                Some(inv_grid),
            ) = (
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
            push_f32_hex(out, "y", interpolate_height(x_in, z_in, y00, y01, y10, y11));
            let d = interpolate_height_derivatives(x_in, z_in, y00, y01, y10, y11, inv_grid);
            push_f32_hex(out, "dx", d.dx);
            push_f32_hex(out, "dz", d.dz);
        }
        8 => {
            let (
                Some(ox),
                Some(oz),
                Some(nx),
                Some(nz),
                Some(radius),
                Some(inv_grid),
                Some(obj_range),
            ) = (
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_f32(),
                cur.read_i32(),
            )
            else {
                return;
            };
            if obj_range <= 0 {
                return;
            }
            let r = obj_radius_rectangle_moving(ox, oz, nx, nz, radius, inv_grid, obj_range);
            out.int("x_min", i64::from(r.x_min));
            out.int("x_max", i64::from(r.x_max));
            out.int("z_min", i64::from(r.z_min));
            out.int("z_max", i64::from(r.z_max));
        }
        9 => {
            let (Some(ox), Some(oz), Some(radius), Some(inv_grid), Some(obj_range)) =
                (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_i32())
            else {
                return;
            };
            if obj_range <= 0 {
                return;
            }
            let r = obj_radius_rectangle(ox, oz, radius, inv_grid, obj_range);
            out.int("x_min", i64::from(r.x_min));
            out.int("x_max", i64::from(r.x_max));
            out.int("z_min", i64::from(r.z_min));
            out.int("z_max", i64::from(r.z_max));
        }
        _ => {}
    }
}
