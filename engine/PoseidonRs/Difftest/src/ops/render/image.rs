use std::path::Path;

use poseidon_formats::paa::is_paa_name;
use poseidon_render::image::*;

use super::{no_setup, play, record, Op, Script};
use crate::dump::Dump;
use crate::ops::paa::{PAA_DECODE, PAC_DECODE};

pub const IMAGE: Op = Op { name: "render_image", extension: "bin", seeds, prepare: no_setup, run };

pub const DDS: Op = Op {
    name: "render_dds",
    extension: "bin",
    seeds: dds_files,
    prepare: no_setup,
    run: |_, data, out| {
        let dds = read_dds(data);
        dump_dds(&dds, out);
        out.blob("written", &write_dds(&dds).unwrap_or_default());
    },
};

pub const PAA_DDS: Op = Op {
    name: "render_paa_dds",
    extension: "paa",
    seeds: PAA_DECODE.seeds,
    prepare: no_setup,
    run: from_texture,
};

pub const PAC_DDS: Op = Op {
    name: "render_pac_dds",
    extension: "pac",
    seeds: PAC_DECODE.seeds,
    prepare: no_setup,
    run: from_texture,
};

fn from_texture(path: &Path, data: &[u8], out: &mut Dump) {
    dump_dds(&paa_to_dds(data, is_paa_name(path.as_os_str().as_encoded_bytes())), out);
}

fn dump_dds(dds: &Dds, out: &mut Dump) {
    out.int("format", dds.format as u8);
    out.int("width", dds.width);
    out.int("height", dds.height);
    out.int("valid", dds.is_valid());
    for level in &dds.levels {
        out.int("width", level.width);
        out.int("height", level.height);
        out.blob("level", &level.data);
    }
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(40, 30, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

fn step(script: &mut Script, out: &mut Dump) {
    match script.choice(8) {
        0 => catalogue(script, out),
        1 => files(script, out),
        2 => screenshot(script, out),
        _ => convert(script, out),
    }
}

fn describe(info: Option<&FormatInfo>, out: &mut Dump) {
    let Some(info) = info else { return out.int("format", -1) };
    out.int("format", info.format as u8);
    out.text("name", info.name);
    out.int("bits", info.bits_per_pixel);
    out.int("compressed", info.is_compressed);
    out.int("alpha", info.has_alpha);
    out.int("magic", info.paa_magic);
}

fn catalogue(script: &mut Script, out: &mut Dump) {
    const NAMES: [&[u8]; 8] =
        [b"dxt1", b"DXT5", b"p8", b"Rgba8888", b"rgb565", b"unknown", b"", b"DXT"];
    const MAGIC: [u16; 7] = [0, 0x8080, 0xff01, 0xff02, 0xff03, 0x1555, 0x8888];
    const EXTENSIONS: [&[u8]; 9] =
        [b".paa", b".PAC", b".png", b".bMp", b".tga", b".dds", b"dds", b"", b".jpg"];
    describe(Some(PixelFormat::from_u8(script.choice(12) as u8).info()), out);
    describe(PixelFormat::by_name(NAMES[script.choice(8)]), out);
    describe(PixelFormat::by_paa_magic(MAGIC[script.choice(7)]), out);
    let container = Container::by_extension(EXTENSIONS[script.choice(9)]);
    out.int("container", container.map_or(-1, |container| i64::from(container as u8)));
    let format = PixelFormat::from_u8(script.choice(11) as u8);
    let size = data_size(script.int(-5, 5000), script.int(-5, 5000), format);
    out.int("size", size as i64);
}

/// `size` bytes made of a few numbers, for a picture from the numbers of a script.
fn pixels(script: &mut Script, size: usize) -> Vec<u8> {
    let words = 1 + script.choice(12);
    let words: Vec<_> = (0..words).flat_map(|_| script.bits().to_le_bytes()).collect();
    // Shifted a little with each repetition, so that columns do not look alike.
    let byte = |i: usize| words[i % words.len()].wrapping_add((i / words.len() * 3) as u8);
    (0..size).map(byte).collect()
}

fn side(script: &mut Script) -> usize {
    if script.choice(16) == 0 {
        1 + script.choice(256)
    } else {
        1 + script.choice(18)
    }
}

fn convert(script: &mut Script, out: &mut Dump) {
    let from = PixelFormat::from_u8(script.choice(11) as u8);
    let to = PixelFormat::from_u8(script.choice(11) as u8);
    let (width, height) = (side(script), side(script));
    let source = pixels(script, data_size(width as i32, height as i32, from));
    let converted = convert_pixels(&source, width, height, from, to);
    out.int("converted", converted.is_some());
    out.blob("pixels", &converted.unwrap_or_default());
}

fn files(script: &mut Script, out: &mut Dump) {
    const NAMES: [&[u8]; 6] = [b".bmp", b".BMP", b".dds", b".x", b".dds.", b".bmp/x"];
    let format = PixelFormat::from_u8(script.choice(11) as u8);
    let (width, height) = (side(script), side(script));
    let source = pixels(script, data_size(width as i32, height as i32, format));
    let container = Container::by_path(NAMES[script.choice(6)]);
    let rgba = (!source.is_empty())
        .then(|| convert_pixels(&source, width, height, format, PixelFormat::Rgba8888))
        .flatten();
    let file = rgba.and_then(|data| match container {
        Container::Bmp => {
            let rgb: Vec<u8> = data.chunks(4).flat_map(|pixel| pixel[..3].to_vec()).collect();
            Some(write_bmp(width, height, &rgb))
        }
        Container::Dds => {
            let (width, height) = (width as i32, height as i32);
            let levels = vec![Level { width, height, data }];
            write_dds(&Dds { format: PixelFormat::Rgba8888, width, height, levels })
        }
        _ => None,
    });
    out.int("saved", file.is_some());
    out.blob("file", &file.unwrap_or_default());
}

fn screenshot(script: &mut Script, out: &mut Dump) {
    const NAMES: [&[u8]; 9] =
        [b"", b".png", b".PNG", b".bmp", b".Bmp", b".jpg", b".png.", b".png\\x", b".x\\y.bmp"];
    let (width, height) = (side(script), side(script));
    let rgb = pixels(script, width * height * 3);
    let name = NAMES[script.choice(9)];
    let (png, bmp) = match screenshot_files(name) {
        ScreenshotFiles::Both => ([name, b".png"].concat(), [name, b".bmp"].concat()),
        ScreenshotFiles::Png => (name.to_vec(), Vec::new()),
        ScreenshotFiles::Bmp => (Vec::new(), name.to_vec()),
    };
    out.text("png", &png);
    out.text("bmp", &bmp);
    let file = (!bmp.is_empty()).then(|| write_bmp(width, height, &bottom_up(width, &rgb)));
    out.blob("file", &file.unwrap_or_default());
}

fn dds_files() -> anyhow::Result<Vec<Vec<u8>>> {
    let sizes = [&[(8, 8)][..], &[(16, 6), (8, 3), (4, 1), (2, 1), (1, 1)], &[(1, 1), (1, 1)]];
    let formats = [PixelFormat::Dxt1, PixelFormat::Dxt3, PixelFormat::Dxt5, PixelFormat::Rgba8888];
    let mut seeds = Vec::new();
    for (sizes, format) in sizes.iter().flat_map(|sizes| formats.map(|format| (sizes, format))) {
        let level = |&(width, height): &(i32, i32)| Level {
            width,
            height,
            data: (0..data_size(width, height, format)).map(|i| (i * 7) as u8).collect(),
        };
        let (width, height) = sizes[0];
        let dds = Dds { format, width, height, levels: sizes.iter().map(level).collect() };
        seeds.extend(write_dds(&dds));
    }
    Ok(seeds)
}
