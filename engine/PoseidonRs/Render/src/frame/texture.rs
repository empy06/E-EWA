use std::error::Error;
use std::fmt;

use crate::pass::byte_enum;

byte_enum! {
    PixelFormat {
        Rgba8,
        Rgb8,
        Bgra8,
        R8,
        /// Without transparency; `Dxt1a` has it.
        Dxt1,
        Dxt1a,
        Dxt3,
        Dxt5,
    }
}

impl PixelFormat {
    /// The side of the square of pixels that is stored together.
    pub const fn block_width(self) -> i32 {
        match self {
            Self::Dxt1 | Self::Dxt1a | Self::Dxt3 | Self::Dxt5 => 4,
            Self::Rgba8 | Self::Rgb8 | Self::Bgra8 | Self::R8 => 1,
        }
    }

    /// Of a pixel, or a block of them.
    pub const fn bytes_per_element(self) -> i32 {
        match self {
            Self::Rgba8 | Self::Bgra8 => 4,
            Self::Rgb8 => 3,
            Self::R8 => 1,
            Self::Dxt1 | Self::Dxt1a => 8,
            Self::Dxt3 | Self::Dxt5 => 16,
        }
    }

    pub const fn has_alpha(self) -> bool {
        !matches!(self, Self::Rgb8 | Self::R8 | Self::Dxt1)
    }

    pub const fn is_compressed(self) -> bool {
        self.block_width() > 1
    }

    /// Bytes from one row, of pixels or blocks, to the next.
    pub const fn row_stride(self, width: i32) -> i32 {
        if width <= 0 {
            return 0;
        }
        // DIVERGENCE: undefined in C++ if it does not fit. This wraps.
        let blocks = width.wrapping_add(self.block_width() - 1) / self.block_width();
        blocks.wrapping_mul(self.bytes_per_element())
    }
}

/// The width or height of a smaller version of a texture. Level 0 is the texture itself.
pub const fn mip_dim(base: i32, level: i32) -> i32 {
    let size = match level {
        31.. => 0,
        1..=30 => base >> level,
        _ => base,
    };
    if size < 1 {
        1
    } else {
        size
    }
}

/// The number of versions down to a single pixel.
pub fn max_mip_count(width: i32, height: i32) -> i32 {
    width.max(height).max(1).ilog2() as i32 + 1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureDesc {
    pub width: i32,
    pub height: i32,
    pub mip_count: i32,
    pub format: PixelFormat,
    pub source_has_alpha: bool,
}

impl Default for TextureDesc {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            mip_count: 1,
            format: PixelFormat::Rgba8,
            source_has_alpha: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureDescError {
    Width,
    Height,
    NoMips,
    TooManyMips,
    WidthNotInBlocks,
    HeightNotInBlocks,
    LosesAlpha,
}

impl fmt::Display for TextureDescError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Width => "width must be > 0",
            Self::Height => "height must be > 0",
            Self::NoMips => "mipCount must be >= 1",
            Self::TooManyMips => "mipCount exceeds max for base dimensions",
            Self::WidthNotInBlocks => "compressed format: width not block-aligned",
            Self::HeightNotInBlocks => "compressed format: height not block-aligned",
            Self::LosesAlpha => "format drops source alpha (B-014 class)",
        })
    }
}

impl Error for TextureDescError {}

impl TextureDesc {
    /// `ValidateTextureDesc`.
    pub fn validate(&self) -> Result<(), TextureDescError> {
        let block = self.format.block_width();
        if self.width <= 0 {
            Err(TextureDescError::Width)
        } else if self.height <= 0 {
            Err(TextureDescError::Height)
        } else if self.mip_count < 1 {
            Err(TextureDescError::NoMips)
        } else if self.mip_count > max_mip_count(self.width, self.height) {
            Err(TextureDescError::TooManyMips)
        } else if self.width % block != 0 {
            Err(TextureDescError::WidthNotInBlocks)
        } else if self.height % block != 0 {
            Err(TextureDescError::HeightNotInBlocks)
        } else if self.source_has_alpha && !self.format.has_alpha() {
            Err(TextureDescError::LosesAlpha)
        } else {
            Ok(())
        }
    }
}
