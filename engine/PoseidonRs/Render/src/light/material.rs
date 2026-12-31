//! `TLMaterial` and its predefined kinds from `TransLight.cpp` and `SpecLods.hpp`, and `Combine`
//! from `Material.cpp`.

use crate::color::Color;

/// `TLMaterial`: how much of each light a surface reflects.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub emissive: Color,
    pub ambient: Color,
    pub diffuse: Color,
    /// Not used for lighting on the processor.
    pub specular: Color,
    /// How much light of the sun is added without regard to the direction.
    pub forced_diffuse: Color,
    /// The flags of a draw ("special").
    pub flags: u32,
    pub specular_power: i32,
}

/// The kinds that a model can ask for by number. Every other number is [`Material::normal`].
pub mod kind {
    pub const SHINING: i32 = 200;
    pub const IN_SHADOW: i32 = 201;
    pub const HALF_LIGHTED: i32 = 202;
    pub const FULL_LIGHTED: i32 = 203;
    pub const INSIDE: i32 = 204;
    pub const IN_SHADOW_75: i32 = 205;
    pub const INSIDE_75: i32 = 206;
    pub const IN_SHADOW_50: i32 = 207;
    pub const INSIDE_50: i32 = 208;
}

impl Material {
    /// Reflects and emits nothing.
    pub(super) const BLACK: Self = Self {
        emissive: Color::BLACK,
        ambient: Color::BLACK,
        diffuse: Color::BLACK,
        specular: Color::BLACK,
        forced_diffuse: Color::BLACK,
        flags: 0,
        specular_power: 0,
    };

    /// `CreateMaterialNormal`.
    pub fn normal(color: Color) -> Self {
        Self { ambient: color, diffuse: color, ..Self::BLACK }
    }

    /// `CreateMaterialShining`.
    pub fn shining(color: Color) -> Self {
        Self { emissive: color, ..Self::BLACK }
    }

    /// `CreateMaterialConstant`: `factor` is how much of the sun it gets.
    pub fn constant(color: Color, factor: f32) -> Self {
        let diffuse = color * factor * 0.5;
        Self {
            ambient: color,
            forced_diffuse: diffuse,
            diffuse: diffuse.with_alpha(color.a),
            ..Self::BLACK
        }
    }

    /// `CreateMaterial`; for `kind` see [`kind`].
    pub fn of_kind(color: Color, kind: i32) -> Self {
        let dark = |f| color * Color::new(f, f, f);
        match kind {
            kind::SHINING => Self::shining(color),
            kind::IN_SHADOW => Self::constant(color, 0.0),
            kind::HALF_LIGHTED => Self::constant(color, 0.5),
            kind::FULL_LIGHTED => Self::constant(color, 1.0),
            kind::INSIDE => Self::constant(color, 0.2),
            kind::IN_SHADOW_75 => Self::constant(dark(0.75), 0.0),
            kind::INSIDE_75 => Self::constant(dark(0.75), 0.2),
            kind::IN_SHADOW_50 => Self::constant(dark(0.5), 0.0),
            kind::INSIDE_50 => Self::constant(dark(0.5), 0.2),
            _ => Self::normal(color),
        }
    }

    /// `IsEqual`: small differences do not count.
    pub fn is_like(&self, other: &Self) -> bool {
        let differs = |a: f32, b: f32| f64::from((a - b).abs()) > 0.001;
        let pairs = [
            (self.ambient, other.ambient),
            (self.diffuse, other.diffuse),
            (self.forced_diffuse, other.forced_diffuse),
            (self.emissive, other.emissive),
            (self.specular, other.specular),
        ];
        self.flags == other.flags
            && pairs.iter().all(|(a, b)| {
                !(differs(a.r, b.r) || differs(a.g, b.g) || differs(a.b, b.b) || differs(a.a, b.a))
            })
    }

    /// `SetMaterial`: how it looks in light of these diffuse and ambient colours. The first result
    /// counts as far as it faces the light, the second one always.
    pub fn reflect(&self, diffuse: Color, ambient: Color) -> (Color, Color) {
        (diffuse * self.diffuse, ambient * self.ambient + diffuse * self.forced_diffuse)
    }

    /// The part of it that lamps light, if `factor` is how dark it is.
    pub(super) fn dimmed(&self, factor: f32) -> Self {
        Self {
            ambient: self.ambient * factor,
            diffuse: self.diffuse * factor,
            forced_diffuse: self.forced_diffuse * factor,
            ..*self
        }
    }
}

/// The properties of a `TexMaterial`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextureMaterial {
    pub emissive: Color,
    pub ambient: Color,
    pub diffuse: Color,
    pub forced_diffuse: Color,
    pub specular: Color,
    pub specular_power: f32,
}

impl TextureMaterial {
    /// `Combine`: with a material that already takes the brightness of the `eye` into account.
    pub fn combine(&self, other: &Material, eye: Color) -> Material {
        Material {
            ambient: other.ambient * self.ambient,
            diffuse: other.diffuse * self.diffuse,
            forced_diffuse: other.forced_diffuse * self.forced_diffuse,
            specular: other.specular + self.specular * eye,
            // DIVERGENCE: a number that is not an int is undefined in C++. Here it is the nearest
            // one, or 0 for NaN.
            specular_power: (other.specular_power as f32 + self.specular_power) as i32,
            emissive: other.emissive + self.emissive * eye,
            flags: other.flags,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLOR: Color = Color { r: 1.0, g: 0.5, b: 0.25, a: 0.75 };

    #[test]
    fn kinds() {
        assert_eq!(Material::of_kind(COLOR, 0), Material::normal(COLOR));
        assert_eq!(Material::of_kind(COLOR, kind::SHINING).emissive, COLOR);
        let half = Material::of_kind(COLOR, kind::HALF_LIGHTED);
        assert_eq!((half.forced_diffuse, half.diffuse.a), (COLOR * 0.25, 0.75));
        assert_eq!(Material::of_kind(COLOR, kind::IN_SHADOW_50).ambient.r, 0.5);
    }

    #[test]
    fn comparison() {
        let material = Material::normal(COLOR);
        assert!(material.is_like(&Material::normal(COLOR * 1.0005)));
        assert!(!material.is_like(&Material::normal(COLOR * 1.01)));
        assert!(!material.is_like(&Material { flags: 1, ..material }));
    }

    #[test]
    fn combination() {
        let texture = TextureMaterial {
            emissive: COLOR,
            ambient: Color::WHITE,
            diffuse: Color::BLACK,
            forced_diffuse: Color::WHITE,
            specular: Color::WHITE,
            specular_power: 2.9,
        };
        let both = texture.combine(&Material::normal(COLOR), Color::new(0.5, 0.5, 0.5));
        assert_eq!((both.ambient, both.diffuse), (COLOR, Color::BLACK.with_alpha(0.75)));
        assert_eq!((both.emissive.r, both.specular_power), (0.5, 2));
    }
}
