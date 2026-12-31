//! Sizes of textures in memory: `engine/Poseidon/Graphics/Core/MipmapLayout.hpp`.
//!
//! Only compared so far: the game keeps the inline C++, and the OpenGL backend will use this (G5).
//! `PacRGB565` is missing: `Format` does not have it, because no file does. Needed with G4.

use poseidon_formats::paa::Format;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// Bytes of a row, of pixels or of blocks of 4 by 4 pixels.
    pub tight_pitch: i32,
    pub row_count: i32,
    pub data_size: i32,
}

/// `ComputeLayout`, of one level of a texture. Formats without blocks count as 2 bytes per pixel,
/// even `P8`, which has 1.
pub fn compute_layout(format: Format, width: i32, height: i32) -> Layout {
    // DIVERGENCE: sizes that do not fit are undefined in C++. They wrap.
    let blocks = |size: i32| size.wrapping_add(3) / 4;
    let in_blocks =
        |bytes: i32| (blocks(width).wrapping_mul(bytes).max(bytes), blocks(height).max(1));
    let (tight_pitch, row_count) = match format {
        Format::Dxt1 => in_blocks(8),
        Format::Dxt2 | Format::Dxt3 | Format::Dxt4 | Format::Dxt5 => in_blocks(16),
        Format::Argb8888 => (width.wrapping_mul(4), height),
        _ => (width.wrapping_mul(2), height),
    };
    Layout { tight_pitch, row_count, data_size: tight_pitch.wrapping_mul(row_count) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        let size = |format, width, height| {
            let layout = compute_layout(format, width, height);
            (layout.tight_pitch, layout.row_count, layout.data_size)
        };
        assert_eq!(size(Format::Dxt1, 1024, 1024), (2048, 256, 512 * 1024));
        assert_eq!(size(Format::Dxt1, 1, 1), (8, 1, 8));
        assert_eq!(size(Format::Dxt5, 2, 8), (16, 2, 32));
        assert_eq!(size(Format::Argb8888, 64, 32), (256, 32, 8192));
        assert_eq!(size(Format::Argb1555, 32, 16), (64, 16, 1024));
    }
}
