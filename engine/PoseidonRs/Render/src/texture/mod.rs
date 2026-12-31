//! Loading of textures: `PacPalette`, `PacLevelMem`, `TextureSourcePac` and the choice of a loader
//! in `engine/Poseidon/Graphics/Rendering/Font/Pactext.cpp`; and in `Graphics/Textures`, names and
//! surfaces from `TextureBank.cpp`, `LooseTextures.cpp`, and what `JpgImport.cpp` does with a
//! decoded picture.
//!
//! `poseidon_formats::paa` reads the same files. What it does not have is what only the renderer
//! needs: average colour, flags and offsets of a file, pixels in the format and with the row length
//! of the graphics card, also those of a damaged level, and pixels read back from there.
//!
//! Left in C++: the file server, and the objects that textures hold. `PacPalette::Load` and
//! `PacLevelMem::Init` also stay compiled there, for the comparison program. Nothing calls
//! `PacPalette::Skip` and `LoadPacP8`, so they are not here. `SystemHeap` manages memory of C++.
//! `stb_image` decodes and shrinks pictures. `Texture`, `AnimatedTexture` and the bank count
//! references to each other. `TexturePreload` asks the bank for textures by their names, and
//! `LoadAnimated` looks for files.

mod header;
mod load;
mod name;
mod picture;
mod pixel;

pub use header::{read_header, Header, Level};
pub use load::{load, LoadError, Palette, Target};
pub use name::{animated_name, animated_number, find_surface, loose_paths};
pub use picture::{picture_average, picture_level_count, picture_to_texture};
pub use pixel::{interpolate, pixel, pixel_at};

use poseidon_core::text;
use poseidon_formats::paa::Format;

/// `PacFormat`: formats of files and of textures in memory.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureFormat {
    P8,
    Ai88,
    /// The one format that no file has.
    Rgb565,
    Argb1555,
    Argb4444,
    Argb8888,
    Dxt1,
    Dxt2,
    Dxt3,
    Dxt4,
    Dxt5,
}

impl TextureFormat {
    pub const VALUES: [Self; 11] = [
        Self::P8,
        Self::Ai88,
        Self::Rgb565,
        Self::Argb1555,
        Self::Argb4444,
        Self::Argb8888,
        Self::Dxt1,
        Self::Dxt2,
        Self::Dxt3,
        Self::Dxt4,
        Self::Dxt5,
    ];

    pub const fn is_dxt(self) -> bool {
        matches!(self, Self::Dxt1 | Self::Dxt2 | Self::Dxt3 | Self::Dxt4 | Self::Dxt5)
    }

    /// Whether `pixel` can read it.
    pub const fn has_pixels(self) -> bool {
        matches!(self, Self::Ai88 | Self::Rgb565 | Self::Argb1555 | Self::Argb4444 | Self::Dxt1)
    }

    /// Whether `interpolate` can mix it.
    pub const fn can_mix(self) -> bool {
        matches!(self, Self::Rgb565 | Self::Argb1555)
    }

    /// `PacLevelMem::SetDestFormat`: bytes from one row to the next, a multiple of `align`, which
    /// is a power of two. `Err` is what C++ reports as "Texture format".
    ///
    /// C++ lacks a `break` after DXT3 and DXT4, so they get a row length and are reported as well.
    /// DXT5 keeps the row length that was there before. Kept as it is.
    pub fn pitch(self, width: i16, align: i32, before: i16) -> (i16, Result<(), ()>) {
        // Cut to 16 bits, as in C++.
        let aligned = |bytes: i32| {
            let end = (i32::from(width) * bytes).wrapping_add(align).wrapping_sub(1);
            (end & !align.wrapping_sub(1)) as i16
        };
        match self {
            Self::P8 => (aligned(1), Ok(())),
            Self::Ai88 | Self::Rgb565 | Self::Argb1555 | Self::Argb4444 => (aligned(2), Ok(())),
            Self::Argb8888 => (aligned(4), Ok(())),
            Self::Dxt1 | Self::Dxt2 => (width / 2, Ok(())),
            Self::Dxt3 | Self::Dxt4 => (width, Err(())),
            Self::Dxt5 => (before, Err(())),
        }
    }
}

impl From<Format> for TextureFormat {
    fn from(format: Format) -> Self {
        match format {
            Format::P8 => Self::P8,
            Format::Ai88 => Self::Ai88,
            Format::Argb1555 => Self::Argb1555,
            Format::Argb4444 => Self::Argb4444,
            Format::Argb8888 => Self::Argb8888,
            Format::Dxt1 => Self::Dxt1,
            Format::Dxt2 => Self::Dxt2,
            Format::Dxt3 => Self::Dxt3,
            Format::Dxt4 => Self::Dxt4,
            Format::Dxt5 => Self::Dxt5,
        }
    }
}

/// Which code loads a file.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loader {
    /// The path names no file. That is no error: an empty slot for equipment has no picture.
    NoFile,
    /// An error.
    Unknown,
    Pac,
    /// Everything that `stb_image` reads.
    Picture,
}

/// `SelectTextureSourceFactory`, by the extension.
pub fn loader(path: &[u8]) -> Loader {
    let name = match name::last_separator(path) {
        Some(separator) => &path[separator + 1..],
        None if path.get(1) == Some(&b':') => &path[2..],
        None => path,
    };
    if name.is_empty() {
        return Loader::NoFile;
    }
    let dot = name.iter().rposition(|&byte| byte == b'.').unwrap_or(name.len());
    let is_one_of = |names: &[&[u8]]| names.iter().any(|e| text::eq_ignore_case(e, &name[dot..]));
    if is_one_of(&[b".pac", b".paa"]) {
        Loader::Pac
    } else if is_one_of(&[b".jpg", b".jpeg", b".png", b".tga", b".bmp"]) {
        Loader::Picture
    } else {
        Loader::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_lengths() {
        let pitch = |format: TextureFormat, width| format.pitch(width, 8, 7);
        assert_eq!(pitch(TextureFormat::P8, 9), (16, Ok(())));
        assert_eq!(pitch(TextureFormat::Rgb565, 9), (24, Ok(())));
        assert_eq!(pitch(TextureFormat::Argb8888, 4), (16, Ok(())));
        assert_eq!(pitch(TextureFormat::Dxt1, 64), (32, Ok(())));
        assert_eq!(pitch(TextureFormat::Dxt3, 64), (64, Err(())));
        assert_eq!(pitch(TextureFormat::Dxt5, 64), (7, Err(())));
        assert_eq!(pitch(TextureFormat::Argb8888, 8192), (i16::MIN, Ok(())));
    }

    #[test]
    fn numbers_are_those_of_cpp() {
        for (i, format) in TextureFormat::VALUES.into_iter().enumerate() {
            assert_eq!(format as usize, i);
        }
    }

    #[test]
    fn supported_formats() {
        for format in TextureFormat::VALUES {
            assert_eq!(format.has_pixels(), pixel_at(format, &[], 1, 0, 0).is_some());
            assert_eq!(format.can_mix(), interpolate(format, &mut [], &[], 1, 2, 0.0));
        }
    }

    #[test]
    fn loaders() {
        let cases: [(&[u8], Loader); 10] = [
            (b"", Loader::NoFile),
            (b"dtaext\\equip\\", Loader::NoFile),
            (b"c:", Loader::NoFile),
            (b"a.PAA", Loader::Pac),
            (b"x/y\\a.b.pac", Loader::Pac),
            (b"a.jpeg", Loader::Picture),
            (b"a.pac/b", Loader::Unknown),
            (b"a.pac.", Loader::Unknown),
            (b"paa", Loader::Unknown),
            (b"c:.tga", Loader::Picture),
        ];
        for (path, expected) in cases {
            assert_eq!(loader(path), expected, "{path:?}");
        }
    }
}
