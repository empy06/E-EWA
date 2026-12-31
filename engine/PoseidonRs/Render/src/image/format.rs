use poseidon_core::text;

/// How the pixels of an `Image` are stored. The numbers are those of C++.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PixelFormat {
    #[default]
    Unknown,
    /// 8-bit palette index.
    P8,
    /// Alpha and grey.
    Ai88,
    Rgb565,
    Argb1555,
    Argb4444,
    Argb8888,
    /// The format everything is converted to and from.
    Rgba8888,
    Dxt1,
    Dxt3,
    Dxt5,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FormatInfo {
    pub format: PixelFormat,
    pub name: &'static [u8],
    pub bits_per_pixel: u8,
    pub is_compressed: bool,
    pub has_alpha: bool,
    /// The first two bytes of a PAA file, or 0.
    pub paa_magic: u16,
}

const fn info(
    format: PixelFormat,
    name: &'static [u8],
    bits_per_pixel: u8,
    is_compressed: bool,
    has_alpha: bool,
    paa_magic: u16,
) -> FormatInfo {
    FormatInfo { format, name, bits_per_pixel, is_compressed, has_alpha, paa_magic }
}

const UNKNOWN: FormatInfo = info(PixelFormat::Unknown, b"Unknown", 0, false, false, 0);

const FORMATS: [FormatInfo; 10] = [
    info(PixelFormat::P8, b"P8", 8, false, false, 0),
    info(PixelFormat::Ai88, b"AI88", 16, false, true, 0x8080),
    info(PixelFormat::Rgb565, b"RGB565", 16, false, false, 0),
    info(PixelFormat::Argb1555, b"ARGB1555", 16, false, true, 0x1555),
    info(PixelFormat::Argb4444, b"ARGB4444", 16, false, true, 0x4444),
    info(PixelFormat::Argb8888, b"ARGB8888", 32, false, true, 0x8888),
    info(PixelFormat::Rgba8888, b"RGBA8888", 32, false, true, 0),
    info(PixelFormat::Dxt1, b"DXT1", 4, true, true, 0xff01),
    info(PixelFormat::Dxt3, b"DXT3", 8, true, true, 0xff03),
    info(PixelFormat::Dxt5, b"DXT5", 8, true, true, 0xff05),
];

impl PixelFormat {
    /// What is not a format counts as unknown.
    pub fn from_u8(number: u8) -> Self {
        let known = FORMATS.iter().find(|info| info.format as u8 == number);
        known.map_or(Self::Unknown, |info| info.format)
    }

    pub fn info(self) -> &'static FormatInfo {
        FORMATS.iter().find(|info| info.format == self).unwrap_or(&UNKNOWN)
    }

    /// Every format but `Unknown`.
    pub const fn all() -> &'static [FormatInfo] {
        &FORMATS
    }

    /// In any case.
    pub fn by_name(name: &[u8]) -> Option<&'static FormatInfo> {
        FORMATS.iter().find(|info| text::eq_ignore_case(info.name, name))
    }

    pub fn by_paa_magic(magic: u16) -> Option<&'static FormatInfo> {
        FORMATS.iter().find(|info| magic != 0 && info.paa_magic == magic)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue() {
        for info in PixelFormat::all() {
            assert_eq!(PixelFormat::from_u8(info.format as u8), info.format);
            assert_eq!(PixelFormat::by_name(&info.name.to_ascii_lowercase()), Some(info));
        }
        assert_eq!(PixelFormat::from_u8(11).info().name, b"Unknown");
        assert_eq!(PixelFormat::by_name(b"Unknown"), None);
        assert_eq!(PixelFormat::by_paa_magic(0), None);
        assert_eq!(PixelFormat::by_paa_magic(0xff05).unwrap().format, PixelFormat::Dxt5);
    }
}
