use poseidon_formats::paa::{decode_mip, read_info, Format};

use super::{data_size, PixelFormat};

const MAGIC: u32 = u32::from_le_bytes(*b"DDS ");
const HEADER_SIZE: usize = 124;
const PIXEL_FORMAT_SIZE: u32 = 32;

/// Which fields of the header count.
const HAS_CAPS: u32 = 0x1;
const HAS_HEIGHT: u32 = 0x2;
const HAS_WIDTH: u32 = 0x4;
const HAS_PITCH: u32 = 0x8;
const HAS_PIXEL_FORMAT: u32 = 0x1000;
const HAS_LEVEL_COUNT: u32 = 0x2_0000;
const HAS_SIZE: u32 = 0x8_0000;

const HAS_ALPHA: u32 = 0x1;
const HAS_FOUR_CC: u32 = 0x4;
const IS_RGB: u32 = 0x40;

const CAPS_COMPLEX: u32 = 0x8;
const CAPS_TEXTURE: u32 = 0x1000;
const CAPS_LEVELS: u32 = 0x40_0000;

const FOUR_CC: [(PixelFormat, u32); 3] = [
    (PixelFormat::Dxt1, u32::from_le_bytes(*b"DXT1")),
    (PixelFormat::Dxt3, u32::from_le_bytes(*b"DXT3")),
    (PixelFormat::Dxt5, u32::from_le_bytes(*b"DXT5")),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Level {
    pub width: i32,
    pub height: i32,
    pub data: Vec<u8>,
}

/// A `DDSFile`: a picture with its smaller versions, the largest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dds {
    pub format: PixelFormat,
    pub width: i32,
    pub height: i32,
    pub levels: Vec<Level>,
}

impl Dds {
    pub fn is_valid(&self) -> bool {
        self.width > 0 && self.height > 0 && !self.levels.is_empty()
    }
}

/// `ReadDDSBuffer`: DXT1, DXT3, DXT5 and 32 bits per pixel, which are taken for RGBA whatever the
/// file says about their order. Something else gives a picture that is not valid.
pub fn read_dds(data: &[u8]) -> Dds {
    if data.len() < 4 + HEADER_SIZE {
        return Dds::default();
    }
    let (header, mut rest) = data.split_at(4 + HEADER_SIZE);
    let number = |at: usize| {
        let bytes = &header[4 * at..][..4];
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    };
    let [magic, size, flags, height, width] = [0, 1, 2, 3, 4].map(number);
    if magic != MAGIC || size != HEADER_SIZE as u32 {
        return Dds::default();
    }
    let level_count = if flags & HAS_LEVEL_COUNT != 0 { number(7).max(1) as i32 } else { 1 };
    let [pixel_flags, four_cc, bits] = [20, 21, 22].map(number);
    let format = if pixel_flags & HAS_FOUR_CC != 0 {
        FOUR_CC.iter().find(|(_, code)| *code == four_cc).map(|&(format, _)| format)
    } else {
        (pixel_flags & IS_RGB != 0 && bits == 32).then_some(PixelFormat::Rgba8888)
    };

    let (mut width, mut height) = (width as i32, height as i32);
    let mut dds = Dds { format: PixelFormat::Unknown, width, height, levels: Vec::new() };
    let Some(format) = format else { return dds };
    for _ in 0..level_count {
        if width < 1 || height < 1 {
            break;
        }
        // DIVERGENCE: C++ computes where a level ends before it compares, which is undefined for
        // the largest sizes. Here they are levels that are not there.
        let size = data_size(width, height, format);
        if size > rest.len() {
            break;
        }
        dds.levels.push(Level { width, height, data: rest[..size].to_vec() });
        rest = &rest[size..];
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
    }
    if dds.levels.is_empty() {
        return Dds::default();
    }
    dds.format = format;
    dds
}

/// `WriteDDSBuffer`. The header calls everything but DXT1, DXT3 and DXT5 RGBA8888. `None` if the
/// picture is not valid.
pub fn write_dds(dds: &Dds) -> Option<Vec<u8>> {
    if !dds.is_valid() {
        return None;
    }
    let mut flags = HAS_CAPS | HAS_HEIGHT | HAS_WIDTH | HAS_PIXEL_FORMAT;
    let mut caps = CAPS_TEXTURE;
    let mut level_count = 0;
    if dds.levels.len() > 1 {
        flags |= HAS_LEVEL_COUNT;
        level_count = dds.levels.len() as u32;
        caps |= CAPS_COMPLEX | CAPS_LEVELS;
    }
    let four_cc = FOUR_CC.iter().find(|(format, _)| *format == dds.format).map(|&(_, code)| code);
    let (pitch_or_size, pixels) = if let Some(code) = four_cc {
        flags |= HAS_SIZE;
        (dds.levels[0].data.len() as u32, [HAS_FOUR_CC, code, 0, 0, 0, 0, 0])
    } else {
        flags |= HAS_PITCH;
        let masks = [32, 0xff, 0xff00, 0xff_0000, 0xff00_0000];
        let [bits, red, green, blue, alpha] = masks;
        let pixels = [IS_RGB | HAS_ALPHA, 0, bits, red, green, blue, alpha];
        // DIVERGENCE: undefined in C++ if it does not fit.
        (dds.width.wrapping_mul(4) as u32, pixels)
    };

    let mut header = [0; 1 + HEADER_SIZE / 4];
    let start = [
        MAGIC,
        HEADER_SIZE as u32,
        flags,
        dds.height as u32,
        dds.width as u32,
        pitch_or_size,
        0,
        level_count,
    ];
    header[..8].copy_from_slice(&start);
    header[19] = PIXEL_FORMAT_SIZE;
    header[20..27].copy_from_slice(&pixels);
    header[27] = caps;
    let mut file: Vec<u8> = header.iter().flat_map(|number| number.to_le_bytes()).collect();
    dds.levels.iter().for_each(|level| file.extend(&level.data));
    Some(file)
}

/// `PAAFileToDDS`: takes the blocks of DXT1, DXT3 and DXT5 as they are and decodes everything
/// else to RGBA. `is_paa` is whether the file is named `.paa`. A palette without a format before it
/// is not supported.
///
/// DIVERGENCE: for an ARGB8888 level after the first whose data is too short, C++ takes the missing
/// pixels from past the end of its buffer and goes on with the next level. Here the levels end
/// before it.
pub fn paa_to_dds(data: &[u8], is_paa: bool) -> Dds {
    let info = read_info(data);
    let Some(format) = info.format().filter(|_| info.is_valid()) else { return Dds::default() };
    let (format, levels) = match format {
        Format::Dxt1 => (PixelFormat::Dxt1, raw_levels(data)),
        Format::Dxt3 => (PixelFormat::Dxt3, raw_levels(data)),
        Format::Dxt5 => (PixelFormat::Dxt5, raw_levels(data)),
        _ => {
            let decode = |level| decode_mip(data, is_paa, level).ok();
            let decoded = (0..info.mipmap_count as usize).map_while(decode).map(|image| Level {
                width: image.width as i32,
                height: image.height as i32,
                data: image.rgba,
            });
            (PixelFormat::Rgba8888, decoded.collect())
        }
    };
    if levels.is_empty() {
        return Dds::default();
    }
    Dds { format, width: info.width.into(), height: info.height.into(), levels }
}

/// The part of a `std::ifstream` that is needed: after a read that was too short, nothing works.
struct File<'a> {
    rest: &'a [u8],
    good: bool,
}

impl File<'_> {
    /// Reads what is there and leaves the rest of `to`.
    fn read(&mut self, to: &mut [u8]) {
        if self.good {
            let (now, rest) = self.rest.split_at(to.len().min(self.rest.len()));
            to[..now.len()].copy_from_slice(now);
            self.good = now.len() == to.len();
            self.rest = rest;
        }
    }

    /// A number of `SIZE` bytes. What is missing counts as 0.
    fn number<const SIZE: usize>(&mut self) -> u32 {
        let mut bytes = [0; 4];
        self.read(&mut bytes[..SIZE]);
        u32::from_le_bytes(bytes)
    }

    /// Moving past the end is not an error, but reading there is.
    fn skip(&mut self, size: usize) {
        if self.good {
            self.rest = self.rest.get(size..).unwrap_or(&[]);
        }
    }
}

/// The levels as they are in the file, whatever size they have. The last one can be incomplete.
fn raw_levels(data: &[u8]) -> Vec<Level> {
    const TAG: u32 = u32::from_be_bytes(*b"TAGG");
    const LZW_MARKER: (u32, u32) = (1234, 8765);

    let mut file = File { rest: data, good: true };
    file.skip(2);
    while file.good {
        let before = file.rest;
        if file.number::<4>() != TAG {
            if file.good {
                file.rest = before;
            }
            break;
        }
        file.skip(4);
        let size = file.number::<4>();
        file.skip(size as usize);
    }
    let palette_size = file.number::<2>() as usize * 3;
    file.skip(palette_size);

    let mut levels = Vec::new();
    while file.good {
        let mut size = (file.number::<2>(), file.number::<2>());
        if size == (0, 0) || !file.good {
            break;
        }
        if size == LZW_MARKER {
            size = (file.number::<2>(), file.number::<2>());
        }
        let mut data = vec![0; file.number::<3>() as usize];
        file.read(&mut data);
        levels.push(Level { width: size.0 as i32, height: size.1 as i32, data });
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(format: PixelFormat, sizes: &[(i32, i32)]) -> Dds {
        let level = |&(width, height): &(i32, i32)| Level {
            width,
            height,
            data: (0..data_size(width, height, format)).map(|i| i as u8).collect(),
        };
        let (width, height) = sizes[0];
        Dds { format, width, height, levels: sizes.iter().map(level).collect() }
    }

    #[test]
    fn round_trips() {
        for format in [PixelFormat::Dxt1, PixelFormat::Dxt3, PixelFormat::Rgba8888] {
            for sizes in [&[(8, 6)][..], &[(8, 6), (4, 3), (2, 1), (1, 1)]] {
                let dds = picture(format, sizes);
                assert_eq!(read_dds(&write_dds(&dds).unwrap()), dds);
            }
        }
    }

    #[test]
    fn header() {
        let file = write_dds(&picture(PixelFormat::Dxt1, &[(8, 8), (4, 4)])).unwrap();
        let number = |at: usize| u32::from_le_bytes(file[4 * at..][..4].try_into().unwrap());
        assert_eq!(&file[..4], b"DDS ");
        assert_eq!([1, 3, 4, 5, 7, 19].map(number), [124, 8, 8, 32, 2, 32]);
        assert_eq!(number(2), 0xa_1007);
        assert_eq!(&file[84..88], b"DXT1");
        assert_eq!(file.len(), 128 + 32 + 8);
        assert_eq!(write_dds(&Dds::default()), None);
    }

    #[test]
    fn incomplete_files() {
        let dds = picture(PixelFormat::Dxt5, &[(8, 8), (4, 4)]);
        let mut file = write_dds(&dds).unwrap();
        file.pop();
        assert_eq!(read_dds(&file).levels, dds.levels[..1]);
        assert_eq!(read_dds(&file[..190]), Dds::default());
        assert_eq!(read_dds(&file[..100]), Dds::default());
        file[84] = b'x';
        let unknown = read_dds(&file);
        assert_eq!((unknown.width, unknown.levels.len()), (8, 0));
    }

    #[test]
    fn textures() {
        let mut file = vec![0x01, 0xff];
        file.extend(b"GGATCGVA\x04\0\0\0\x01\x02\x03\x04");
        file.extend([0, 0]);
        file.extend([4, 0, 4, 0, 8, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]);
        file.extend([2, 0, 2, 0, 8, 0, 0, 9, 9]);
        let dds = paa_to_dds(&file, true);
        assert_eq!((dds.format, dds.width, dds.height), (PixelFormat::Dxt1, 4, 4));
        assert_eq!(dds.levels[0].data, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(dds.levels[1].data, [9, 9, 0, 0, 0, 0, 0, 0]);
        assert_eq!(paa_to_dds(&[0, 0, 4, 0], false), Dds::default());
    }
}
