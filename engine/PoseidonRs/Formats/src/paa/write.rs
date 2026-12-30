//! `PAAEncoder::WritePAA`.

use poseidon_core::{lzss, OutStream};

use super::{compress, mipmap, Format, Image};

/// The engine expects at most this many mipmaps.
const MAX_MIPMAPS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodeError {
    /// The picture is empty, or its pixel buffer does not fit its size.
    Image,
    /// Only DXT1, DXT3, DXT5, ARGB8888, ARGB4444, ARGB1555 and AI88 can be written.
    Format,
}

impl std::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Image => "picture is empty or its pixel buffer has the wrong size",
            Self::Format => "pixel format cannot be written to a texture file",
        })
    }
}

impl std::error::Error for EncodeError {}

/// Make a texture file without tags, with mipmaps. When the caller has no preference the
/// engine uses DXT5.
pub fn encode(image: &Image, format: Format) -> Result<Vec<u8>, EncodeError> {
    let encode_level: fn(&Image) -> Vec<u8> = match format {
        Format::Dxt1 => |i| compress::compress_dxt1(&i.rgba, i.width, i.height),
        Format::Dxt3 => |i| compress::compress_dxt3(&i.rgba, i.width, i.height),
        Format::Dxt5 => |i| compress::compress_dxt5(&i.rgba, i.width, i.height),
        Format::Argb8888 => |i| convert(i, |[r, g, b, a]| [b, g, r, a]),
        Format::Argb4444 => {
            |i| pack(&convert(i, |[r, g, b, a]| [g & 0xf0 | b >> 4, a & 0xf0 | r >> 4]))
        }
        Format::Argb1555 => |i| pack(&convert(i, to_argb1555)),
        Format::Ai88 => |i| pack(&convert(i, to_ai88)),
        Format::P8 | Format::Dxt2 | Format::Dxt4 => return Err(EncodeError::Format),
    };
    let magic = format.magic().ok_or(EncodeError::Format)?;
    let size = image.width.checked_mul(image.height).and_then(|n| n.checked_mul(4));
    if image.rgba.is_empty() || size != Some(image.rgba.len()) {
        return Err(EncodeError::Image);
    }

    let mut out = magic.to_le_bytes().to_vec();
    out.extend([0; 2]); // no palette
    for level in mipmap::mipmaps(image.clone(), MAX_MIPMAPS) {
        let data = encode_level(&level);
        // Sizes that do not fit are cut off.
        out.extend((level.width as u16).to_le_bytes());
        out.extend((level.height as u16).to_le_bytes());
        out.extend(&(data.len() as u32).to_le_bytes()[..3]);
        out.extend(data);
    }
    out.extend([0; 4]);
    Ok(out)
}

/// The counterpart of `decode_lzw`: LZSS, but with a checksum of signed bytes. `data` is not
/// empty.
fn pack(data: &[u8]) -> Vec<u8> {
    let mut out = OutStream::new();
    lzss::encode(&mut out, data);
    let mut packed = out.into_bytes();
    packed.truncate(packed.len() - 4);
    let sum = data.iter().fold(0i32, |sum, &byte| sum.wrapping_add(i32::from(byte as i8)));
    packed.extend(sum.to_le_bytes());
    packed
}

fn convert<const N: usize>(image: &Image, pixel: fn([u8; 4]) -> [u8; N]) -> Vec<u8> {
    image.rgba.chunks_exact(4).flat_map(|p| pixel([p[0], p[1], p[2], p[3]])).collect()
}

fn to_argb1555([r, g, b, a]: [u8; 4]) -> [u8; 2] {
    let [r, g, b, a] = [r >> 3, g >> 3, b >> 3, a >> 7].map(u16::from);
    (a << 15 | r << 10 | g << 5 | b).to_le_bytes()
}

fn to_ai88([r, g, b, a]: [u8; 4]) -> [u8; 2] {
    let luma = u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29;
    [(luma >> 8) as u8, a]
}
