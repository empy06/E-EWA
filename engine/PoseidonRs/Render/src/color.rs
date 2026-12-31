//! Colours as four numbers and as 32 bits: `engine/Poseidon/Graphics/Rendering/ColorsFloat.hpp`,
//! `Colors.cpp` and `ColorsP.cpp`. `ColorsK.hpp` is for SSE, which no build uses.

use std::ops::{Add, AddAssign, Mul, Sub};

use poseidon_core::math::{at_most, saturate};

use crate::number::round;

/// `ColorP`. 1 is full intensity.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0);
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0);

    /// Opaque.
    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// How bright it looks.
    pub fn brightness(self) -> f32 {
        self.r * 0.299 + self.g * 0.587 + self.b * 0.114
    }

    /// `Saturate`: limits only alpha from below.
    pub fn at_most_white(self) -> Self {
        Self {
            r: at_most(self.r, 1.0),
            g: at_most(self.g, 1.0),
            b: at_most(self.b, 1.0),
            a: saturate(self.a, 0.0, 1.0),
        }
    }

    /// `SaturateMinMax`.
    pub fn saturated(self) -> Self {
        let Self { r, g, b, a } = self;
        let [r, g, b, a] = [r, g, b, a].map(|channel| saturate(channel, 0.0, 1.0));
        Self { r, g, b, a }
    }

    /// From this one at 0 to another one at 1.
    pub(crate) fn toward(self, other: Self, part: f32) -> Self {
        self + (other - self) * part
    }
}

impl Mul<f32> for Color {
    type Output = Self;

    fn mul(self, factor: f32) -> Self {
        Self { r: self.r * factor, g: self.g * factor, b: self.b * factor, a: self.a * factor }
    }
}

impl Add for Color {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self { r: self.r + other.r, g: self.g + other.g, b: self.b + other.b, a: self.a + other.a }
    }
}

impl AddAssign for Color {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sub for Color {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self { r: self.r - other.r, g: self.g - other.g, b: self.b - other.b, a: self.a - other.a }
    }
}

/// Channel by channel.
impl Mul for Color {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self { r: self.r * other.r, g: self.g * other.g, b: self.b * other.b, a: self.a * other.a }
    }
}

/// Alpha, red, green and blue, from the highest byte to the lowest.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackedColor(pub u32);

impl PackedColor {
    pub const BLACK: Self = Self(0xff00_0000);

    /// `SetA8`, and `PackedColorRGB` of a packed colour. Only the low 8 bits of `alpha` count.
    pub const fn with_alpha(self, alpha: i32) -> Self {
        Self(self.0 & 0xff_ffff | (alpha as u32) << 24)
    }

    /// `PackedColorRGB`.
    pub fn from_rgb(color: Color, alpha: i32) -> Self {
        Self::from(color).with_alpha(alpha)
    }

    /// `PackedColor255`: the same for a colour that has already been multiplied by 255.
    pub fn from_rgb_255(color: Color, alpha: i32) -> Self {
        let [r, g, b] = [color.r, color.g, color.b].map(|c| round(c).clamp(0, 255) as u8);
        Self(u32::from_be_bytes([0, r, g, b])).with_alpha(alpha)
    }
}

impl From<PackedColor> for Color {
    fn from(color: PackedColor) -> Self {
        let [a, r, g, b] = color.0.to_be_bytes().map(|channel| f32::from(channel) * (1.0 / 255.0));
        Self { r, g, b, a }
    }
}

impl From<Color> for PackedColor {
    /// What is below 0 or above 1 is cut off.
    fn from(color: Color) -> Self {
        let channels = [color.a, color.r, color.g, color.b];
        Self(u32::from_be_bytes(channels.map(|channel| round(channel * 255.0).clamp(0, 255) as u8)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversion() {
        for value in 0..=255 {
            let color = PackedColor(value * 0x0101_0101);
            assert_eq!(PackedColor::from(Color::from(color)), color);
        }
        let color = Color { r: 2.0, g: -1.0, b: f32::NAN, a: 0.5 };
        assert_eq!(PackedColor::from(color), PackedColor(0x80ff_0000));
        assert_eq!(PackedColor::from_rgb(color, 0x1ff), PackedColor(0xffff_0000));
        assert_eq!(PackedColor::from_rgb_255(color * 9.0, 1), PackedColor(0x0112_0000));
    }

    #[test]
    fn limits() {
        let color = Color { r: 2.0, g: -1.0, b: 0.5, a: -1.0 };
        assert_eq!(color.at_most_white(), Color { r: 1.0, g: -1.0, b: 0.5, a: 0.0 });
        assert_eq!(color.saturated(), Color { r: 1.0, g: 0.0, b: 0.5, a: 0.0 });
        assert!((Color::WHITE.brightness() - 1.0).abs() < 1e-6);
        assert_eq!(Color::BLACK.toward(Color::WHITE, 0.5), Color::new(0.5, 0.5, 0.5));
    }
}
