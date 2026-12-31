//! Colours as four numbers and as 32 bits: `engine/Poseidon/Graphics/Rendering/ColorsFloat.hpp`.
//! So far only what clipping needs.

use std::ops::{Add, Mul};

use crate::number::round;

/// `ColorP`. 1 is full intensity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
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

/// Alpha, red, green and blue, from the highest byte to the lowest.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackedColor(pub u32);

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
    }
}
