use super::{Mat4, Vec3};
use crate::number::max;

/// Corners of a piece of the camera's view: 0 to 3 are near and 4 to 7 far, each four in the
/// order (-x, -y), (+x, -y), (+x, +y), (-x, +y).
pub type Corners = [Vec3; 8];

/// x and y of the corners of a face.
pub(super) const FACE: [(f32, f32); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];

pub fn frustum_corners_ws(inv_view_proj: &Mat4) -> Corners {
    std::array::from_fn(|i| {
        let (x, y) = FACE[i % 4];
        inv_view_proj.transform_point(Vec3::new(x, y, if i < 4 { 0.0 } else { 1.0 }))
    })
}

/// The part between the fractions `t0` and `t1` of the way from near to far.
pub fn slice_frustum(corners: &Corners, t0: f32, t1: f32) -> Corners {
    std::array::from_fn(|i| corners[i % 4].lerp(corners[i % 4 + 4], if i < 4 { t0 } else { t1 }))
}

/// View along `sun_dir`, the direction in which the light travels.
pub fn light_view(sun_dir: Vec3, up: Vec3) -> Mat4 {
    Mat4::look_at(Vec3::ZERO, sun_dir.normalize(), up)
}

/// Projection that maps a box of light space to the clip cube.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrthoFit {
    pub proj: Mat4,
    pub min: Vec3,
    pub max: Vec3,
}

impl OrthoFit {
    fn of(min: Vec3, max: Vec3) -> Self {
        // Points in front of the light have a negative z, so the largest z is the near plane.
        let proj = Mat4::ortho(min.x, max.x, min.y, max.y, -max.z, -min.z);
        Self { proj, min, max }
    }
}

pub fn fit_ortho(light_view: &Mat4, points: &[Vec3]) -> OrthoFit {
    let mut points = points.iter().map(|&p| light_view.transform_point(p));
    let Some(first) = points.next() else {
        return OrthoFit { proj: Mat4::IDENTITY, min: Vec3::ZERO, max: Vec3::ZERO };
    };
    let (mut low, mut high) =
        points.fold((first, first), |(low, high), p| (low.min(p), high.max(p)));
    // The projection must not divide by zero.
    let widen = |low: &mut f32, high: &mut f32| {
        const EPSILON: f32 = 1e-4;
        if *high - *low < EPSILON {
            *high += EPSILON;
            *low -= EPSILON;
        }
    };
    widen(&mut low.x, &mut high.x);
    widen(&mut low.y, &mut high.y);
    widen(&mut low.z, &mut high.z);
    OrthoFit::of(low, high)
}

/// Moves the box to the grid of the shadow map's texels, so that a shift by less than a texel
/// gives the same matrix and shadow edges do not crawl. The size stays the same.
pub fn snap_to_texel_grid(fit: &OrthoFit, resolution: i32) -> OrthoFit {
    if resolution <= 0 {
        return *fit;
    }
    let res = resolution as f32;
    let snap = |low: f32, high: f32| {
        let texel = (high - low) / res;
        let low = if texel <= 0.0 { low } else { (low / texel).floor() * texel };
        (low, low + texel * res)
    };
    let (min_x, max_x) = snap(fit.min.x, fit.max.x);
    let (min_y, max_y) = snap(fit.min.y, fit.max.y);
    OrthoFit::of(Vec3::new(min_x, min_y, fit.min.z), Vec3::new(max_x, max_y, fit.max.z))
}

/// Its size does not change when the camera turns, and with it not the size of the texels.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoundingSphere {
    pub center: Vec3,
    pub radius: f32,
}

pub fn frustum_bounding_sphere(corners: &Corners) -> BoundingSphere {
    let center = corners.iter().fold(Vec3::ZERO, |sum, &c| sum + c) * (1.0 / 8.0);
    let square = corners.iter().fold(0.0, |square, &c| {
        let d = c - center;
        max(square, d.dot(d))
    });
    BoundingSphere { center, radius: square.sqrt() }
}

/// Box around a sphere of the world, on the grid of texels and one texel wider on each side.
/// `z_pad` moves the near plane towards the light, for casters above what receives the shadow.
pub fn fit_ortho_sphere(
    light_view: &Mat4,
    center: Vec3,
    radius: f32,
    resolution: i32,
    z_pad: f32,
) -> OrthoFit {
    let radius = if radius < 1e-4 { 1e-4 } else { radius };
    let center = light_view.transform_point(center);
    let diameter = 2.0 * radius;
    let texel = diameter / resolution.max(1) as f32;
    let low = |center: f32| ((center - radius) / texel).floor() * texel - texel;
    let (min_x, min_y) = (low(center.x), low(center.y));
    let extent = diameter + 2.0 * texel;
    OrthoFit::of(
        Vec3::new(min_x, min_y, center.z - radius),
        Vec3::new(min_x + extent, min_y + extent, center.z + radius + max(0.0, z_pad)),
    )
}
