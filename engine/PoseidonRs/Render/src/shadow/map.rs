use super::{Mat4, Vec3};
use crate::number::{max, min, truncate};

/// Keeps a surface from casting a shadow on itself.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bias {
    /// Subtracted from the depth of the receiver.
    pub depth: f32,
    /// How far to move the receiver along its normal.
    pub normal_offset: f32,
}

/// Neither vector has to have length 1.
pub fn shadow_bias(normal: Vec3, light_dir: Vec3, texel_world_size: f32) -> Bias {
    let towards_light = (light_dir * -1.0).normalize();
    let cos = max(1e-4, min(1.0, normal.normalize().dot(towards_light)));
    let sin = max(0.0, 1.0 - cos * cos).sqrt();
    let tan = sin / cos;
    Bias {
        depth: min(0.01, 0.0008 + 0.0025 * tan),
        normal_offset: min(texel_world_size * 2.0, texel_world_size * 2.0 * sin),
    }
}

/// A place in a shadow map: `u`, `v` and `depth` are in 0 to 1 if it is inside.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowUv {
    pub u: f32,
    pub v: f32,
    pub depth: f32,
    pub in_map: bool,
}

pub fn world_to_shadow_uv(light_vp: &Mat4, p: Vec3) -> ShadowUv {
    let p = light_vp.transform_point(p);
    let (u, v, depth) = (p.x * 0.5 + 0.5, p.y * 0.5 + 0.5, p.z);
    ShadowUv { u, v, depth, in_map: [u, v, depth].iter().all(|i| (0.0..=1.0).contains(i)) }
}

pub fn shadow_uv_to_world(inv_light_vp: &Mat4, u: f32, v: f32, depth: f32) -> Vec3 {
    inv_light_vp.transform_point(Vec3::new(u * 2.0 - 1.0, v * 2.0 - 1.0, depth))
}

/// Depth of what is nearest to the light, row by row; 1 where there is nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DepthMap<D = Vec<f32>> {
    pub width: i32,
    pub height: i32,
    pub depth: D,
}

/// How much light reaches a point, from 0 to 1: the share of the `2 * pcf_radius + 1` squared
/// texels around it that nothing covers. The shader does the same.
pub fn sample_shadow<D: AsRef<[f32]>>(
    map: &DepthMap<D>,
    light_vp: &Mat4,
    p: Vec3,
    depth_bias: f32,
    pcf_radius: i32,
) -> f32 {
    if map.width <= 0 || map.height <= 0 {
        return 1.0;
    }
    let place = world_to_shadow_uv(light_vp, p);
    if !place.in_map {
        return 1.0;
    }
    let radius = i64::from(pcf_radius.max(0));
    // Texels around the place that are on the map.
    let around = |at: f32, size: i32| {
        let texel = i64::from(truncate(((at * size as f32 - 0.5) + 0.5).floor()));
        (texel - radius).max(0)..(texel + radius + 1).min(size.into())
    };
    let (mut lit, mut total) = (0i64, 0i64);
    for y in around(place.v, map.height) {
        for x in around(place.u, map.width) {
            // DIVERGENCE: C++ reads past the end of a map that is smaller than it claims. Here
            // the rest is empty.
            let index = usize::try_from(y * i64::from(map.width) + x).ok();
            let stored = index.and_then(|i| map.depth.as_ref().get(i)).copied().unwrap_or(1.0);
            total += 1;
            lit += i64::from(place.depth - depth_bias <= stored);
        }
    }
    if total == 0 {
        1.0
    } else {
        lit as f32 / total as f32
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tri {
    pub a: Vec3,
    pub b: Vec3,
    pub c: Vec3,
}

/// The shadow map of some triangles, computed without a graphics card.
pub fn cpu_raster_depth(tris: &[Tri], light_vp: &Mat4, resolution: i32) -> DepthMap {
    let size = resolution.max(0);
    let mut depth = vec![1.0; size as usize * size as usize];
    raster_depth_into(tris, light_vp, size, &mut depth);
    DepthMap { width: size, height: size, depth }
}

/// Draws into a map of `resolution` squared texels.
pub fn raster_depth_into(tris: &[Tri], light_vp: &Mat4, resolution: i32, depth: &mut [f32]) {
    let res = resolution as f32;
    let Ok(width) = usize::try_from(resolution) else { return };
    if width == 0 {
        return;
    }
    for tri in tris {
        let [a, b, c] = [tri.a, tri.b, tri.c].map(|corner| {
            let p = light_vp.transform_point(corner);
            Vec3::new((p.x * 0.5 + 0.5) * res, (p.y * 0.5 + 0.5) * res, p.z)
        });
        let area2 = edge(a, b, c.x, c.y);
        if area2.abs() < 1e-9 {
            continue;
        }
        // From the texel of the smallest to that of the largest coordinate, on the map.
        let range = |a: f32, b: f32, c: f32| {
            let first = truncate(min(min(a, b), c).floor()).max(0);
            let last = truncate(max(max(a, b), c).ceil()).min(resolution - 1);
            first..=last
        };
        for y in range(a.y, b.y, c.y) {
            for x in range(a.x, b.x, c.x) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let l0 = edge(b, c, px, py) / area2;
                let l1 = edge(c, a, px, py) / area2;
                let l2 = edge(a, b, px, py) / area2;
                const MARGIN: f32 = -1e-5;
                if l0 < MARGIN || l1 < MARGIN || l2 < MARGIN {
                    continue;
                }
                let new = l0 * a.z + l1 * b.z + l2 * c.z;
                // Both are at least 0 and below the resolution.
                if let Some(old) = depth.get_mut(y as usize * width + x as usize) {
                    if new < *old {
                        *old = new;
                    }
                }
            }
        }
    }
}

/// Twice the area of the triangle of `a`, `b` and the point.
fn edge(a: Vec3, b: Vec3, px: f32, py: f32) -> f32 {
    (b.x - a.x) * (py - a.y) - (b.y - a.y) * (px - a.x)
}

/// How a face takes part in the shadow map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CasterMode {
    Skip,
    Solid,
    /// With the holes of its texture, for leaves and fences.
    AlphaTest,
}

/// `special` are the flags of the face. `skip_mask` wins over `alpha_mask`.
pub const fn classify_shadow_caster(special: i32, skip_mask: i32, alpha_mask: i32) -> CasterMode {
    if special & skip_mask != 0 {
        CasterMode::Skip
    } else if special & alpha_mask != 0 {
        CasterMode::AlphaTest
    } else {
        CasterMode::Solid
    }
}
