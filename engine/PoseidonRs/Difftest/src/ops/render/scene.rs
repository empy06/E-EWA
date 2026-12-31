//! Counterpart of `render_scene.hpp`.

use poseidon_core::math::{round, round_down, Plane};
use poseidon_render::mesh::Frustum;

use super::math::vector;
use super::Script;

pub fn camera(script: &mut Script) -> Frustum {
    Frustum {
        near: script.float(0.1, 2.0),
        far: script.float(50.0, 200.0),
        user: Plane { normal: vector(script, 1.0), d: script.float(-10.0, 10.0) },
        has_user: script.flag(),
    }
}

/// 5 by 5 heights, every 10 meters.
pub struct Landscape([f32; 25]);

impl Landscape {
    pub fn new(script: &mut Script) -> Self {
        Self(script.floats(-20.0, 20.0))
    }

    /// Without heights above or below `reach`.
    pub fn limited(self, reach: f32) -> Self {
        Self(self.0.map(|height| if height.abs() <= reach { height } else { 0.0 }))
    }

    fn at(&self, x: i32, z: i32) -> f32 {
        if x < 5 && z < 5 {
            self.0[(z * 5 + x) as usize]
        } else {
            0.0
        }
    }

    /// `SurfaceY`.
    pub fn surface(&self, x: f32, z: f32) -> f32 {
        let (x, z) = (x * (1.0 / 10.0), z * (1.0 / 10.0));
        let (xi, zi) = (round_down(x), round_down(z));
        let (dx, dz) = (x - xi as f32, z - zi as f32);
        let is_in = |x: i32, z: i32| (x | z) & !7 == 0;
        if !is_in(xi, zi) || !is_in(xi.wrapping_add(1), zi.wrapping_add(1)) {
            return -100.0;
        }
        let y00 = self.at(xi, zi);
        let y01 = self.at(xi + 1, zi);
        let y10 = self.at(xi, zi + 1);
        let y11 = self.at(xi + 1, zi + 1);
        if dx <= 1.0 - dz {
            y00 + (y10 - y00) * dz + (y01 - y00) * dx
        } else {
            y10 + (y01 - y11) - (y10 - y11) * dx - (y01 - y11) * dz
        }
    }
}

/// `FogFunction`, linear.
pub struct FogTable {
    start2: f32,
    divisor: f32,
    fog: [u8; 256],
}

impl FogTable {
    pub fn new(script: &mut Script) -> Self {
        let start = script.float(0.0, 20.0);
        let end = start + script.float(5.0, 40.0);
        let (start2, end2) = (start * start, end * end);
        let mut fog = std::array::from_fn(|i| {
            let part = i as f32 * (1.0 / 255.0);
            let distance = (part * (end2 - start2) + start2).sqrt();
            round((distance - start) * (1.0 / (end - start)) * 256.0).clamp(0, 255) as u8
        });
        fog[255] = 255;
        Self { start2, divisor: 255.0 / (end2 - start2), fog }
    }

    pub fn at(&self, distance2: f32) -> i32 {
        let index = round_down((distance2 - self.start2) * self.divisor);
        self.fog[index.clamp(0, 255) as usize].into()
    }
}
