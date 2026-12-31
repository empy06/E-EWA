use super::fit::FACE;
use super::{
    fit_ortho_sphere, frustum_bounding_sphere, frustum_corners_ws, light_view, slice_frustum,
    Corners, Mat4, Vec3,
};
use crate::number::max;

pub const MAX_CASCADES: usize = 4;

/// Fills `splits` with distances from `near` to `far`: `lambda` 0 divides them evenly, 1 in
/// equal ratios.
pub fn cascade_splits(near: f32, far: f32, lambda: f32, splits: &mut [f32]) {
    let n = splits.len().saturating_sub(1);
    for (i, split) in splits.iter_mut().enumerate() {
        *split = if i == 0 {
            near
        } else if i == n {
            far
        } else {
            let p = i as f32 / n as f32;
            let even = near + (far - near) * p;
            lambda * (near * (far / near).powf(p)) + (1.0 - lambda) * even
        };
    }
}

/// Position, directions and the tangents of half the field of view.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub position: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub tan_half_x: f32,
    pub tan_half_y: f32,
}

pub fn camera_frustum_corners_world(camera: &Camera, near: f32, far: f32) -> Corners {
    std::array::from_fn(|i| {
        let (x, y) = FACE[i % 4];
        let d = if i < 4 { near } else { far };
        camera.position
            + camera.forward * d
            + camera.right * (camera.tan_half_x * d * x)
            + camera.up * (camera.tan_half_y * d * y)
    })
}

/// What all cascades of a frame have in common.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightFit {
    /// Direction in which the light travels.
    pub sun_dir: Vec3,
    pub up: Vec3,
    /// Texels on each side of the shadow map.
    pub resolution: i32,
    /// How far above the receivers casters may be.
    pub z_pad: f32,
}

/// World to shadow map, for the part from `t0` to `t1` of the camera's view.
pub fn cascade_light_vp_world(corners: &Corners, t0: f32, t1: f32, light: &LightFit) -> Mat4 {
    let sphere = frustum_bounding_sphere(&slice_frustum(corners, t0, t1));
    let view = light_view(light.sun_dir, light.up);
    let fit = fit_ortho_sphere(&view, sphere.center, sphere.radius, light.resolution, light.z_pad);
    fit.proj * view
}

/// The same from the inverse of the camera's matrix.
pub fn compute_cascade_light_vp(
    inv_camera_view_proj: &Mat4,
    t0: f32,
    t1: f32,
    light: &LightFit,
) -> Mat4 {
    cascade_light_vp_world(&frustum_corners_ws(inv_camera_view_proj), t0, t1, light)
}

/// Makes a matrix for positions in the world take positions relative to the camera.
pub fn to_camera_relative(world_light_vp: &Mat4, camera: Vec3) -> Mat4 {
    *world_light_vp * Mat4::translation(camera)
}

/// Relative to the camera on both sides, so that all numbers stay small, but on a grid of texels
/// that is fixed in the world.
pub fn cascade_light_vp_stable(
    corners: &Corners,
    t0: f32,
    t1: f32,
    light: &LightFit,
    camera: Vec3,
) -> Mat4 {
    let sphere = frustum_bounding_sphere(&slice_frustum(corners, t0, t1));
    stable_light_vp(sphere.center, sphere.radius, light, camera)
}

/// Covers everything around the camera up to `radius`, also behind it, from where shadows can
/// fall into view.
pub fn omni_sphere_light_vp(camera: Vec3, radius: f32, light: &LightFit) -> Mat4 {
    stable_light_vp(Vec3::ZERO, radius, light, camera)
}

/// `center` is relative to `camera`.
fn stable_light_vp(center: Vec3, radius: f32, light: &LightFit, camera: Vec3) -> Mat4 {
    let view = light_view(light.sun_dir, light.up);
    let center = view.transform_point(center);
    let radius = if radius < 1e-4 { 1e-4 } else { radius };
    let wide_radius = f64::from(radius);
    let texel = (2.0 * wide_radius) / f64::from(light.resolution.max(1));

    // The position of the camera is the only large number. It is gone from the result.
    let low = |row: usize, center: f32| {
        let at = |column| f64::from(view.at(row, column));
        let camera = at(0) * f64::from(camera.x)
            + at(1) * f64::from(camera.y)
            + at(2) * f64::from(camera.z)
            + at(3);
        let world = (f64::from(center) - wide_radius) + camera;
        let snapped = (world / texel).floor() * texel - texel;
        (snapped - camera) as f32
    };
    let (min_x, min_y) = (low(0, center.x), low(1, center.y));
    let extent = (2.0 * wide_radius + 2.0 * texel) as f32;
    let z_min = center.z - radius;
    let z_max = center.z + radius + max(0.0, light.z_pad);
    Mat4::ortho(min_x, min_x + extent, min_y, min_y + extent, -z_max, -z_min) * view
}

/// The first cascade that reaches further than `eye_depth`, or their number.
pub fn select_cascade(eye_depth: f32, split_distances: &[f32]) -> usize {
    split_distances.iter().position(|&split| eye_depth < split).unwrap_or(split_distances.len())
}

/// Strength of shadows, from 1 to 0 over the last `fade_range` before `last_split`.
pub fn shadow_far_fade(eye_depth: f32, last_split: f32, fade_range: f32) -> f32 {
    if fade_range <= 0.0 {
        return if eye_depth <= last_split { 1.0 } else { 0.0 };
    }
    ((last_split - eye_depth) / fade_range).clamp(0.0, 1.0)
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CascadeBuildParams {
    pub camera: Camera,
    pub near: f32,
    pub far: f32,
    pub sun_dir: Vec3,
    /// 1 to 4; others are clamped.
    pub count: i32,
    /// Shadows reach this fraction of the way from `near` to `far`.
    pub distance_coef: f32,
    /// See [`cascade_splits`].
    pub split_coef: f32,
    pub resolution: i32,
    pub z_pad: f32,
    /// How many of the cascades are spheres around the camera.
    pub omni_count: i32,
    /// Their radius as a fraction of the reach of shadows.
    pub omni_coef: [f32; MAX_CASCADES],
}

/// Values after the first `count` are 0.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CascadeSet {
    pub count: i32,
    pub omni_count: i32,
    /// From positions relative to the camera to the shadow map.
    pub cam_rel_vp: [Mat4; MAX_CASCADES],
    /// How far away each cascade ends.
    pub split_view_dist: [f32; MAX_CASCADES],
    /// Radius of a sphere, 0 for the other cascades.
    pub omni_radius: [f32; MAX_CASCADES],
}

/// Slices of the camera's view only: ignores `omni_count`.
// DIVERGENCE: C++ leaves the radii uninitialised, and in both functions what is after the last
// cascade. Here they are 0.
pub fn build_shadow_cascades(params: &CascadeBuildParams) -> CascadeSet {
    build_shadow_cascades_tiered(&CascadeBuildParams { omni_count: 0, ..*params })
}

/// Spheres around the camera first, then slices of its view from the last sphere to where
/// shadows end.
pub fn build_shadow_cascades_tiered(params: &CascadeBuildParams) -> CascadeSet {
    let near = params.near;
    let count = params.count.clamp(1, MAX_CASCADES as i32);
    let omni_count = params.omni_count.clamp(0, count);
    let mut set = CascadeSet { count, omni_count, ..CascadeSet::default() };
    let (count, omni_count) = (count as usize, omni_count as usize);

    // Also if `far` is not a number.
    let far = if params.far > near + 1.0 { params.far } else { near + 1.0 };
    let mut shadow_far = near + params.distance_coef * (far - near);
    if shadow_far < near + 1.0 {
        shadow_far = near + 1.0;
    }

    let sun_dir = params.sun_dir.normalize();
    let vertical = if sun_dir.y < 0.0 { -sun_dir.y } else { sun_dir.y } > 0.99;
    let up = if vertical { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(0.0, 1.0, 0.0) };
    let light = LightFit { sun_dir, up, resolution: params.resolution, z_pad: params.z_pad };

    let mut frustum_near = near;
    for i in 0..omni_count {
        // At most 3 cm for each texel of the first sphere, 6 cm in the second and so on:
        // otherwise a large reach makes even close shadows coarse.
        let most = 0.03 * (i + 1) as f32 * 0.5 * params.resolution.max(1) as f32;
        let mut radius = params.omni_coef[i] * shadow_far;
        if radius > most {
            radius = most;
        }
        if radius < 1.0 {
            radius = 1.0;
        }
        set.cam_rel_vp[i] = omni_sphere_light_vp(params.camera.position, radius, &light);
        set.omni_radius[i] = radius;
        set.split_view_dist[i] = radius;
        frustum_near = radius;
    }
    if frustum_near < near {
        frustum_near = near;
    }
    if omni_count == count {
        return set;
    }

    let at_origin = Camera { position: Vec3::ZERO, ..params.camera };
    let corners = camera_frustum_corners_world(&at_origin, near, shadow_far);
    let mut splits = [0.0; MAX_CASCADES + 1];
    let splits = &mut splits[..=count - omni_count];
    cascade_splits(frustum_near, shadow_far, params.split_coef, splits);
    let fraction = |split: f32| (split - near) / (shadow_far - near);
    for (i, ends) in (omni_count..count).zip(splits.windows(2)) {
        let (t0, t1) = (fraction(ends[0]), fraction(ends[1]));
        set.cam_rel_vp[i] =
            cascade_light_vp_stable(&corners, t0, t1, &light, params.camera.position);
        set.split_view_dist[i] = ends[1];
    }
    set
}

/// The first cascade that covers a place: spheres by its distance from the camera, slices by its
/// depth. The number of cascades if none does. The spheres are the first of `split_distances`.
pub fn select_shadow_tier(
    distance: f32,
    eye_depth: f32,
    omni_radii: &[f32],
    split_distances: &[f32],
) -> usize {
    let covers = |(i, &split): (usize, &f32)| match omni_radii.get(i) {
        Some(&radius) => distance <= radius,
        None => eye_depth <= split,
    };
    split_distances.iter().enumerate().position(covers).unwrap_or(split_distances.len())
}

/// How much of the next cascade to mix in, from 0 to 1 over the last `band` before this one ends.
pub fn cascade_blend_weight(eye_depth: f32, cascade_far: f32, band: f32) -> f32 {
    if band <= 0.0 {
        return 0.0;
    }
    ((eye_depth - (cascade_far - band)) / band).clamp(0.0, 1.0)
}
