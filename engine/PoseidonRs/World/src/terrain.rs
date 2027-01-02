//! Terrain and geography leaf math: `OcclusionPoly` and `Occlusion` Z-buffer operations.
//!
//! Ported from `engine/Poseidon/World/Terrain/Occlusion.{hpp,cpp}` with matching `f32` operation
//! order, 16.16 fixed-point arithmetic (`Fixed`), and signed `i8` column-major Z-buffer layout.

use poseidon_core::math::Vector3;

/// Maximum number of vertices in an [`OcclusionPoly`] (matches `Poseidon::MaxPoly`).
pub const MAX_POLY: usize = 192;

/// Signed 8-bit occlusion Z representing the far plane (`0x7f`).
pub const OCC_Z_FAR: i8 = 0x7f;

/// Signed 8-bit occlusion Z representing the near plane (`-0x80`).
pub const OCC_Z_NEAR: i8 = -0x80;

/// Fill byte written by `Occlusion::Clear` for signed 8-bit occlusions (`0x80`).
pub const OCC_Z_FAR_FILL_BYTE: u8 = 0x80;

/// Frustum clip flags matching `Poseidon::ClipFlags` in `Core/Types.hpp`.
pub const CLIP_FRONT: u32 = 1;
pub const CLIP_BACK: u32 = 2;
pub const CLIP_LEFT: u32 = 4;
pub const CLIP_RIGHT: u32 = 8;
pub const CLIP_BOTTOM: u32 = 16;
pub const CLIP_TOP: u32 = 32;

/// `2^(-1/3)` constant used by `OcclusionPoly::SumXYVolume`.
const RO: f32 = 0.793_700_5;

/// `Poseidon::toInt(float)` — round to nearest, ties to even, saturating to `[i32::MIN, i32::MAX]`.
#[inline]
pub fn to_int(fval: f32) -> i32 {
    let r = fval.round_ties_even();
    if r.is_nan() || r < -2_147_483_648.0 {
        i32::MIN
    } else if r >= 2_147_483_648.0 {
        i32::MAX
    } else {
        r as i32
    }
}

/// `Poseidon::toIntFloor(x)` = `toInt(x - 0.5f)`.
#[inline]
pub fn to_int_floor(x: f32) -> i32 {
    to_int(x - 0.5)
}

/// `Poseidon::toIntCeil(x)` = `toInt(x + 0.5f)`.
#[inline]
pub fn to_int_ceil(x: f32) -> i32 {
    to_int(x + 0.5)
}

/// `FloatToOccZ(float)` for signed 8-bit `OccZType`.
#[inline]
pub fn float_to_occ_z(x: f32) -> i8 {
    let xi = i64::from(OCC_Z_FAR) - i64::from(to_int(x * 0.25));
    xi.clamp(i64::from(OCC_Z_NEAR), i64::from(OCC_Z_FAR)) as i8
}

/// 16.16 signed fixed-point number matching `Poseidon::Foundation::Fixed`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
struct Fixed(i32);

impl Fixed {
    const ZERO: Self = Self(0);

    #[inline]
    fn from_int(i: i32) -> Self {
        Self((i as u32).wrapping_shl(16) as i32)
    }

    #[inline]
    fn from_f32(f: f32) -> Self {
        Self(to_int(f * 65536.0))
    }

    #[inline]
    fn to_int_ceil(self) -> i32 {
        self.0.wrapping_add(0xffff) >> 16
    }

    #[inline]
    fn to_f32(self) -> f32 {
        (self.0 as f32) * (1.0_f32 / 65536.0_f32)
    }

    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self(self.0.wrapping_add(rhs.0))
    }

    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self(self.0.wrapping_sub(rhs.0))
    }

    #[inline]
    fn mul(self, rhs: Self) -> Self {
        Self(((i64::from(self.0) * i64::from(rhs.0)) >> 16) as i32)
    }

    #[inline]
    fn invert(self) -> f32 {
        if self.0 != 0 {
            1.0_f32 / self.to_f32()
        } else {
            0.0_f32
        }
    }
}

#[inline]
fn calc_zh_delta(beg: Fixed, end: Fixed, inv_dist: f32) -> Fixed {
    Fixed::from_f32(end.sub(beg).to_f32() * inv_dist)
}

#[derive(Copy, Clone, Debug)]
struct HPoint {
    x: Fixed,
    y: Fixed,
}

impl HPoint {
    #[inline]
    fn from_screen(v: [f32; 3], w2: f32, h2: f32) -> Self {
        Self { x: Fixed::from_f32(v[0] * w2 + w2), y: Fixed::from_f32(v[1] * h2 + h2) }
    }
}

#[inline]
fn v_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn v_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn v_mul_s(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn v_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] * b[0] + a[1] * b[1]) + a[2] * b[2]
}

#[inline]
fn v_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

#[inline]
fn sum_xy_volume_tri(
    sum_volume: &mut f32,
    sum_cov: &mut [f32; 3],
    mut a: [f32; 3],
    mut b: [f32; 3],
    mut c: [f32; 3],
) {
    let mut sign = 1.0_f32;
    if a[2] > b[2] {
        core::mem::swap(&mut a, &mut b);
        sign = -sign;
    }
    if b[2] > c[2] {
        core::mem::swap(&mut b, &mut c);
        sign = -sign;
        if a[2] > b[2] {
            core::mem::swap(&mut a, &mut b);
            sign = -sign;
        }
    }

    let ba_x = b[0] - a[0];
    let ba_y = b[1] - a[1];
    let ca_x = c[0] - a[0];
    let ca_y = c[1] - a[1];
    let xy_area = (ba_x * ca_y - ba_y * ca_x) * sign;

    // A segment
    let a_xy = [a[0], a[1], 0.0];
    let b_xy = [b[0], b[1], 0.0];
    let c_xy = [c[0], c[1], 0.0];
    let t_a = v_add(
        v_mul_s(v_add(v_add(a_xy, b_xy), c_xy), 1.0_f32 / 3.0_f32),
        [0.0, 0.0, a[2] * 0.5_f32],
    );
    let v_a = xy_area * 0.5_f32 * a[2];

    // B segment
    let b_sum = v_add(v_add(v_add(b, [c[0], c[1], b[2]]), [b[0], b[1], a[2]]), [c[0], c[1], a[2]]);
    let t_b = v_add(v_mul_s(a, 1.0_f32 - RO), v_mul_s(b_sum, RO * (1.0_f32 / 4.0_f32)));
    let v_b = xy_area * (1.0_f32 / 3.0_f32) * (b[2] - a[2]);

    // C segment
    let c_sum = v_add(v_add(b, [c[0], c[1], b[2]]), c);
    let t_c = v_add(v_mul_s(a, 1.0_f32 - RO), v_mul_s(c_sum, RO * (1.0_f32 / 3.0_f32)));
    let v_c = xy_area * (1.0_f32 / 6.0_f32) * (c[2] - b[2]);

    *sum_volume += (v_a + v_b) + v_c;
    let cov_add = v_add(v_add(v_mul_s(t_a, v_a), v_mul_s(t_b, v_b)), v_mul_s(t_c, v_c));
    *sum_cov = v_add(*sum_cov, cov_add);
}

/// Pure-math port of `Poseidon::OcclusionPoly`.
#[derive(Clone, Debug)]
pub struct OcclusionPoly {
    n: usize,
    v: [[f32; 3]; MAX_POLY],
}

impl Default for OcclusionPoly {
    fn default() -> Self {
        Self::new()
    }
}

impl OcclusionPoly {
    pub const fn new() -> Self {
        Self { n: 0, v: [[0.0; 3]; MAX_POLY] }
    }

    pub fn from_slice(verts: &[[f32; 3]]) -> Self {
        let mut poly = Self::new();
        let count = verts.len().min(MAX_POLY);
        poly.v[..count].copy_from_slice(&verts[..count]);
        poly.n = count;
        poly
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.n
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    #[inline]
    pub fn clear(&mut self) {
        self.n = 0;
    }

    #[inline]
    pub fn vertices(&self) -> &[[f32; 3]] {
        &self.v[..self.n]
    }

    #[inline]
    pub fn get(&self, index: usize) -> [f32; 3] {
        self.v[index]
    }

    #[inline]
    pub fn add(&mut self, vert: [f32; 3]) {
        if self.n < MAX_POLY {
            self.v[self.n] = vert;
            self.n += 1;
        }
    }

    /// Clip polygon against a single half-space `normal . p + d >= 0`.
    /// Returns `true` if the polygon changed (or had fewer than 3 vertices).
    pub fn clip_plane(&self, res: &mut OcclusionPoly, normal: [f32; 3], d: f32) -> bool {
        res.n = 0;
        if self.n < 3 {
            return true;
        }

        let mut p_idx = self.n - 1;
        let mut p_out = v_dot(normal, self.v[p_idx]) + d < 0.0;
        let mut change = false;

        for i in 0..self.n {
            let a_v = self.v[i];
            let a_out = v_dot(normal, a_v) + d < 0.0;
            if a_out != p_out {
                let in_v = a_v;
                let out_v = self.v[p_idx];
                let t = (v_dot(in_v, normal) + d) / v_dot(normal, v_sub(in_v, out_v));
                res.add(v_add(in_v, v_mul_s(v_sub(out_v, in_v), t)));
                change = true;
            }
            if !a_out {
                res.add(a_v);
            } else {
                change = true;
            }
            p_idx = i;
            p_out = a_out;
        }

        if res.n < 3 {
            res.n = 0;
        }
        change
    }

    /// Clip polygon against up to 6 view-frustum planes selected by `clip_flags`.
    pub fn clip(&mut self, c_near: f32, c_far: f32, clip_flags: u32) {
        let mut temp = OcclusionPoly::new();
        let mut src_is_self = true;

        let planes = [
            (CLIP_FRONT, [0.0, 0.0, 1.0], -c_near),
            (CLIP_BACK, [0.0, 0.0, -1.0], c_far),
            (CLIP_LEFT, [1.0, 0.0, 1.0], 0.0),
            (CLIP_RIGHT, [-1.0, 0.0, 1.0], 0.0),
            (CLIP_TOP, [0.0, 1.0, 1.0], 0.0),
            (CLIP_BOTTOM, [0.0, -1.0, 1.0], 0.0),
        ];

        for (flag, normal, d) in planes {
            if (clip_flags & flag) != 0 {
                let changed = if src_is_self {
                    self.clip_plane(&mut temp, normal, d)
                } else {
                    temp.clip_plane(self, normal, d)
                };
                if changed {
                    src_is_self = !src_is_self;
                }
            }
        }

        if !src_is_self {
            self.n = temp.n;
            self.v[..temp.n].copy_from_slice(&temp.v[..temp.n]);
        }
    }

    /// Divide `x` and `y` of each vertex by `z` (leaving `z` unchanged).
    pub fn perspective(&mut self) {
        for v in &mut self.v[..self.n] {
            let inv_z = 1.0_f32 / v[2];
            v[0] *= inv_z;
            v[1] *= inv_z;
        }
    }

    /// Apply affine 3x4 row-major matrix `[m00, m01, m02, tx, m10, ..., tz]` (`FastTransform`).
    pub fn transform(&mut self, m: &[f32; 12]) {
        for v in &mut self.v[..self.n] {
            let [x, y, z] = *v;
            let r0 = ((m[0] * x + m[1] * y) + m[2] * z) + m[3];
            let r1 = ((m[4] * x + m[5] * y) + m[6] * z) + m[7];
            let r2 = ((m[8] * x + m[9] * y) + m[10] * z) + m[11];
            *v = [r0, r1, r2];
        }
    }

    /// Accumulate signed volume and center-of-volume between polygon fan and XY plane.
    pub fn sum_xy_volume(&self, volume: &mut f32, cov: &mut [f32; 3]) {
        if self.n < 3 {
            return;
        }
        let ip = self.v[0];
        for i in 2..self.n {
            let lp = self.v[i - 1];
            let rp = self.v[i];
            sum_xy_volume_tri(volume, cov, ip, lp, rp);
        }
    }

    /// Accumulate cross products of triangle fan edges relative to vertex 0.
    pub fn sum_cross_products(&self, sum: &mut [f32; 3]) {
        if self.n < 3 {
            return;
        }
        let ip = self.v[0];
        for i in 2..self.n {
            let lp = self.v[i - 1];
            let rp = self.v[i];
            let lmi = v_sub(lp, ip);
            let rmi = v_sub(rp, ip);
            *sum = v_add(*sum, v_cross(lmi, rmi));
        }
    }

    /// Accumulate vertex positions and vertex count.
    pub fn sum_positions(&self, sum: &mut [f32; 3], count: &mut i32) {
        for &v in &self.v[..self.n] {
            *sum = v_add(*sum, v);
            *count = count.wrapping_add(1);
        }
    }
}

/// Fill an occlusion Z-buffer with `OCC_Z_NEAR` (`0x80` fill byte).
#[inline]
pub fn occ_clear(data: &mut [i8]) {
    data.fill(OCC_Z_FAR_FILL_BYTE as i8);
}

/// Render a vertical span within a single column slice.
#[inline]
pub fn occ_render_span(col: &mut [i8], y_beg: usize, height: usize, z: i8) {
    if y_beg >= col.len() || height == 0 {
        return;
    }
    let end = y_beg.saturating_add(height).min(col.len());
    for cell in &mut col[y_beg..end] {
        if *cell < z {
            *cell = z;
        }
    }
}

/// Rasterize a projected convex polygon into a column-major signed-8-bit occlusion buffer.
pub fn occ_render_projected_poly(
    data: &mut [i8],
    w: usize,
    h: usize,
    w2: f32,
    h2: f32,
    poly: &OcclusionPoly,
) {
    let n = poly.len();
    if n < 3 || w == 0 || h == 0 || data.len() < w.saturating_mul(h) {
        return;
    }

    let mut far_z = 0.0_f32;
    let mut left_i = 0usize;
    let mut left_x = 1e10_f32;
    for i in 0..n {
        let v = poly.get(i);
        if far_z < v[2] {
            far_z = v[2];
        }
        if left_x > v[0] {
            left_x = v[0];
            left_i = i;
        }
    }

    let mut t_nxt = if left_i == 0 { n - 1 } else { left_i - 1 };
    let mut b_nxt = if left_i + 1 >= n { 0 } else { left_i + 1 };

    let min_z_occ = float_to_occ_z(far_z);

    let mut tp = HPoint::from_screen(poly.get(left_i), w2, h2);
    let mut bp = tp;
    let mut tnp = HPoint::from_screen(poly.get(t_nxt), w2, h2);
    let mut bnp = HPoint::from_screen(poly.get(b_nxt), w2, h2);

    let mut y_t = Fixed::ZERO;
    let mut dx_t = Fixed::ZERO;
    let mut y_b = Fixed::ZERO;
    let mut dx_b = Fixed::ZERO;

    let mut cur_c = tp.x.to_int_ceil();
    let mut vert_rest = (n as i32) - 2;
    let mut recalc_t = true;
    let mut recalc_b = true;
    let h_i32 = h as i32;

    while vert_rest >= 0 {
        let nxt_ct = tnp.x.to_int_ceil();
        let nxt_cb = bnp.x.to_int_ceil();

        if nxt_ct > cur_c && recalc_t {
            recalc_t = false;
            let skip = Fixed::from_int(cur_c).sub(tp.x);
            let inv_d = tnp.x.sub(tp.x).invert();
            dx_t = calc_zh_delta(tp.y, tnp.y, inv_d);
            y_t = tp.y.add(skip.mul(dx_t));
        }

        if nxt_cb > cur_c && recalc_b {
            recalc_b = false;
            let skip = Fixed::from_int(cur_c).sub(bp.x);
            let inv_d = bnp.x.sub(bp.x).invert();
            dx_b = calc_zh_delta(bp.y, bnp.y, inv_d);
            y_b = bp.y.add(skip.mul(dx_b));
        }

        let mut rest_t = nxt_ct.wrapping_sub(cur_c);
        let mut rest_b = nxt_cb.wrapping_sub(cur_c);
        let mut rest_total = h_i32.wrapping_sub(cur_c);

        let mut rest_sure = rest_t;
        if rest_sure > rest_b {
            rest_sure = rest_b;
        }
        if rest_sure > rest_total {
            rest_sure = rest_total;
        }

        if rest_sure > 0 {
            for _ in 0..rest_sure {
                if cur_c >= 0 && (cur_c as usize) < w {
                    let mut beg = y_b.to_int_ceil();
                    let mut end = y_t.to_int_ceil();
                    if beg < 0 {
                        beg = 0;
                    }
                    if end > h_i32 {
                        end = h_i32;
                    }
                    if end > beg {
                        let col_start = (cur_c as usize) * h;
                        occ_render_span(
                            &mut data[col_start..col_start + h],
                            beg as usize,
                            (end - beg) as usize,
                            min_z_occ,
                        );
                    }
                }
                cur_c = cur_c.wrapping_add(1);
                y_t = y_t.add(dx_t);
                y_b = y_b.add(dx_b);
            }
        }

        rest_t = rest_t.wrapping_sub(rest_sure);
        rest_b = rest_b.wrapping_sub(rest_sure);
        rest_total = rest_total.wrapping_sub(rest_sure);

        if rest_total <= 0 {
            break;
        }

        if rest_t == 0 {
            tp = tnp;
            t_nxt = if t_nxt == 0 { n - 1 } else { t_nxt - 1 };
            vert_rest -= 1;
            tnp = HPoint::from_screen(poly.get(t_nxt), w2, h2);
            recalc_t = true;
        }

        if rest_b == 0 {
            bp = bnp;
            b_nxt = if b_nxt + 1 >= n { 0 } else { b_nxt + 1 };
            vert_rest -= 1;
            bnp = HPoint::from_screen(poly.get(b_nxt), w2, h2);
            recalc_b = true;
        }
    }
}

/// Rasterize a single projected triangle into a column-major occlusion buffer.
#[allow(clippy::too_many_arguments)]
pub fn occ_render_tri(
    data: &mut [i8],
    w: usize,
    h: usize,
    w2: f32,
    h2: f32,
    vip: [f32; 3],
    vlp: [f32; 3],
    vrp: [f32; 3],
) {
    let poly = OcclusionPoly::from_slice(&[vip, vlp, vrp]);
    occ_render_projected_poly(data, w, h, w2, h2, &poly);
}

/// Test a `rect_w x rect_h` sub-rectangle in a column-major buffer with stride `buf_h`.
/// Returns `true` if any cell in the rectangle has value `<= max_z`.
pub fn occ_test_rect(
    data: &[i8],
    buf_h: usize,
    start_offset: usize,
    rect_w: usize,
    rect_h: usize,
    max_z: i8,
) -> bool {
    if rect_w == 0 || rect_h == 0 || buf_h == 0 {
        return false;
    }
    let mut offset = start_offset;
    for _ in 0..rect_w {
        if offset >= data.len() {
            return false;
        }
        let end = offset.saturating_add(rect_h).min(data.len());
        for &z in &data[offset..end] {
            if z <= max_z {
                return true;
            }
        }
        offset = offset.saturating_add(buf_h);
    }
    false
}

/// Test a projected screen-space bounding box against the occlusion buffer.
#[allow(clippy::too_many_arguments)]
pub fn occ_test_projected_bbox(
    data: &[i8],
    w: usize,
    h: usize,
    w2: f32,
    h2: f32,
    min: [f32; 3],
    max: [f32; 3],
) -> bool {
    if w == 0 || h == 0 || data.len() < w.saturating_mul(h) {
        return false;
    }
    let wf = w as f32;
    let hf = h as f32;
    let min_fx = (min[0] * w2 + w2).clamp(0.0, wf);
    let max_fx = (max[0] * w2 + w2).clamp(0.0, wf);
    let min_fy = (min[1] * h2 + h2).clamp(0.0, hf);
    let max_fy = (max[1] * h2 + h2).clamp(0.0, hf);

    let minx = to_int_floor(min_fx);
    let miny = to_int_floor(min_fy);
    let maxx = to_int_ceil(max_fx);
    let maxy = to_int_ceil(max_fy);

    let xw = maxx.wrapping_sub(minx);
    let yh = maxy.wrapping_sub(miny);
    if yh <= 0 || xw <= 0 {
        return false;
    }

    let nearest_z = float_to_occ_z(min[2]);
    let start_x = (minx.max(0) as usize).min(w);
    let start_y = (miny.max(0) as usize).min(h);
    let rect_w = (xw as usize).min(w.saturating_sub(start_x));
    let rect_h = (yh as usize).min(h.saturating_sub(start_y));
    let start_offset = start_x * h + start_y;

    occ_test_rect(data, h, start_offset, rect_w, rect_h, nearest_z)
}

/// Test a clip-space point against the occlusion buffer.
pub fn occ_test_point(data: &[i8], w: usize, h: usize, w2: f32, h2: f32, pos: [f32; 3]) -> bool {
    if pos[2] <= 0.0 || pos[0].abs() > pos[2] || pos[1].abs() > pos[2] {
        return false;
    }
    if w == 0 || h == 0 || data.len() < w.saturating_mul(h) {
        return false;
    }
    let inv_z = 1.0_f32 / pos[2];
    let x = to_int(pos[0] * inv_z * w2 + w2);
    let y = to_int(pos[1] * inv_z * h2 + h2);
    if x < 0 || x >= w as i32 || y < 0 || y >= h as i32 {
        return false;
    }
    let nearest_z = float_to_occ_z(pos[2]);
    let z = data[(x as usize) * h + (y as usize)];
    nearest_z >= z
}

/// Sample fraction of pixels in `[x - size_x, x + size_x] x [y - size_y, y + size_y]`
/// (clamped to `[0, w-1] x [0, h-1]`) that are visible (`nearest_z >= z`).
#[allow(clippy::too_many_arguments)]
pub fn occ_sample_coverage(
    data: &[i8],
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    size_x: i32,
    size_y: i32,
    nearest_z: i8,
) -> f32 {
    if w == 0 || h == 0 || data.len() < w.saturating_mul(h) {
        return 0.0;
    }
    let x_min = x.wrapping_sub(size_x).max(0);
    let x_max = x.wrapping_add(size_x).min((w as i32) - 1);
    let y_min = y.wrapping_sub(size_y).max(0);
    let y_max = y.wrapping_add(size_y).min((h as i32) - 1);

    let mut visible = 0i32;
    let mut total = 0i32;
    let mut xx = x_min;
    while xx <= x_max {
        let col_base = (xx as usize) * h;
        let mut yy = y_min;
        while yy <= y_max {
            total += 1;
            let z = data[col_base + (yy as usize)];
            if nearest_z >= z {
                visible += 1;
            }
            yy += 1;
        }
        xx += 1;
    }

    if visible <= 0 {
        0.0
    } else {
        (visible as f32) * 1.0_f32 / (total as f32)
    }
}

/// Owned wrapper around a column-major occlusion Z-buffer (`Poseidon::Occlusion`).
#[derive(Clone, Debug)]
pub struct Occlusion {
    data: Vec<i8>,
    w: usize,
    h: usize,
    w2: f32,
    h2: f32,
}

impl Occlusion {
    pub fn new(w: usize, h: usize) -> Self {
        let mut occ = Self { data: vec![0; w * h], w, h, w2: (w / 2) as f32, h2: (h / 2) as f32 };
        occ.clear();
        occ
    }

    #[inline]
    pub fn width(&self) -> usize {
        self.w
    }

    #[inline]
    pub fn height(&self) -> usize {
        self.h
    }

    #[inline]
    pub fn data(&self) -> &[i8] {
        &self.data
    }

    #[inline]
    pub fn data_mut(&mut self) -> &mut [i8] {
        &mut self.data
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> i8 {
        self.data[x * self.h + y]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, val: i8) {
        self.data[x * self.h + y] = val;
    }

    #[inline]
    pub fn clear(&mut self) {
        occ_clear(&mut self.data);
    }

    #[inline]
    pub fn render_span(&mut self, x: usize, y_beg: usize, height: usize, z: i8) {
        if x < self.w {
            let start = x * self.h;
            occ_render_span(&mut self.data[start..start + self.h], y_beg, height, z);
        }
    }

    #[inline]
    pub fn render_tri(&mut self, vip: [f32; 3], vlp: [f32; 3], vrp: [f32; 3]) {
        occ_render_tri(&mut self.data, self.w, self.h, self.w2, self.h2, vip, vlp, vrp);
    }

    #[inline]
    pub fn render_projected_poly(&mut self, poly: &OcclusionPoly) {
        occ_render_projected_poly(&mut self.data, self.w, self.h, self.w2, self.h2, poly);
    }

    #[inline]
    pub fn test_rect(&self, x: usize, y: usize, rect_w: usize, rect_h: usize, max_z: i8) -> bool {
        occ_test_rect(&self.data, self.h, x * self.h + y, rect_w, rect_h, max_z)
    }

    #[inline]
    pub fn test_projected_bbox(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        occ_test_projected_bbox(&self.data, self.w, self.h, self.w2, self.h2, min, max)
    }

    #[inline]
    pub fn test_point(&self, pos: [f32; 3]) -> bool {
        occ_test_point(&self.data, self.w, self.h, self.w2, self.h2, pos)
    }

    #[inline]
    pub fn sample_coverage(&self, x: i32, y: i32, size_x: i32, size_y: i32, nearest_z: i8) -> f32 {
        occ_sample_coverage(&self.data, self.w, self.h, x, y, size_x, size_y, nearest_z)
    }
}

/// `HSqrt2` constant from `engine/Poseidon/Foundation/Math/MathDefs.hpp` (`1.4142135624f`).
pub const H_SQRT2: f32 = core::f32::consts::SQRT_2;

/// Matches `CalculateGradient` in `engine/Poseidon/World/Terrain/Geography.cpp`.
///
/// Compares `f64::from(gradient.abs())` against C++ `double` literals so boundary rounding
/// matches bit-for-bit. NaN falls through to `0`.
#[inline]
pub fn calculate_gradient(gradient: f32) -> i32 {
    let g = f64::from(gradient.abs());
    if g >= 0.95_f64 {
        7
    } else if g >= 0.60_f64 {
        6
    } else if g >= 0.40_f64 {
        5
    } else if g >= 0.25_f64 {
        4
    } else if g >= 0.15_f64 {
        3
    } else if g >= 0.10_f64 {
        2
    } else if g >= 0.05_f64 {
        1
    } else {
        0
    }
}

/// Matches `floatMax(a, b)` (`a > b ? a : b`) in `engine/Poseidon/Foundation/Common/FltOpts.hpp`.
#[inline]
fn float_max(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

/// Matches `MaxGradient` in `engine/Poseidon/World/Terrain/Geography.cpp`.
///
/// Exact C++ evaluation order: `gradX + gradZ` in `f32`, then `* 0.5` and `* H_SQRT2` in `f64`,
/// cast back to `f32`, followed by `floatMax(gradXZ, floatMax(gradX, gradZ))`.
#[inline]
pub fn max_gradient(grad_x: f32, grad_z: f32) -> f32 {
    let grad_xz = ((f64::from(grad_x + grad_z) * 0.5_f64) * f64::from(H_SQRT2)) as f32;
    float_max(grad_xz, float_max(grad_x, grad_z))
}

/// Matches `SensorUpdate::SetVisibility` in `engine/Poseidon/World/Terrain/Visibility.cpp`.
///
/// DIVERGENCE: C++ evaluates `(int)(vis * 255)` which is UB on NaN or values outside `i32`.
/// Rust's saturating `as i32` maps NaN to `0`, negative/underflow to `0`, and overflow to `255`.
#[inline]
pub fn sensor_set_visibility(vis: f32) -> u8 {
    let i_vis = (vis * 255.0_f32) as i32;
    i_vis.clamp(0, 255) as u8
}

/// Matches `AvoidSteepChange` in `engine/Poseidon/World/Terrain/Geography.cpp`.
///
/// Uses `wrapping_abs`/`wrapping_sub`/`wrapping_add` to avoid debug-mode panics on `i32::MIN`
/// or extreme differences.
#[inline]
pub fn avoid_steep_change(val: i32, x: i32, some_change: &mut bool) -> i32 {
    if x.wrapping_abs() > val.wrapping_abs() {
        return val;
    }
    const MAX_DIF: i32 = 2;
    let dif = val.wrapping_sub(x);
    let dif = dif.clamp(-MAX_DIF, MAX_DIF);
    if dif != 0 {
        *some_change = true;
    }
    x.wrapping_add(dif)
}

/// Matches `CmpMountains` in `engine/Poseidon/World/Terrain/Geography.cpp` using
/// `Foundation::sign(float)`.
#[inline]
pub fn cmp_mountains(v0_y: f32, v1_y: f32) -> i32 {
    let diff = v1_y - v0_y;
    if diff > 0.0_f32 {
        1
    } else if diff < 0.0_f32 {
        -1
    } else {
        0
    }
}

/// Matches the distance-scaled unimportance tail of `SensorList::Unimportance` in
/// `engine/Poseidon/World/Terrain/Visibility.cpp`.
///
/// Exact C++ semantics:
/// - `saturateMax(unimportance, 2)` leaves `NaN` untouched (`if a < 2.0 { a = 2.0 }`).
/// - `dist2 = from_pos.distance2(to_pos)` in `f32` without FMA.
/// - Doubles `unimportance` when `dist2 > 40000.0` (`Square(200)`), and doubles again when
///   `dist2 > 360000.0` (`Square(600)`).
#[inline]
pub fn sensor_unimportance(visible_size: f32, from_pos: Vector3, to_pos: Vector3) -> f32 {
    let mut unimportance = visible_size;
    if unimportance < 2.0_f32 {
        unimportance = 2.0_f32;
    }
    let dist2 = from_pos.distance2(to_pos);
    if dist2 > 200.0_f32 * 200.0_f32 {
        unimportance *= 2.0_f32;
        if dist2 > 600.0_f32 * 600.0_f32 {
            unimportance *= 2.0_f32;
        }
    }
    unimportance
}

/// Result of [`surface_y_cell`], matching `Landscape::SurfaceY` height and partial derivatives.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurfaceYResult {
    pub y: f32,
    pub dx: f32,
    pub dy: f32,
}

/// Bilinear bump interpolation core matching `Landscape::CalculateBump` in
/// `engine/Poseidon/World/Terrain/Landscape.cpp`.
///
/// Exact C++ evaluation order and promotion:
/// - `bump0`, `bump1`, `bump` computed in `f32` without FMA.
/// - `bump -= 0.5` promotes `bump` to `f64`, subtracts `0.5_f64`, and converts back to `f32`.
/// - Returns `(bump * roughness) * bumpy` in `f32`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn calculate_bump(
    bump00: f32,
    bump01: f32,
    bump10: f32,
    bump11: f32,
    x_frac: f32,
    z_frac: f32,
    roughness: f32,
    bumpy: f32,
) -> f32 {
    let bump0 = bump00 + (bump01 - bump00) * x_frac;
    let bump1 = bump10 + (bump11 - bump10) * x_frac;
    let mut bump = bump0 + (bump1 - bump0) * z_frac;
    bump = (f64::from(bump) - 0.5_f64) as f32;
    (bump * roughness) * bumpy
}

/// Triangle height and gradient interpolation within a single terrain cell, matching both
/// overloads of `Landscape::SurfaceY` in `engine/Poseidon/World/Terrain/Landscape.cpp`.
///
/// Exact C++ branch and formula order (`1 - zIn` is `1.0_f32 - z_in`):
/// - If `x_in <= 1.0_f32 - z_in`: triangle `(00, 01, 10)`.
/// - Else: triangle `(01, 10, 11)`.
#[inline]
pub fn surface_y_cell(
    y00: f32,
    y01: f32,
    y10: f32,
    y11: f32,
    x_in: f32,
    z_in: f32,
    inv_terrain_grid: f32,
) -> SurfaceYResult {
    if x_in <= 1.0_f32 - z_in {
        let d1000 = y10 - y00;
        let d0100 = y01 - y00;
        SurfaceYResult {
            y: (y00 + d1000 * z_in) + d0100 * x_in,
            dx: d0100 * inv_terrain_grid,
            dy: d1000 * inv_terrain_grid,
        }
    } else {
        let d1011 = y10 - y11;
        let d0111 = y01 - y11;
        let neg_inv = -inv_terrain_grid;
        SurfaceYResult {
            y: ((y10 + d0111) - d1011 * x_in) - d0111 * z_in,
            dx: d1011 * neg_inv,
            dy: d0111 * neg_inv,
        }
    }
}

/// Segment width in terrain grid cells (`Poseidon::LandSegmentSizeLod`).
pub const LAND_SEGMENT_SIZE_LOD: i32 = 8;

/// Terrain height-to-short scale factor (`Poseidon::LandDataScale` = `0.03f * 1.5f`).
pub const LAND_DATA_SCALE: f32 = 0.03_f32 * 1.5_f32;

/// Distance thresholds returned by [`compute_lod_thresholds`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LodThresholds {
    pub near_dist: f32,
    pub mid_dist: f32,
}

/// 3D vector returned by [`compute_terrain_normal`], matching `Poseidon::Vec3`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LodVec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Terrain surface slope derivatives returned by [`interpolate_height_derivatives`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeightDerivatives {
    pub dx: f32,
    pub dz: f32,
}

/// Compute LOD level (0, 1, or 2) for a terrain segment based on distance from the camera.
///
/// Exact port of `Poseidon::ComputeSegmentLod` in `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
#[allow(clippy::approx_constant)] // Matches C++ literal 3.14159f bit-for-bit.
pub fn compute_segment_lod(
    seg_x_beg: i32,
    seg_z_beg: i32,
    cam_x: f32,
    cam_z: f32,
    land_grid: f32,
    max_n: i32,
) -> i32 {
    let seg_world_size = (LAND_SEGMENT_SIZE_LOD as f32) * land_grid;
    let cache_radius = ((max_n as f32) / 3.14159_f32).sqrt() * seg_world_size;
    let near_dist = cache_radius * 0.33_f32;
    let mid_dist = cache_radius * 0.66_f32;

    let half_seg = (LAND_SEGMENT_SIZE_LOD as f32) * 0.5_f32;
    let seg_cx = ((seg_x_beg as f32) + half_seg) * land_grid;
    let seg_cz = ((seg_z_beg as f32) + half_seg) * land_grid;
    let dx = seg_cx - cam_x;
    let dz = seg_cz - cam_z;
    let dist = (dx * dx + dz * dz).sqrt();

    if dist > mid_dist {
        2
    } else if dist > near_dist {
        1
    } else {
        0
    }
}

/// Compute near and mid LOD distance thresholds.
///
/// Exact port of `Poseidon::ComputeLodThresholds` in `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
#[allow(clippy::approx_constant)] // Matches C++ literal 3.14159f bit-for-bit.
pub fn compute_lod_thresholds(land_grid: f32, max_n: i32) -> LodThresholds {
    let seg_world_size = (LAND_SEGMENT_SIZE_LOD as f32) * land_grid;
    let cache_radius = ((max_n as f32) / 3.14159_f32).sqrt() * seg_world_size;
    LodThresholds { near_dist: cache_radius * 0.33_f32, mid_dist: cache_radius * 0.66_f32 }
}

/// Compute effective LOD stride clamped to `subdivision_level`.
///
/// Exact port of `Poseidon::ComputeLodStride` in `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
pub fn compute_lod_stride(lod_level: i32, subdivision_level: i32) -> i32 {
    let shift = if lod_level < subdivision_level { lod_level } else { subdivision_level };
    1_i32.wrapping_shl(shift as u32)
}

/// Compute effective subdivision count after LOD reduction.
///
/// Exact port of `Poseidon::ComputeEffectiveSubdivCount` in
/// `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
pub fn compute_effective_subdiv_count(subdivision_level: i32, lod_level: i32) -> i32 {
    let subdivision_count = 1_i32.wrapping_shl(subdivision_level as u32);
    let lod_stride = compute_lod_stride(lod_level, subdivision_level);
    if lod_stride == 0 {
        return 0;
    }
    subdivision_count / lod_stride
}

/// Compute vertex count for a terrain segment at the given LOD.
///
/// Exact port of `Poseidon::ComputeVertexCount` in `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
pub fn compute_vertex_count(seg_size: i32, subdivision_level: i32, lod_level: i32) -> i32 {
    let eff = compute_effective_subdiv_count(subdivision_level, lod_level);
    let count_per_axis = seg_size.wrapping_mul(eff).wrapping_add(1);
    count_per_axis.wrapping_mul(count_per_axis)
}

/// Align a terrain coordinate down to a segment boundary.
///
/// Exact port of `Poseidon::AlignToSegmentBeg` in `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
pub fn align_to_segment_beg(coord: i32) -> i32 {
    coord & !(LAND_SEGMENT_SIZE_LOD - 1)
}

/// Align a terrain coordinate up to the next segment boundary.
///
/// Exact port of `Poseidon::AlignToSegmentEnd` in `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
pub fn align_to_segment_end(coord: i32) -> i32 {
    coord.wrapping_add(LAND_SEGMENT_SIZE_LOD - 1) & !(LAND_SEGMENT_SIZE_LOD - 1)
}

/// Estimate segment cache size from view distance and grid spacing.
///
/// Exact port of `Poseidon::EstimateCacheSize` in `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
pub fn estimate_cache_size(horizont_z: f32, land_grid: f32) -> i32 {
    let inv_land_grid = 1.0_f32 / land_grid;
    let inv_seg_size = 1.0_f32 / (LAND_SEGMENT_SIZE_LOD as f32);
    let term = (horizont_z * inv_land_grid) * inv_seg_size;
    let cache_size = (term * term) * 10.0_f32;
    let mut max_n = (cache_size.ceil() as i32).wrapping_add(8);
    if max_n < 16 {
        max_n = 16;
    }
    let max_reasonable = 512 * 512 / (LAND_SEGMENT_SIZE_LOD * LAND_SEGMENT_SIZE_LOD);
    if max_n > max_reasonable {
        max_n = max_reasonable;
    }
    max_n
}

/// Compute normalized terrain normal from height deltas.
///
/// Exact port of `Poseidon::ComputeTerrainNormal` in `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
pub fn compute_terrain_normal(
    x_delta: f32,
    z_delta: f32,
    terrain_grid: f32,
    lod_stride: i32,
) -> LodVec3 {
    let step = terrain_grid * (lod_stride as f32);
    let mut nx = x_delta * step - 0.0_f32 * z_delta;
    let mut ny = 0.0_f32 * 0.0_f32 - step * step;
    let mut nz = step * z_delta - x_delta * 0.0_f32;

    let len = ((nx * nx + ny * ny) + nz * nz).sqrt();
    if len > 0.0_f32 {
        nx /= len;
        ny /= len;
        nz /= len;
    }
    LodVec3 { x: nx, y: ny, z: nz }
}

/// Convert packed signed-short terrain sample to world height.
///
/// Exact port of `Poseidon::ShortToHeightLod` in `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
pub fn short_to_height_lod(val: i16) -> f32 {
    (val as f32) * LAND_DATA_SCALE
}

/// Convert world height to packed signed-short terrain sample (flooring toward -inf).
///
/// Exact port of `Poseidon::HeightToShortLod` in `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
pub fn height_to_short_lod(val: f32) -> i16 {
    (val * (1.0_f32 / LAND_DATA_SCALE)).floor() as i16
}

/// Bilinear triangle interpolation of 4 corner heights.
///
/// Exact port of `Poseidon::InterpolateHeight` in `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
pub fn interpolate_height(x_in: f32, z_in: f32, y00: f32, y01: f32, y10: f32, y11: f32) -> f32 {
    if x_in <= 1.0_f32 - z_in {
        let d1000 = y10 - y00;
        let d0100 = y01 - y00;
        (y00 + d1000 * z_in) + d0100 * x_in
    } else {
        let d1011 = y10 - y11;
        let d0111 = y01 - y11;
        ((y10 + d0111) - d1011 * x_in) - d0111 * z_in
    }
}

/// Compute terrain surface slope derivatives `(dX, dZ)` scaled by `inv_terrain_grid`.
///
/// Exact port of `Poseidon::InterpolateHeightDerivatives` in
/// `engine/Poseidon/World/Terrain/LandscapeLod.hpp`.
#[inline]
pub fn interpolate_height_derivatives(
    x_in: f32,
    z_in: f32,
    y00: f32,
    y01: f32,
    y10: f32,
    y11: f32,
    inv_terrain_grid: f32,
) -> HeightDerivatives {
    if x_in <= 1.0_f32 - z_in {
        let d1000 = y10 - y00;
        let d0100 = y01 - y00;
        HeightDerivatives { dx: d0100 * inv_terrain_grid, dz: d1000 * inv_terrain_grid }
    } else {
        let d1011 = y10 - y11;
        let d0111 = y01 - y11;
        let neg_inv = -inv_terrain_grid;
        HeightDerivatives { dx: d1011 * neg_inv, dz: d0111 * neg_inv }
    }
}

/// Compute the centroid of road link connection positions, matching `RoadLink::GetCenter`
/// in `engine/Poseidon/World/Terrain/Roads.cpp`.
///
/// Exact C++ evaluation order: sums into `Vector3::ZERO`, computes `1.0 / n` in `f64`, converts
/// to `f32`, and multiplies `center *= inv`. Returns `Vector3::ZERO` for empty slices to avoid
/// `0.0 * inf = NaN`.
#[inline]
pub fn road_link_center(positions: &[Vector3]) -> Vector3 {
    if positions.is_empty() {
        return Vector3::ZERO;
    }
    let mut center = Vector3::ZERO;
    for &p in positions {
        center += p;
    }
    let inv = (1.0_f64 / positions.len() as f64) as f32;
    center * inv
}

/// Compute the minimum squared XZ distance from `pos` to any connection position, matching
/// `RoadLink::NearestConnectionDist2` in `engine/Poseidon/World/Terrain/Roads.cpp`.
///
/// Starts at `1e10_f32` and returns `1e10_f32` when `positions` is empty or all connections are
/// farther than `1e10_f32` squared.
#[inline]
pub fn road_link_nearest_connection_dist2(positions: &[Vector3], pos: Vector3) -> f32 {
    let mut dist2_min = 1e10_f32;
    for &p in positions {
        let dist2 = (p - pos).square_size_xz();
        if dist2 < dist2_min {
            dist2_min = dist2;
        }
    }
    dist2_min
}

/// Road pathfinding step cost, matching `RoadCost` in `engine/Poseidon/World/Terrain/Roads.cpp`.
#[inline]
pub fn road_cost(from: Vector3, to: Vector3) -> f32 {
    (to - from).size()
}

/// Road pathfinding heuristic, matching `RoadHeur` in `engine/Poseidon/World/Terrain/Roads.cpp`.
///
/// Exact C++ promotion: `(to - from).Size()` is `f32`, multiplied by `double` literal `0.5`,
/// then converted back to `f32`.
#[inline]
pub fn road_heur(from: Vector3, to: Vector3) -> f32 {
    (f64::from((to - from).size()) * 0.5_f64) as f32
}

/// Exact port of the cell selection and clamping in `RoadNet::SelectRoadList` (`Roads.cpp`).
#[inline]
pub fn select_road_list_cell(
    x: f32,
    z: f32,
    inv_land_grid: f32,
    land_range_mask: i32,
) -> (i32, i32) {
    let mut xx = to_int_floor(x * inv_land_grid);
    let mut zz = to_int_floor(z * inv_land_grid);
    if xx < 0 {
        xx = 0;
    } else if xx > land_range_mask {
        xx = land_range_mask;
    }
    if zz < 0 {
        zz = 0;
    } else if zz > land_range_mask {
        zz = land_range_mask;
    }
    (xx, zz)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poly_degenerate_and_max_clamping() {
        let mut p = OcclusionPoly::new();
        p.add([0.0, 0.0, 1.0]);
        p.add([1.0, 0.0, 1.0]);
        let mut out = OcclusionPoly::new();
        assert!(p.clip_plane(&mut out, [0.0, 0.0, 1.0], 0.0));
        assert_eq!(out.len(), 0);

        let mut vol = 0.0_f32;
        let mut cov = [0.0_f32; 3];
        p.sum_xy_volume(&mut vol, &mut cov);
        assert_eq!(vol, 0.0);
        assert_eq!(cov, [0.0, 0.0, 0.0]);

        let mut cross = [0.0_f32; 3];
        p.sum_cross_products(&mut cross);
        assert_eq!(cross, [0.0, 0.0, 0.0]);

        // Clamping at MAX_POLY.
        let mut big = OcclusionPoly::new();
        for i in 0..(MAX_POLY + 16) {
            big.add([i as f32, 0.0, 1.0]);
        }
        assert_eq!(big.len(), MAX_POLY);
    }

    #[test]
    fn poly_clip_perspective_transform_and_sums() {
        let mut p = OcclusionPoly::from_slice(&[
            [-2.0, -2.0, 0.5],
            [2.0, -2.0, 0.5],
            [2.0, 2.0, 2.0],
            [-2.0, 2.0, 2.0],
        ]);
        p.clip(1.0, 10.0, CLIP_FRONT | CLIP_BACK | CLIP_LEFT | CLIP_RIGHT | CLIP_TOP | CLIP_BOTTOM);
        assert!(p.len() >= 3);
        for v in p.vertices() {
            assert!(v[2] >= 1.0 - 1e-4 && v[2] <= 10.0 + 1e-4);
        }

        let mut q =
            OcclusionPoly::from_slice(&[[2.0, 4.0, 2.0], [-4.0, 2.0, 4.0], [0.0, -3.0, 3.0]]);
        q.perspective();
        assert_eq!(q.get(0), [1.0, 2.0, 2.0]);
        assert_eq!(q.get(1), [-1.0, 0.5, 4.0]);
        assert_eq!(q.get(2), [0.0, -1.0, 3.0]);

        let m = [
            2.0, 0.0, 0.0, 10.0, //
            0.0, 3.0, 0.0, -5.0, //
            0.0, 0.0, 1.0, 7.0,
        ];
        q.transform(&m);
        assert_eq!(q.get(0), [12.0, 1.0, 9.0]);

        let tri = OcclusionPoly::from_slice(&[[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]]);
        let mut vol = 0.0_f32;
        let mut cov = [0.0_f32; 3];
        tri.sum_xy_volume(&mut vol, &mut cov);
        assert!((vol - 0.5).abs() < 1e-5);
        assert!((cov[2] - 0.25).abs() < 1e-5);

        let mut cross = [0.0_f32; 3];
        tri.sum_cross_products(&mut cross);
        assert_eq!(cross, [0.0, 0.0, 1.0]);

        let mut sum = [0.0_f32; 3];
        let mut count = 0i32;
        tri.sum_positions(&mut sum, &mut count);
        assert_eq!(sum, [1.0, 1.0, 3.0]);
        assert_eq!(count, 3);
    }

    #[test]
    fn occ_column_major_span_rect_and_oob() {
        let mut occ = Occlusion::new(8, 6);
        assert_eq!(occ.get(0, 0), OCC_Z_NEAR);
        assert_eq!(occ.get(7, 5), OCC_Z_NEAR);

        occ.render_span(2, 1, 3, 10);
        // Column-major index: x * h + y.
        assert_eq!(occ.data()[2 * 6 + 1], 10);
        assert_eq!(occ.data()[2 * 6 + 3], 10);
        assert_eq!(occ.data()[2 * 6 + 4], OCC_Z_NEAR);

        // Smaller z must not overwrite larger z.
        occ.render_span(2, 1, 3, 5);
        assert_eq!(occ.get(2, 2), 10);

        // Out-of-bounds spans are safely ignored/clamped.
        occ.render_span(100, 0, 5, 50);
        occ.render_span(3, 5, 10, 20);
        assert_eq!(occ.get(3, 5), 20);

        // test_rect returns true if any cell <= max_z.
        assert!(!occ.test_rect(2, 1, 1, 3, 9));
        assert!(occ.test_rect(2, 1, 1, 3, 10));
        assert!(!occ.test_rect(2, 1, 0, 3, 127));
        assert!(!occ.test_rect(99, 0, 2, 2, 127));
    }

    #[test]
    fn occ_render_tri_zero_area_and_negative_z() {
        let mut occ = Occlusion::new(16, 16);
        // Zero-area collinear triangle should not panic and should not corrupt buffer.
        occ.render_tri([0.0, 0.0, 10.0], [0.5, 0.5, 10.0], [0.25, 0.25, 10.0]);

        // Valid triangle (winding so yT >= yB) covering center.
        occ.render_tri([-0.5, -0.5, 40.0], [0.5, 0.0, 40.0], [-0.5, 0.5, 40.0]);
        let z_center = occ.get(8, 8);
        assert_eq!(z_center, float_to_occ_z(40.0));

        // Closer point is visible; farther point is occluded.
        assert!(occ.test_point([0.0, 0.0, 20.0]));
        assert!(!occ.test_point([0.0, 0.0, 200.0]));
        // Negative Z is always occluded.
        assert!(!occ.test_point([0.0, 0.0, -5.0]));
        // Outside frustum is always false.
        assert!(!occ.test_point([5.0, 0.0, 2.0]));

        // BBox test around center.
        assert!(occ.test_projected_bbox([-0.1, -0.1, 20.0], [0.1, 0.1, 20.0]));
        assert!(!occ.test_projected_bbox([-0.1, -0.1, 200.0], [0.1, 0.1, 200.0]));

        // Sample coverage clamped at boundary.
        let cov = occ.sample_coverage(0, 0, 2, 2, OCC_Z_FAR);
        assert_eq!(cov, 1.0);
        let cov_empty = occ.sample_coverage(100, 100, 1, 1, OCC_Z_FAR);
        assert_eq!(cov_empty, 0.0);
    }

    #[test]
    fn float_to_occ_z_clamps() {
        assert_eq!(float_to_occ_z(0.0), OCC_Z_FAR);
        assert_eq!(float_to_occ_z(4.0), OCC_Z_FAR - 1);
        assert_eq!(float_to_occ_z(10000.0), OCC_Z_NEAR);
        assert_eq!(float_to_occ_z(-10000.0), OCC_Z_FAR);
    }

    #[test]
    fn geography_gradient_and_max() {
        assert_eq!(calculate_gradient(0.0), 0);
        assert_eq!(calculate_gradient(-0.0), 0);
        assert_eq!(calculate_gradient(f32::NAN), 0);
        assert_eq!(calculate_gradient(0.049), 0);
        assert_eq!(calculate_gradient(0.05_f64 as f32), 1);
        assert_eq!(calculate_gradient(-0.05_f64 as f32), 1);
        assert_eq!(calculate_gradient(0.10_f64 as f32), 2);
        assert_eq!(calculate_gradient(0.15_f64 as f32), 3);
        assert_eq!(calculate_gradient(0.25_f64 as f32), 4);
        assert_eq!(calculate_gradient(0.40_f64 as f32), 5);
        assert_eq!(calculate_gradient(0.60_f64 as f32), 6);
        // (0.95_f64 as f32) rounds down to ~0.94999999 < 0.95_f64, matching C++.
        assert_eq!(calculate_gradient(0.95_f64 as f32), 6);
        assert_eq!(calculate_gradient(0.951), 7);
        assert_eq!(calculate_gradient(f32::INFINITY), 7);
        assert_eq!(calculate_gradient(f32::NEG_INFINITY), 7);

        assert_eq!(max_gradient(0.0, 0.0), 0.0);
        assert_eq!(max_gradient(1.0, 0.0), 1.0);
        assert_eq!(max_gradient(0.0, 1.0), 1.0);
        let diag = max_gradient(1.0, 1.0);
        assert_eq!(diag.to_bits(), H_SQRT2.to_bits());
        assert_eq!(max_gradient(f32::NEG_INFINITY, -1.0), -1.0);
        // floatMax(a, b) returns b on NaN.
        assert_eq!(max_gradient(f32::NAN, 0.5), 0.5);
        assert!(max_gradient(0.5, f32::NAN).is_nan());
    }

    #[test]
    fn visibility_set_clamps_and_handles_nan() {
        assert_eq!(sensor_set_visibility(0.0), 0);
        assert_eq!(sensor_set_visibility(-0.5), 0);
        assert_eq!(sensor_set_visibility(f32::NAN), 0);
        assert_eq!(sensor_set_visibility(f32::NEG_INFINITY), 0);
        assert_eq!(sensor_set_visibility(1.0), 255);
        assert_eq!(sensor_set_visibility(2.0), 255);
        assert_eq!(sensor_set_visibility(f32::INFINITY), 255);
        assert_eq!(sensor_set_visibility(0.5), 127);
    }

    #[test]
    fn calculate_bump_exact_and_edge_cases() {
        // Uniform 0.5 height gives zero bump.
        assert_eq!(calculate_bump(0.5, 0.5, 0.5, 0.5, 0.3, 0.7, 0.05, 1.0), 0.0);
        // Zero roughness or bumpy yields 0.
        assert_eq!(calculate_bump(0.0, 1.0, 1.0, 0.0, 0.25, 0.75, 0.0, 2.0), 0.0);
        assert_eq!(calculate_bump(0.0, 1.0, 1.0, 0.0, 0.25, 0.75, 0.2, 0.0), 0.0);
        // Corners match exact values.
        assert_eq!(calculate_bump(0.0, 1.0, 0.25, 0.75, 0.0, 0.0, 1.0, 1.0), -0.5);
        assert_eq!(calculate_bump(0.0, 1.0, 0.25, 0.75, 1.0, 0.0, 1.0, 1.0), 0.5);
        assert_eq!(calculate_bump(0.0, 1.0, 0.25, 0.75, 0.0, 1.0, 1.0, 1.0), -0.25);
        assert_eq!(calculate_bump(0.0, 1.0, 0.25, 0.75, 1.0, 1.0, 1.0, 1.0), 0.25);
        // Negative / out-of-range inputs and NaN propagate cleanly.
        assert_eq!(calculate_bump(-0.5, -0.5, -0.5, -0.5, 0.5, 0.5, 0.5, 2.0), -1.0);
        assert!(calculate_bump(f32::NAN, 0.0, 0.0, 0.0, 0.5, 0.5, 0.05, 1.0).is_nan());
    }

    #[test]
    fn surface_y_cell_both_triangles_and_boundary() {
        let inv = 0.25_f32;
        // Flat cell returns constant height and zero gradient on both sides.
        let flat0 = surface_y_cell(5.0, 5.0, 5.0, 5.0, 0.2, 0.2, inv);
        assert_eq!(flat0, SurfaceYResult { y: 5.0, dx: 0.0, dy: 0.0 });
        let flat1 = surface_y_cell(5.0, 5.0, 5.0, 5.0, 0.8, 0.8, inv);
        assert_eq!(flat1, SurfaceYResult { y: 5.0, dx: 0.0, dy: 0.0 });

        // First triangle: (0,0)=0, (1,0)=4, (0,1)=8, (1,1)=100.
        let r0 = surface_y_cell(0.0, 4.0, 8.0, 100.0, 0.25, 0.5, inv);
        assert_eq!(r0.y, 5.0);
        assert_eq!(r0.dx, 1.0);
        assert_eq!(r0.dy, 2.0);

        // Exact diagonal boundary x_in == 1.0 - z_in uses first triangle.
        let rb = surface_y_cell(0.0, 4.0, 8.0, 100.0, 0.5, 0.5, inv);
        assert_eq!(rb.y, 6.0);
        assert_eq!(rb.dx, 1.0);
        assert_eq!(rb.dy, 2.0);

        // Second triangle: x_in > 1.0 - z_in.
        let r1 = surface_y_cell(0.0, 4.0, 8.0, 20.0, 0.75, 0.75, inv);
        // d1011 = 8 - 20 = -12, d0111 = 4 - 20 = -16
        // y = (8 + -16) - (-12)*0.75 - (-16)*0.75 = -8 + 9 + 12 = 13
        assert_eq!(r1.y, 13.0);
        assert_eq!(r1.dx, 3.0);
        assert_eq!(r1.dy, 4.0);

        // Negative heights and NaN (NaN fails `<=` and enters second branch).
        let rneg = surface_y_cell(-10.0, -6.0, -2.0, -10.0, 0.0, 0.0, 1.0);
        assert_eq!(rneg, SurfaceYResult { y: -10.0, dx: 4.0, dy: 8.0 });
        let rnan = surface_y_cell(0.0, 1.0, 2.0, 3.0, f32::NAN, 0.5, 1.0);
        assert!(rnan.y.is_nan());
    }

    #[test]
    fn lod_thresholds_and_segment_lod() {
        let t0 = compute_lod_thresholds(50.0, 0);
        assert_eq!(t0, LodThresholds { near_dist: 0.0, mid_dist: 0.0 });
        assert_eq!(compute_segment_lod(0, 0, 200.0, 200.0, 50.0, 0), 0);
        assert_eq!(compute_segment_lod(0, 0, 201.0, 200.0, 50.0, 0), 2);

        let t = compute_lod_thresholds(50.0, 64);
        assert!(t.near_dist > 0.0 && t.mid_dist > t.near_dist);
        // Segment (0, 0) center is (200, 200).
        assert_eq!(compute_segment_lod(0, 0, 200.0, 200.0, 50.0, 64), 0);
        assert_eq!(compute_segment_lod(0, 0, 200.0 + t.near_dist + 1.0, 200.0, 50.0, 64), 1);
        assert_eq!(compute_segment_lod(0, 0, 200.0 + t.mid_dist + 1.0, 200.0, 50.0, 64), 2);
        // Negative segment coordinates.
        assert_eq!(compute_segment_lod(-8, -8, -200.0, -200.0, 50.0, 64), 0);
        // Negative max_n yields NaN thresholds; comparisons fall through to 0.
        let tneg = compute_lod_thresholds(50.0, -1);
        assert!(tneg.near_dist.is_nan() && tneg.mid_dist.is_nan());
        assert_eq!(compute_segment_lod(0, 0, 0.0, 0.0, 50.0, -1), 0);
    }

    #[test]
    fn lod_stride_subdiv_vertex_count_and_align() {
        assert_eq!(compute_lod_stride(0, 3), 1);
        assert_eq!(compute_lod_stride(2, 3), 4);
        assert_eq!(compute_lod_stride(5, 3), 8);

        assert_eq!(compute_effective_subdiv_count(3, 0), 8);
        assert_eq!(compute_effective_subdiv_count(3, 1), 4);
        assert_eq!(compute_effective_subdiv_count(3, 3), 1);
        assert_eq!(compute_effective_subdiv_count(3, 5), 1);

        assert_eq!(compute_vertex_count(8, 0, 0), 81);
        assert_eq!(compute_vertex_count(8, 2, 0), 33 * 33);
        assert_eq!(compute_vertex_count(8, 2, 1), 17 * 17);
        assert_eq!(compute_vertex_count(8, 2, 2), 9 * 9);
        assert_eq!(compute_vertex_count(0, 2, 0), 1);

        assert_eq!(align_to_segment_beg(0), 0);
        assert_eq!(align_to_segment_beg(7), 0);
        assert_eq!(align_to_segment_beg(8), 8);
        assert_eq!(align_to_segment_beg(-1), -8);
        assert_eq!(align_to_segment_beg(-8), -8);
        assert_eq!(align_to_segment_beg(-9), -16);

        assert_eq!(align_to_segment_end(0), 0);
        assert_eq!(align_to_segment_end(1), 8);
        assert_eq!(align_to_segment_end(8), 8);
        assert_eq!(align_to_segment_end(9), 16);
        assert_eq!(align_to_segment_end(-1), 0);
        assert_eq!(align_to_segment_end(-8), -8);
        assert_eq!(align_to_segment_end(-9), -8);
    }

    #[test]
    fn lod_cache_size_normal_and_height_helpers() {
        assert_eq!(estimate_cache_size(0.0, 50.0), 16);
        assert_eq!(estimate_cache_size(100000.0, 1.0), 4096);
        assert_eq!(estimate_cache_size(1200.0, 50.0), 98);

        let flat = compute_terrain_normal(0.0, 0.0, 50.0, 1);
        assert_eq!(flat.x, 0.0);
        assert_eq!(flat.y, -1.0);
        assert_eq!(flat.z, 0.0);
        let deg = compute_terrain_normal(1.0, 2.0, 0.0, 1);
        assert_eq!(deg, LodVec3 { x: 0.0, y: 0.0, z: 0.0 });
        let sloped = compute_terrain_normal(10.0, -5.0, 10.0, 2);
        let len = (sloped.x * sloped.x + sloped.y * sloped.y + sloped.z * sloped.z).sqrt();
        assert!((len - 1.0).abs() < 1e-6);

        assert_eq!(short_to_height_lod(0), 0.0);
        assert_eq!(short_to_height_lod(100), 100.0 * LAND_DATA_SCALE);
        assert_eq!(height_to_short_lod(0.0), 0);
        assert_eq!(height_to_short_lod(-0.01), -1);
        assert_eq!(height_to_short_lod(100.0 * LAND_DATA_SCALE), 100);

        assert_eq!(interpolate_height(0.25, 0.5, 0.0, 4.0, 8.0, 100.0), 5.0);
        assert_eq!(interpolate_height(0.75, 0.75, 0.0, 4.0, 8.0, 20.0), 13.0);
        assert_eq!(
            interpolate_height_derivatives(0.25, 0.5, 0.0, 4.0, 8.0, 100.0, 0.25),
            HeightDerivatives { dx: 1.0, dz: 2.0 }
        );
        assert_eq!(
            interpolate_height_derivatives(0.75, 0.75, 0.0, 4.0, 8.0, 20.0, 0.25),
            HeightDerivatives { dx: 3.0, dz: 4.0 }
        );
        assert_eq!(
            interpolate_height_derivatives(0.5, 0.5, 0.0, 4.0, 8.0, 100.0, 0.25),
            HeightDerivatives { dx: 1.0, dz: 2.0 }
        );
    }

    #[test]
    fn road_link_center_edges() {
        assert_eq!(road_link_center(&[]), Vector3::ZERO);

        let single = [Vector3::new(-3.5, 2.0, 7.25)];
        assert_eq!(road_link_center(&single), single[0]);

        let pair = [Vector3::new(1.0, 2.0, 3.0), Vector3::new(5.0, -2.0, 9.0)];
        assert_eq!(road_link_center(&pair), Vector3::new(3.0, 0.0, 6.0));

        let triple =
            [Vector3::new(1.0, 0.0, 0.0), Vector3::new(2.0, 0.0, 0.0), Vector3::new(3.0, 0.0, 0.0)];
        let inv3 = (1.0_f64 / 3.0_f64) as f32;
        assert_eq!(road_link_center(&triple).x.to_bits(), (6.0_f32 * inv3).to_bits());
    }

    #[test]
    fn road_link_nearest_connection_dist2_edges() {
        assert_eq!(road_link_nearest_connection_dist2(&[], Vector3::ZERO), 1e10_f32);

        // Y difference is ignored (XZ distance only).
        let conns = [
            Vector3::new(10.0, 999.0, 0.0),
            Vector3::new(3.0, -50.0, 4.0),
            Vector3::new(-100.0, 0.0, -100.0),
        ];
        assert_eq!(road_link_nearest_connection_dist2(&conns, Vector3::ZERO), 25.0);

        // Farther than 1e10 sentinel keeps the sentinel.
        let far = [Vector3::new(1e6, 0.0, 0.0)];
        assert_eq!(road_link_nearest_connection_dist2(&far, Vector3::ZERO), 1e10_f32);

        // Exact zero distance.
        assert_eq!(road_link_nearest_connection_dist2(&conns, Vector3::new(3.0, 123.0, 4.0)), 0.0);
    }

    #[test]
    fn road_cost_and_heur_edges() {
        let z = Vector3::ZERO;
        assert_eq!(road_cost(z, z), 0.0);
        assert_eq!(road_heur(z, z), 0.0);

        let a = Vector3::new(-1.0, 2.0, -3.0);
        let b = Vector3::new(2.0, 6.0, -3.0);
        let cost = road_cost(a, b);
        let heur = road_heur(a, b);
        assert!((cost - 5.0).abs() < 1e-4);
        assert_eq!(heur.to_bits(), ((f64::from(cost) * 0.5_f64) as f32).to_bits());
        // Symmetry.
        assert_eq!(road_cost(a, b).to_bits(), road_cost(b, a).to_bits());
    }

    #[test]
    fn avoid_steep_change_edges() {
        let mut ch = false;
        // abs(x) > abs(val) returns val unchanged without setting some_change.
        assert_eq!(avoid_steep_change(3, 5, &mut ch), 3);
        assert!(!ch);
        assert_eq!(avoid_steep_change(-3, -4, &mut ch), -3);
        assert!(!ch);

        // Equal values: dif == 0, some_change stays false.
        assert_eq!(avoid_steep_change(5, 5, &mut ch), 5);
        assert!(!ch);

        // Within maxDif = 2.
        assert_eq!(avoid_steep_change(4, 2, &mut ch), 4);
        assert!(ch);
        ch = false;
        assert_eq!(avoid_steep_change(-4, -2, &mut ch), -4);
        assert!(ch);

        // Clamped to +2 / -2.
        ch = false;
        assert_eq!(avoid_steep_change(10, 2, &mut ch), 4);
        assert!(ch);
        ch = false;
        assert_eq!(avoid_steep_change(-10, -2, &mut ch), -4);
        assert!(ch);

        // Zero target, non-zero x (abs(x) > 0).
        ch = false;
        assert_eq!(avoid_steep_change(0, 1, &mut ch), 0);
        assert!(!ch);

        // i32::MIN wraparound does not panic.
        ch = false;
        let _ = avoid_steep_change(i32::MIN, i32::MIN, &mut ch);
        assert!(!ch);
        // i32::MAX - i32::MIN wraps to -1, and i32::MIN + (-1) wraps to i32::MAX.
        let r = avoid_steep_change(i32::MAX, i32::MIN, &mut ch);
        assert_eq!(r, i32::MAX);
        assert!(ch);
    }

    #[test]
    fn cmp_mountains_edges() {
        assert_eq!(cmp_mountains(0.0, 0.0), 0);
        assert_eq!(cmp_mountains(10.0, 10.0), 0);
        assert_eq!(cmp_mountains(10.0, 20.0), 1);
        assert_eq!(cmp_mountains(20.0, 10.0), -1);
        assert_eq!(cmp_mountains(-5.0, -2.0), 1);
        assert_eq!(cmp_mountains(-2.0, -5.0), -1);
        assert_eq!(cmp_mountains(f32::NAN, 1.0), 0);
        assert_eq!(cmp_mountains(1.0, f32::NAN), 0);
        assert_eq!(cmp_mountains(f32::INFINITY, f32::INFINITY), 0);
        assert_eq!(cmp_mountains(f32::NEG_INFINITY, f32::INFINITY), 1);
        assert_eq!(cmp_mountains(f32::INFINITY, f32::NEG_INFINITY), -1);
    }

    #[test]
    fn sensor_unimportance_edges() {
        let z = Vector3::ZERO;
        // Clamped below 2.0.
        assert_eq!(sensor_unimportance(0.0, z, z), 2.0);
        assert_eq!(sensor_unimportance(-5.0, z, z), 2.0);
        assert_eq!(sensor_unimportance(2.0, z, z), 2.0);
        assert_eq!(sensor_unimportance(3.5, z, z), 3.5);

        // Exact boundary at 200 (not > 40000).
        assert_eq!(sensor_unimportance(3.0, z, Vector3::new(200.0, 0.0, 0.0)), 3.0);
        // Just over 200: doubled once.
        assert_eq!(sensor_unimportance(3.0, z, Vector3::new(200.01, 0.0, 0.0)), 6.0);

        // Exact boundary at 600 (only > 40000, not > 360000).
        assert_eq!(sensor_unimportance(3.0, z, Vector3::new(600.0, 0.0, 0.0)), 6.0);
        // Just over 600: doubled twice (x4).
        assert_eq!(sensor_unimportance(3.0, z, Vector3::new(600.01, 0.0, 0.0)), 12.0);

        // NaN visible_size stays NaN (saturateMax does not replace NaN).
        assert!(sensor_unimportance(f32::NAN, z, z).is_nan());
        // Infinity distance doubles twice.
        assert_eq!(sensor_unimportance(1.0, z, Vector3::new(f32::INFINITY, 0.0, 0.0)), 8.0);
    }

    #[test]
    fn select_road_list_cell_edges() {
        // In range.
        assert_eq!(select_road_list_cell(125.0, 275.0, 1.0 / 50.0, 255), (2, 5));
        // Negative coordinates clamped to 0.
        assert_eq!(select_road_list_cell(-100.0, -0.1, 1.0 / 50.0, 255), (0, 0));
        // Beyond mask clamped to land_range_mask.
        assert_eq!(select_road_list_cell(99999.0, 12800.0, 1.0 / 50.0, 255), (255, 255));
        // Mixed out-of-range axes.
        assert_eq!(select_road_list_cell(-50.0, 50000.0, 1.0 / 50.0, 255), (0, 255));
        // toIntFloor(x) = toInt(x - 0.5) uses round-ties-to-even:
        // odd integer 255.0 -> 254.5 -> 254; even integer 254.0 -> 253.5 -> 254; 256.0 -> 255.5 -> 256 clamped to 255.
        assert_eq!(select_road_list_cell(255.0 * 64.0, 254.0 * 64.0, 1.0 / 64.0, 255), (254, 254));
        assert_eq!(select_road_list_cell(256.0 * 64.0, 255.1 * 64.0, 1.0 / 64.0, 255), (255, 255));
    }
}
