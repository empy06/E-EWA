//! `EngineGL33_Material.cpp`: the material of what is drawn next.

use poseidon_core::math::Vector3;

use super::{Shaders, Specular};
use crate::color::Color;
use crate::gl::Device;
use crate::light::{Lamp, Material};

/// How many lamps a draw can have.
pub const MAX_LAMPS: usize = 8;

/// The light at the moment.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MaterialLight {
    /// Of the sun.
    pub diffuse: Color,
    pub ambient: Color,
    /// How dark it is, from 0 by day to 1.
    pub night: f32,
    pub camera: [f32; 3],
}

/// What makes a draw look different besides the material. The sun and the night do not count, because
/// they stay during a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MaterialKey {
    /// Then lamps light it as if it was night.
    pub without_sun: bool,
    /// A number that is the same for the same lamps.
    pub lamps: u64,
}

/// The material that has been set.
pub struct MaterialSet {
    material: Material,
    /// `None` if it has to be set again in any case.
    without_sun: Option<bool>,
    lamps: u64,
}

impl Default for MaterialSet {
    fn default() -> Self {
        let material = Material::normal(Color::BLACK);
        Self { material, without_sun: Some(false), lamps: 0 }
    }
}

impl Shaders {
    /// `SetMaterial` does nothing for a material that is set.
    pub fn is_material_set(&self, material: &Material, key: MaterialKey) -> bool {
        let set = &self.material;
        material.is_like(&set.material)
            && set.without_sun == Some(key.without_sun)
            && set.lamps == key.lamps
    }

    /// `DoSetMaterial`. For `sun` see [`Self::select_vertex_shader`].
    pub fn set_material(
        &mut self,
        device: &Device,
        material: &Material,
        key: MaterialKey,
        lamps: &[Lamp],
        light: &MaterialLight,
        sun: Option<Vector3>,
    ) {
        self.material = MaterialSet {
            material: *material,
            without_sun: Some(key.without_sun),
            lamps: key.lamps,
        };
        let gl = &*device.gl;
        self.constants.set_material(gl, material, light);
        let night = if key.without_sun { 1.0 } else { light.night };
        self.constants.set_lamps(gl, lamps, material, night, light.camera);
        let specular = if material.specular_power > 0 { Specular::With } else { Specular::Without };
        self.select_specular(device, specular, sun);
    }

    /// The next material is set even if it is the same.
    pub fn forget_material(&mut self) {
        self.material.without_sun = None;
    }

    /// `Init3DState`: as if a black material was set.
    pub fn start_material(&mut self) {
        let set = &mut self.material;
        let Material { specular, specular_power, .. } = set.material;
        set.material = Material { specular, specular_power, ..Material::normal(Color::BLACK) };
        set.without_sun = Some(false);
    }
}
