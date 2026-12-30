use std::path::Path;

use poseidon_core::{lzss, OutStream};
use poseidon_formats::paa::{
    classify_alpha, decode_mip, encode, is_paa_name, read_info, DecodeError, Format, Image,
};

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

const fn texture_op(
    name: &'static str,
    extension: &'static str,
    run: fn(&Path, &[u8], &mut Dump),
) -> Op {
    Op { name, extension, seeds: textures, prepare: no_setup, run }
}

pub const PAA_INFO: Op = texture_op("paa_info", "paa", info);
pub const PAA_DECODE: Op = texture_op("paa_decode", "paa", decode_first);
pub const PAA_MIPMAPS: Op = texture_op("paa_mipmaps", "paa", decode_mipmaps);
pub const PAC_INFO: Op = texture_op("pac_info", "pac", info);
pub const PAC_DECODE: Op = texture_op("pac_decode", "pac", decode_first);
pub const PAC_MIPMAPS: Op = texture_op("pac_mipmaps", "pac", decode_mipmaps);

pub const ENCODE: Op = Op {
    name: "paa_encode",
    extension: "rgba",
    seeds: pictures,
    prepare: no_setup,
    run: |_, data, out| {
        let image = make_image(data, 100);
        for format in [
            Format::P8,
            Format::Argb8888,
            Format::Argb4444,
            Format::Argb1555,
            Format::Ai88,
            Format::Dxt1,
            Format::Dxt3,
            Format::Dxt5,
        ] {
            dump_encoded(&image, format, out);
        }
    },
};

pub const RESIZE: Op = Op {
    name: "paa_resize",
    extension: "rgba",
    seeds: sizes,
    prepare: no_setup,
    run: |_, data, out| dump_encoded(&make_image(data, 1000), Format::Argb8888, out),
};

fn is_paa(path: &Path) -> bool {
    is_paa_name(path.as_os_str().as_encoded_bytes())
}

fn info(path: &Path, data: &[u8], out: &mut Dump) {
    let info = read_info(data);
    out.int("valid", info.is_valid());
    out.int("is paa", is_paa(path));
    out.int("magic", info.magic);
    out.text("format", info.format().map_or("", Format::name).as_bytes());
    out.int("width", info.width);
    out.int("height", info.height);
    out.int("mipmaps", info.mipmap_count as i64);
    out.int("palette", info.palette_colors);
    out.int("transparent blocks", info.has_transparent_blocks);
}

fn decode_first(path: &Path, data: &[u8], out: &mut Dump) {
    dump_image(decode_mip(data, is_paa(path), 0), out);
}

fn decode_mipmaps(path: &Path, data: &[u8], out: &mut Dump) {
    // One level only: see the C++ side.
    let sum: usize = data.iter().copied().map(usize::from).sum();
    let level = [1, 2, 3, 1, 2, 4, 6, 40][sum % 8];
    out.int("level", level as i64);
    dump_image(decode_mip(data, is_paa(path), level), out);
}

fn dump_image(image: Result<Image, DecodeError>, out: &mut Dump) {
    let (width, height, rgba) = match &image {
        Ok(image) => (image.width, image.height, &image.rgba[..]),
        Err(DecodeError::Header) => (0, 0, &[][..]),
        Err(DecodeError::Pixels { width, height }) => (*width, *height, &[][..]),
    };
    out.int("width", width as i64);
    out.int("height", height as i64);
    out.blob("rgba", rgba);
    if image.is_err() {
        return;
    }
    for threshold in [2.0, 50.0] {
        let stats = classify_alpha(rgba, threshold, threshold);
        out.text("kind", stats.kind.name().as_bytes());
        out.int("alpha min", stats.min);
        out.int("alpha max", stats.max);
        out.int("alpha mean", stats.mean);
        out.int("clear", stats.clear.to_bits() as i64);
        out.int("opaque", stats.opaque.to_bits() as i64);
        out.int("partial", stats.partial.to_bits() as i64);
    }
}

fn dump_encoded(image: &Image, format: Format, out: &mut Dump) {
    match encode(image, format) {
        Ok(data) => out.blob(format.name(), &data),
        Err(_) => out.int(format.name(), -1),
    }
}

fn make_image(data: &[u8], max_size: usize) -> Image {
    let mut data = data.to_vec();
    data.resize(data.len().max(5), 0);
    let size = |at| 1 + usize::from(u16::from_le_bytes([data[at], data[at + 1]])) % max_size;
    let (width, height) = (size(0), size(2));
    let rgba = data[4..].iter().copied().cycle().take(width * height * 4).collect();
    Image { width, height, rgba }
}

fn picture(width: usize, height: usize, pixel: impl FnMut(usize) -> [u8; 4]) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend((width as u16 - 1).to_le_bytes());
    data.extend((height as u16 - 1).to_le_bytes());
    data.extend((0..width * height).flat_map(pixel));
    data
}

/// Pictures that reach every branch of the compressor.
fn pictures() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut rng = Rng::new(7);
    let mut seeds = Vec::new();
    for (width, height) in [(32, 32), (64, 16), (13, 7), (1, 9), (8, 1), (3, 3), (1, 1)] {
        let gradient = |i: usize| {
            let (x, y) = (i % width, i / width);
            [(x * 255 / width) as u8, (y * 255 / height) as u8, 128, (x * 16 + y) as u8]
        };
        seeds.push(picture(width, height, gradient));
        seeds.push(picture(width, height, |_| rng.next().to_le_bytes()[..4].try_into().unwrap()));
        // Few colours, close to each other, and alpha around the DXT1 limit.
        seeds.push(picture(width, height, |_| {
            let near = |rng: &mut Rng, base: usize, spread| (base + rng.below(spread)) as u8;
            [
                near(&mut rng, 100, 3),
                near(&mut rng, 90, 20),
                near(&mut rng, 0, 2),
                [0, 127, 128, 255][rng.below(4)],
            ]
        }));
        // Blocks of one or two colours, opaque.
        let mut pair = [[0; 3]; 2];
        seeds.push(picture(width, height, |i| {
            if i % 16 == 0 {
                pair = [0; 2].map(|_| [0; 3].map(|_| rng.next() as u8));
            }
            let [r, g, b] = pair[rng.below(2)];
            [r, g, b, 255]
        }));
    }
    seeds.push(picture(16, 16, |_| [0, 0, 0, 0]));
    seeds.push(picture(16, 16, |i| [0, 0, 0, i as u8]));
    seeds.push(picture(20, 20, |i| [255, 255, 255, if i % 5 == 0 { 0 } else { 255 }]));
    Ok(seeds)
}

/// Random pixels in many sizes; the mutations then change the size at random.
fn sizes() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut rng = Rng::new(3);
    let seeds = [(2, 2), (3, 5), (1, 700), (999, 2), (257, 255), (64, 64), (511, 9), (10, 513)];
    let seed = |(width, height): (u16, u16)| {
        let mut data = (width - 1).to_le_bytes().to_vec();
        data.extend((height - 1).to_le_bytes());
        // A length that does not fit the rows, so that repeats do not line up.
        data.extend((0..4 * 1009).map(|i| match rng.below(4) {
            0 if i % 4 == 3 => 0,
            1 if i % 4 == 3 => 255,
            _ => rng.next() as u8,
        }));
        data
    };
    Ok(seeds.map(seed).to_vec())
}

struct FakeFile(Vec<u8>);

impl FakeFile {
    fn new(magic: Option<u16>, tags: &[(&[u8; 4], &[u8])], palette: &[u32]) -> Self {
        let mut data = magic.map_or(Vec::new(), |magic| magic.to_le_bytes().to_vec());
        for (name, content) in tags {
            data.extend(b"GGAT");
            data.extend(name.iter().rev());
            data.extend((content.len() as u32).to_le_bytes());
            data.extend(*content);
        }
        data.extend((palette.len() as u16).to_le_bytes());
        data.extend(palette.iter().flat_map(|color| color.to_le_bytes()[..3].to_vec()));
        Self(data)
    }

    fn mip(&mut self, marked: bool, width: usize, height: usize, data: &[u8]) {
        let marker = [1234, 8765];
        let size = [width as u16, height as u16];
        let words = marker[if marked { 0 } else { 2 }..].iter().chain(&size);
        self.0.extend(words.flat_map(|word| word.to_le_bytes()));
        self.0.extend(&(data.len() as u32).to_le_bytes()[..3]);
        self.0.extend(data);
    }

    fn finish(mut self) -> Vec<u8> {
        self.0.extend([0; 4]);
        self.0
    }
}

/// LZSS with the textures' checksum of signed bytes.
fn lzw(data: &[u8]) -> Vec<u8> {
    let mut out = OutStream::new();
    lzss::encode(&mut out, data);
    let mut packed = out.into_bytes();
    packed.truncate(packed.len() - 4);
    packed.extend(data.iter().map(|&b| i32::from(b as i8)).sum::<i32>().to_le_bytes());
    packed
}

fn run_lengths(data: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = data;
    while let Some(&first) = rest.first() {
        let same = rest.iter().take(128).take_while(|&&b| b == first).count();
        let count = if same > 1 { same } else { (1 + rng.below(20)).min(rest.len()) };
        if same > 1 {
            out.extend([0x80 | (count - 1) as u8, first]);
        } else {
            out.push((count - 1) as u8);
            out.extend(&rest[..count]);
        }
        rest = &rest[count..];
    }
    out
}

/// The fixtures, of which only the DXT ones can be decoded, and files in every format with
/// several mipmaps.
fn textures() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = fixtures("paa", &["paa"])?;
    seeds.extend(fixtures("pac", &["pac"])?);
    seeds.extend(fixtures("font", &["paa"])?);

    let mut rng = Rng::new(11);
    let average: (&[u8; 4], &[u8]) = (b"AVGC", &[10, 20, 30, 255]);
    let offsets = [0; 64];
    let tags = [average, (b"FLAG", &[1, 0, 0, 0]), (b"OFFS", &offsets), (b"WHAT", b"skipped")];
    let shapes: [&[(usize, usize)]; 3] = [
        &[(16, 8), (8, 4), (4, 2), (2, 2)],
        &[(13, 9), (7, 5), (3, 3), (5, 2)],
        &[(9, 8), (16, 16), (6, 3), (12, 5), (32, 8), (2, 7), (10, 10)],
    ];
    let mut noise = |len: usize, values: usize| -> Vec<u8> {
        (0..len).map(|_| (rng.below(values) * 255 / (values - 1)) as u8).collect()
    };
    for shape in shapes {
        for magic in [None, Some(0x4444), Some(0x1555), Some(0x8080)] {
            let mut file = FakeFile::new(magic, &tags[..], &[]);
            for &(width, height) in shape {
                file.mip(false, width, height, &lzw(&noise(width * height * 2, 16)));
            }
            seeds.push(file.finish());
        }
        for magic in [0x8888, 0xff01, 0xff02, 0xff03, 0xff04, 0xff05] {
            let mut file = FakeFile::new(Some(magic), &tags[..1], &[]);
            for &(width, height) in shape {
                let blocks = width.div_ceil(4) * height.div_ceil(4);
                let size = match magic {
                    0x8888 => width * height * 4,
                    0xff01 => blocks * 8,
                    _ => blocks * 16,
                };
                file.mip(false, width, height, &noise(size, 256));
            }
            seeds.push(file.finish());
        }
    }

    let mut rng = Rng::new(12);
    let mut palette: Vec<u32> = (0..256).map(|_| rng.next() as u32 & 0xff_ffff).collect();
    palette[3] = 0xff_00ff;
    palette[5] = 0x00_ffff;
    for shape in shapes {
        // The short palette leaves some indices without a colour.
        for (used, packed) in [(256, false), (256, true), (12, false), (12, true)] {
            let mut file = FakeFile::new(None, &tags[..3], &palette[..used]);
            for &(width, height) in shape {
                let indices: Vec<_> =
                    (0..width * height).map(|i| (i / 3 * 7 % 16 + rng.below(2)) as u8).collect();
                let data = if packed { lzw(&indices) } else { run_lengths(&indices, &mut rng) };
                file.mip(packed, width, height, &data);
            }
            seeds.push(file.finish());
        }
    }

    // A last run of pixels that is longer than the picture.
    let mut file = FakeFile::new(None, &[], &palette);
    file.mip(false, 4, 3, &[0x8a, 7, 0x84, 9]);
    seeds.push(file.finish());
    // Data that is announced but not there: DXT and ARGB8888 then decode as zeros.
    for magic in [0xff01, 0xff05, 0x8888] {
        let mut file = FakeFile::new(Some(magic), &[], &[]);
        file.mip(false, 8, 8, &[1; 256]);
        file.0.truncate(file.0.len() - 100);
        seeds.push(file.0);
    }
    // Data that is stated to be shorter than the picture.
    for magic in [0xff01, 0x8888] {
        let mut file = FakeFile::new(Some(magic), &[], &[]);
        file.mip(false, 8, 8, &[1; 20]);
        file.mip(false, 4, 4, &[1; 64]);
        seeds.push(file.finish());
    }
    // Smaller ARGB8888 mipmaps on either side of the shortfall that C++ gets away with.
    for missing in [2, 15, 16, 17, 18] {
        let mut file = FakeFile::new(Some(0x8888), &[], &[]);
        (0..7).for_each(|_| file.mip(false, 8, 8, &noise(256 - missing, 256)));
        seeds.push(file.finish());
    }
    // A 16-bit mipmap with the marker, which that loader takes for the size.
    let mut file = FakeFile::new(Some(0x4444), &[], &[]);
    file.mip(true, 8, 8, &lzw(&[0x77; 128]));
    seeds.push(file.finish());
    Ok(seeds)
}
