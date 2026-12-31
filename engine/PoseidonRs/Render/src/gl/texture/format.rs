//! Formats and sizes of textures on the graphics card.

use poseidon_formats::paa::is_paa_name;

use crate::gl::names;
use crate::texture::TextureFormat;

/// Fewest pixels of a level, across or down. OpenGL gets none of the smaller ones.
const MIN_SIDE: i16 = 4;

/// Largest side while nobody has set another one.
pub(super) const NO_LIMIT: i32 = 0x10000;

/// How OpenGL is told of a format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlFormat {
    Compressed { internal: u32 },
    Pixels { internal: u32, format: u32, kind: u32 },
}

impl GlFormat {
    pub fn internal(self) -> u32 {
        match self {
            Self::Compressed { internal } | Self::Pixels { internal, .. } => internal,
        }
    }
}

/// `InitGLPixelFormat`
pub fn gl_format(format: TextureFormat) -> GlFormat {
    use TextureFormat::*;
    let pixels = |internal, format, kind| GlFormat::Pixels { internal, format, kind };
    let compressed = |internal| GlFormat::Compressed { internal };
    match format {
        P8 => pixels(names::R8, names::RED, names::UNSIGNED_BYTE),
        Ai88 => pixels(names::RG8, names::RG, names::UNSIGNED_BYTE),
        Rgb565 => pixels(names::RGB565, names::RGB, names::UNSIGNED_SHORT_5_6_5),
        Argb1555 => pixels(names::RGB5_A1, names::BGRA, names::UNSIGNED_SHORT_1_5_5_5_REV),
        Argb4444 => pixels(names::RGBA4, names::BGRA, names::UNSIGNED_SHORT_4_4_4_4_REV),
        Argb8888 => pixels(names::RGBA8, names::BGRA, names::UNSIGNED_INT_8_8_8_8_REV),
        Dxt1 => compressed(names::COMPRESSED_RGBA_S3TC_DXT1_EXT),
        Dxt2 | Dxt3 => compressed(names::COMPRESSED_RGBA_S3TC_DXT3_EXT),
        Dxt4 | Dxt5 => compressed(names::COMPRESSED_RGBA_S3TC_DXT5_EXT),
    }
}

/// `MipmapSizeGL33`: bytes of one level. `P8` counts as two bytes per pixel.
pub fn level_size(format: TextureFormat, width: i32, height: i32) -> i32 {
    // DIVERGENCE: sizes that do not fit are undefined in C++. They wrap.
    let blocks = |bytes: i32| {
        let side = |size: i32| size.wrapping_add(3) / 4;
        side(width).wrapping_mul(side(height)).wrapping_mul(bytes)
    };
    let pixels = |bytes: i32| width.wrapping_mul(height).wrapping_mul(bytes);
    match format {
        TextureFormat::Dxt1 => blocks(8),
        _ if format.is_dxt() => blocks(16),
        TextureFormat::Argb8888 => pixels(4),
        _ => pixels(2),
    }
}

/// `SurfaceInfoGL33::CalculateSize`: bytes of a level and the `count - 1` smaller ones.
pub fn chain_size(format: TextureFormat, width: i32, height: i32, count: i32) -> i32 {
    let half = |size: i32| if size > 1 { size / 2 } else { 1 };
    let mut side = (width, height);
    let mut total = 0i32;
    for _ in 0..count {
        total = total.wrapping_add(level_size(format, side.0, side.1));
        side = (half(side.0), half(side.1));
    }
    total
}

/// `UploadFormatForTextureGL33`: blocks cannot be mixed, pixels can.
pub fn upload_format(format: TextureFormat, is_mixed: bool) -> TextureFormat {
    if is_mixed && format.is_dxt() {
        TextureFormat::Argb1555
    } else {
        format
    }
}

/// `PacLevelMem`, in which C++ keeps the levels of a texture.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    pub width: i16,
    pub height: i16,
    /// Bytes from one row to the next in the memory that the level gets read into.
    pub pitch: i16,
    /// Numbers of `PacFormat`. That of the file, and that for the graphics card.
    pub source: u8,
    pub format: u8,
    /// Where it is in the file.
    pub start: i32,
}

impl Level {
    pub(super) fn size(&self) -> (i32, i32) {
        (self.width.into(), self.height.into())
    }

    /// DIVERGENCE: a number that is no format counts as ARGB1555. No file gives one.
    pub(super) fn format(&self) -> TextureFormat {
        let format = TextureFormat::VALUES.get(usize::from(self.format)).copied();
        format.unwrap_or(TextureFormat::Argb1555)
    }

    /// `PacLevelMem::SetDestFormat`. `Err` is what C++ reports as "Texture format".
    pub(super) fn set_format(&mut self, format: TextureFormat) -> Result<(), ()> {
        self.format = format as u8;
        let (pitch, result) = format.pitch(self.width, 8, self.pitch);
        self.pitch = pitch;
        result
    }
}

/// The format on the graphics card for that of a file, from `DstFormat` and `DoLoadHeaders`. It
/// stands on what `EngineGL33` says it can do, which are constants: everything but AI88.
fn card_format(source: TextureFormat, is_transparent: bool, name: &[u8]) -> TextureFormat {
    use TextureFormat::*;
    match source {
        P8 => Argb1555,
        Ai88 => Argb8888,
        // More green instead of alpha that nobody needs.
        Argb1555 if !is_transparent && !is_paa_name(name) => Rgb565,
        _ => source,
    }
}

/// What `DoLoadHeaders` finds out about the levels of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Choice {
    /// How many can be used.
    pub count: i32,
    /// The first one that is not too large.
    pub largest: i32,
    /// How often C++ reports "Texture format".
    pub errors: u32,
}

/// `max_size` is the longest side that is wanted.
pub(super) fn choose_levels(
    levels: &mut [Level],
    source: TextureFormat,
    is_transparent: bool,
    name: &[u8],
    max_size: i32,
) -> Choice {
    let format = card_format(source, is_transparent, name);
    // More than there can be: `MAX_MIPMAPS`.
    let mut choice = Choice { count: 0, largest: 7, errors: 0 };
    for level in levels {
        choice.errors += u32::from(level.set_format(format).is_err());
        let (width, height) = level.size();
        if width <= max_size && height <= max_size {
            choice.largest = choice.largest.min(choice.count);
        }
        // Too small, but it can still be the first one that is not too large.
        if level.width < MIN_SIDE || level.height < MIN_SIDE {
            break;
        }
        choice.count += 1;
    }
    choice
}

/// The longest side of a texture for which nobody has set one. `for_objects` is from the settings.
///
/// Animated textures have a setting of their own, which nothing uses: C++ asks whether the texture
/// has alpha before the file is open, and takes it for one that has none. Kept as it is.
pub(super) fn default_max_size(name: &[u8], for_objects: i32) -> i32 {
    // `CmpStartStr` takes both kinds of slashes for the same.
    let is_in = |folder: &[u8]| {
        name.len() > folder.len()
            && name[..folder.len()].eq_ignore_ascii_case(folder)
            && matches!(name[folder.len()], b'\\' | b'/')
    };
    if is_in(b"fonts") {
        1024
    } else if is_in(b"merged") {
        2048
    } else {
        for_objects
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TextureFormat::*;

    fn level(width: i16, height: i16) -> Level {
        Level { width, height, pitch: 0, source: 0, format: 0, start: 0 }
    }

    #[test]
    fn sizes() {
        assert_eq!(level_size(Dxt1, 5, 5), 32);
        assert_eq!(level_size(Dxt4, 16, 8), 128);
        assert_eq!(level_size(Argb8888, 3, 2), 24);
        assert_eq!(level_size(P8, 3, 2), 12);
        assert_eq!(chain_size(Argb1555, 4, 1, 3), 8 + 4 + 2);
        assert_eq!(chain_size(Argb1555, 4, 1, -1), 0);
    }

    #[test]
    fn formats() {
        assert_eq!(upload_format(Dxt3, true), Argb1555);
        assert_eq!(upload_format(Dxt3, false), Dxt3);
        assert_eq!(upload_format(Argb4444, true), Argb4444);
        assert_eq!(gl_format(Dxt2), gl_format(Dxt3));
        assert_eq!(gl_format(Rgb565).internal(), names::RGB565);
        assert_eq!(card_format(P8, false, b"a.pac"), Argb1555);
        assert_eq!(card_format(Ai88, true, b"a.paa"), Argb8888);
        assert_eq!(card_format(Argb1555, false, b"a.jpg"), Rgb565);
        assert_eq!(card_format(Argb1555, true, b"a.jpg"), Argb1555);
        assert_eq!(card_format(Argb1555, false, b"a.PAA"), Argb1555);
    }

    #[test]
    fn levels() {
        let mut levels = [level(64, 16), level(32, 8), level(16, 4), level(8, 2), level(4, 1)];
        let choice = choose_levels(&mut levels, Argb4444, false, b"a.paa", 32);
        assert_eq!(choice, Choice { count: 3, largest: 1, errors: 0 });
        assert_eq!((levels[3].pitch, levels[3].format), (16, Argb4444 as u8));
        assert_eq!(levels[4], level(4, 1));
        let choice = choose_levels(&mut levels, Dxt5, false, b"a.paa", 8);
        assert_eq!(choice, Choice { count: 3, largest: 3, errors: 4 });
        let choice = choose_levels(&mut levels[..2], Dxt1, false, b"a.paa", 1);
        assert_eq!(choice, Choice { count: 2, largest: 7, errors: 0 });
    }

    #[test]
    fn longest_side() {
        assert_eq!(default_max_size(b"Fonts/a.paa", 4096), 1024);
        assert_eq!(default_max_size(b"merged\\a.paa", 4096), 2048);
        assert_eq!(default_max_size(b"fonts", 4096), 4096);
        assert_eq!(default_max_size(b"x\\fonts\\a.01.paa", 512), 512);
    }
}
