//! PAA and PAC textures: `PAADecoder.cpp`, `PAAEncoder.cpp` and `DXTCompressor.cpp` in
//! `engine/Poseidon/Graphics/Textures`, the parts of `PacPalette` and `PacLevelMem`
//! (`Graphics/Rendering/Font/Pactext.cpp`) they use, and the one `stb_image_resize2` code path
//! the encoder uses for mipmaps.
//!
//! A file is `[magic] tag* palette mipmap* terminator`. A file without a known magic is
//! ARGB4444 if it is a `.paa` and palettised if it is a `.pac`. A mipmap is width, height, a
//! 24-bit size and the pixels: DXT blocks, raw ARGB8888, or LZSS or run-length packed data.
//!
//! Not ported here: opening files, which is left to the caller, and `Image`, which converts
//! other source formats to RGBA before encoding.

mod alpha;
mod compress;
mod decode;
mod dxt;
mod info;
mod mipmap;
mod write;

pub use alpha::{classify_alpha, classify_texture_alpha, AlphaKind, AlphaStats, ALPHA_THRESHOLD};
pub use compress::{compress_dxt1, compress_dxt3, compress_dxt5, compressed_size};
pub use decode::{decode, decode_mip, DecodeError};
pub use info::{read_info, Info};
pub use write::{encode, EncodeError};

/// How a file stores its pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// 8-bit palette index. Has no magic: it is what a `.pac` without one contains.
    P8,
    Ai88,
    Argb1555,
    Argb4444,
    Argb8888,
    Dxt1,
    Dxt2,
    Dxt3,
    Dxt4,
    Dxt5,
}

impl Format {
    pub const fn from_magic(magic: u16) -> Option<Self> {
        Some(match magic {
            0x8080 => Self::Ai88,
            0x1555 => Self::Argb1555,
            0x4444 => Self::Argb4444,
            0x8888 => Self::Argb8888,
            0xff01 => Self::Dxt1,
            0xff02 => Self::Dxt2,
            0xff03 => Self::Dxt3,
            0xff04 => Self::Dxt4,
            0xff05 => Self::Dxt5,
            _ => return None,
        })
    }

    /// The first two bytes of a file in this format.
    pub const fn magic(self) -> Option<u16> {
        Some(match self {
            Self::P8 => return None,
            Self::Ai88 => 0x8080,
            Self::Argb1555 => 0x1555,
            Self::Argb4444 => 0x4444,
            Self::Argb8888 => 0x8888,
            Self::Dxt1 => 0xff01,
            Self::Dxt2 => 0xff02,
            Self::Dxt3 => 0xff03,
            Self::Dxt4 => 0xff04,
            Self::Dxt5 => 0xff05,
        })
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::P8 => "P8",
            Self::Ai88 => "AI88",
            Self::Argb1555 => "ARGB1555",
            Self::Argb4444 => "ARGB4444",
            Self::Argb8888 => "ARGB8888",
            Self::Dxt1 => "DXT1",
            Self::Dxt2 => "DXT2",
            Self::Dxt3 => "DXT3",
            Self::Dxt4 => "DXT4",
            Self::Dxt5 => "DXT5",
        }
    }
}

/// An RGBA8888 picture, rows top to bottom without padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Whether the engine treats a file of this name as PAA rather than PAC.
///
/// The text after the last dot must be `paa`, in any case, even if that dot is in a folder name.
pub fn is_paa_name(name: &[u8]) -> bool {
    let dot = name.iter().rposition(|&b| b == b'.');
    dot.is_some_and(|dot| name[dot + 1..].eq_ignore_ascii_case(b"paa"))
}

#[cfg(test)]
mod tests;
