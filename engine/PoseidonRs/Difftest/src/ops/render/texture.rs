use std::path::Path;

use poseidon_core::{lzss, InStream, OutStream, SeekDir};
use poseidon_render::texture::*;

use super::{no_setup, play, record, Op, Rng, Script};
use crate::dump::Dump;
use crate::ops::paa::{PAA_DECODE, PAC_DECODE};

pub const PAA: Op = Op {
    name: "render_paa",
    extension: "paa",
    seeds: || Ok([(PAA_DECODE.seeds)()?, files()].concat()),
    prepare: no_setup,
    run,
};

pub const PAC: Op = Op {
    name: "render_pac",
    extension: "pac",
    seeds: || Ok([(PAC_DECODE.seeds)()?, files()].concat()),
    prepare: no_setup,
    run,
};

pub const PIXELS: Op = Op {
    name: "render_pixels",
    extension: "bin",
    seeds: || Ok(record(40, 40, step)),
    prepare: no_setup,
    run: |_, data, out| play(data, out, step),
};

/// Larger levels take too long.
const MOST_PIXELS: usize = 1 << 16;

const MOST_RUNS: usize = 1 << 24;

fn run(path: &Path, data: &[u8], out: &mut Dump) {
    let mut levels = [Level { start: -1, ..Level::default() }; 7];
    // The second time, the sizes are known.
    for _ in 0..2 {
        let name = path.as_os_str().as_encoded_bytes();
        let (header, seen) = read_header(name, data, &mut levels);
        out.int("header", header.is_some());
        out.int("seen", seen as i64);
        for level in &levels {
            out.int("width", level.width);
            out.int("height", level.height);
            out.int("start", level.start);
        }
        let Some(header) = header else { return };
        out.int("format", header.format as u8);
        out.int("levels", header.level_count as i64);
        out.int("average", header.average);
        out.int("alpha", header.is_alpha);
        out.int("transparent", header.is_transparent);
        for level in &levels[..seen] {
            load_level(&header, level, data, out);
        }
    }
}

fn load_level(header: &Header, level: &Level, data: &[u8], out: &mut Dump) {
    let (width, height) = (level.width as usize, level.height as usize);
    if width * height == 0 || width * height > MOST_PIXELS {
        return;
    }
    for format in TextureFormat::VALUES {
        let pitch = format.pitch(level.width, 8, 0).0 as usize;
        let target = Target { format, width, height, pitch };
        let mut input = InStream::new(data);
        if level.start >= 0 {
            input.seek(level.start, SeekDir::Beg);
        }
        let palette = Palette { colors: &header.colors, transparent: header.transparent };
        if runs_size(header, input.clone(), pitch) > MOST_RUNS {
            continue;
        }
        // Colours that are in no file, to see what is left as it was.
        let mut memory = vec![0xcd; target.size()];
        let undefined = undefined(header, input.clone(), &target);
        let loaded =
            load(&mut input, header.is_paa, header.format, palette, &target, &mut memory).is_ok();
        out.int("loaded", loaded);
        if undefined == Some(loaded) {
            continue;
        }
        out.blob("memory", &memory);
        for (u, v) in [(0.0, 0.0), (0.3, 0.6), (0.71, 0.24), (1.0, 1.0)] {
            let color = pixel(format, &memory, width, height, u, v);
            out.int("pixel", color.unwrap_or(0));
        }
    }
}

/// What C++ writes for run lengths, which go by the size in the file.
fn runs_size(header: &Header, mut input: InStream<'_>, pitch: usize) -> usize {
    let mut number = || {
        let [low, high] = [input.get(), input.get()].map(|byte| usize::from(byte.unwrap_or(0xff)));
        low | high << 8
    };
    let (width, height) = (number(), number());
    let has_runs =
        header.format == TextureFormat::P8 && (width, height) != (1234, 8765) && width <= 4096;
    if has_runs {
        height * pitch.max(width * 2)
    } else {
        0
    }
}

/// The result of loading for which C++ leaves in memory what it found outside its data.
fn undefined(header: &Header, mut input: InStream<'_>, target: &Target) -> Option<bool> {
    let mut number =
        |size| (0..size).fold(0, |n, i| n | usize::from(input.get().unwrap_or(0xff)) << (8 * i));
    let (width, height, size) = (number(2), number(2), number(3));
    match header.format {
        // Run lengths that end too early.
        TextureFormat::P8 => ((width, height) != (1234, 8765)).then_some(false),
        // Pixels that are not there.
        TextureFormat::Argb8888 if target.format != TextureFormat::Argb8888 => {
            (size < target.width * target.height * 4).then_some(true)
        }
        _ => None,
    }
}

fn step(script: &mut Script, out: &mut Dump) {
    const NAMES: [&[u8]; 14] = [
        b"", b"a/", b"c:", b"c:a.pac", b"a.PAA", b"a.b\\", b"a/b.jpg", b"a.JpEg", b".png",
        b"a.tga", b"a.b.bmp", b"a.paa ", b"a.paa/b", b"a",
    ];
    let format = TextureFormat::VALUES[script.choice(11)];
    match script.choice(4) {
        0 => {
            let loader = loader(NAMES[script.choice(14)]);
            out.int("loader", [0, 0, 1, 2][loader as usize]);
            let width = script.int(0, 4096) as i16;
            let (align, before) = (1 << script.choice(5), script.int(0, 99) as i16);
            out.int("pitch", format.pitch(width, align, before).0);
        }
        1 => {
            let width = 1 + script.choice(12);
            let (rows, wide) = (1 + script.choice(4), script.flag());
            let pitch = if wide { width * 2 + 6 } else { width * 2 };
            let mut data = words(script, pitch * rows);
            let with = words(script, pitch * rows);
            let factor = script.float(-0.1, 1.1);
            interpolate(format, &mut data, &with, width, pitch, factor);
            out.blob("mixed", &data);
        }
        _ => {
            let (width, height) = (1 + script.choice(12), 1 + script.choice(12));
            let data = words(script, 12 * 12 * 2);
            let (u, v) = (script.float(-0.1, 1.1), script.float(-0.1, 1.1));
            out.int("pixel", pixel(format, &data, width, height, u, v).unwrap_or(0));
            let (x, y) = (script.choice(width as u32), script.choice(height as u32));
            out.int("pixel", pixel_at(format, &data, width, x, y).unwrap_or(0));
        }
    }
}

/// Some numbers of a script, repeated.
fn words(script: &mut Script, size: usize) -> Vec<u8> {
    let words: Vec<_> = (0..=script.choice(8)).map(|_| script.bits().to_le_bytes()).collect();
    words.concat().into_iter().cycle().take(size).collect()
}

/// Files that say where their levels are, which the other seeds do not.
fn files() -> Vec<Vec<u8>> {
    const MARKER: [u16; 2] = [1234, 8765];
    let mut rng = Rng::new(21);
    let mut files = Vec::new();
    let sizes = [(32, 16), (22, 14), (64, 8)];
    let magics = [0, 0, 0x4444, 0x1555, 0x8080, 0x8888, 0xff01, 0xff03, 0xff05];
    for (kind, magic) in magics.into_iter().enumerate() {
        for (shape, (width, height)) in sizes.into_iter().enumerate() {
            let count = 2 + shape;
            let average = [0, 0xff10_2030, 0x8010_2030_u32][(kind + shape) % 3];
            let mut file = Vec::new();
            if magic != 0 {
                file.extend(u16::to_le_bytes(magic));
            }
            file.extend(b"GGATCGVA\x04\0\0\0");
            file.extend(average.to_le_bytes());
            file.extend(b"GGATGALF\x04\0\0\0");
            file.extend([(kind + shape) as u8 % 4, 0, 0, 0]);
            file.extend(b"GGATSFFO\x40\0\0\0");
            let offsets = file.len();
            file.extend([0xff; 64]);
            // A palette for every second kind of file with indices.
            let colors = if magic == 0 { 40 } else { 0 };
            file.extend([colors, 0]);
            for i in 0..colors {
                let color = if i == 7 { 0xff_00ff } else { rng.next() as u32 };
                file.extend(&color.to_le_bytes()[..3]);
            }
            // The smallest level first.
            for level in (0..count).rev() {
                let (width, height) = (width >> level, height >> level);
                let start = file.len() as u32;
                file[offsets + level * 4..][..4].copy_from_slice(&start.to_le_bytes());
                let blocks = usize::div_ceil(width, 4) * usize::div_ceil(height, 4);
                let size = match magic {
                    0 => width * height,
                    0x8888 => width * height * 4,
                    0xff01 => blocks * 8,
                    0xff03 | 0xff05 => blocks * 16,
                    _ => width * height * 2,
                };
                let limit = if magic == 0 { 42 } else { 256 };
                let raw: Vec<u8> = (0..size).map(|_| rng.below(limit) as u8).collect();
                let is_marked = magic == 0 && kind == 1;
                let mut data = match magic {
                    0 if !is_marked => raw.iter().flat_map(|&index| [0x80, index]).collect(),
                    0x8888.. => raw,
                    _ => lzw(&raw),
                };
                if is_marked {
                    file.extend(MARKER.map(u16::to_le_bytes).concat());
                }
                // Once each: levels with another size than expected, one whose last data is
                // missing, and one with a wrong checksum.
                let stated = match (kind, shape, level) {
                    (0, 1, 1) => height + 1,
                    (0, 2, 1) => height - 1,
                    _ => height,
                };
                if shape == 1 && level == 0 && (0x8888..=0xff01).contains(&magic) {
                    data.truncate(data.len() - 8);
                } else if shape == 2 && level == 1 && (1..0x8888).contains(&magic) {
                    *data.last_mut().expect("a level has data") ^= 1;
                }
                file.extend([width as u16, stated as u16].map(u16::to_le_bytes).concat());
                file.extend(&(data.len() as u32).to_le_bytes()[..3]);
                file.extend(data);
            }
            files.push(file);
        }
    }
    // The smallest and the largest width, and one more.
    for width in [1, 2, 4096, 4097_u16] {
        let mut file = vec![2, 0, 1, 2, 3, 0xff, 0xff, 0xff];
        file.extend([width, 4].map(u16::to_le_bytes).concat());
        file.extend([0; 3]);
        file.extend([0xff, 1].repeat(usize::from(width).div_ceil(32)));
        file.extend([0; 4]);
        files.push(file);
    }
    files
}

/// With the textures' checksum of signed bytes.
fn lzw(data: &[u8]) -> Vec<u8> {
    let mut out = OutStream::new();
    lzss::encode(&mut out, data);
    let mut packed = out.into_bytes();
    packed.truncate(packed.len() - 4);
    packed.extend(data.iter().map(|&b| i32::from(b as i8)).sum::<i32>().to_le_bytes());
    packed
}
