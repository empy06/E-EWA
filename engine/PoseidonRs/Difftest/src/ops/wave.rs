use std::path::Path;

use poseidon_core::{InStream, Wire};
use poseidon_formats::wave::{WavFile, WaveBuffer, WaveFormat};

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const WAV: Op =
    Op { name: "wave_wav", extension: "wav", seeds: wavs, prepare: no_setup, run: read_wav };

pub const WSS: Op =
    Op { name: "wave_wss", extension: "wss", seeds: wsss, prepare: no_setup, run: read_wss };

pub const BUFFER: Op = Op {
    name: "wave_buffer",
    extension: "bin",
    seeds: buffers,
    prepare: no_setup,
    run: read_buffer,
};

fn format(tag: u16, channels: u16, block: u16) -> Vec<u8> {
    let mut format = Vec::new();
    [tag, channels].iter().for_each(|v| format.extend(v.to_le_bytes()));
    [11025u32, 44100].iter().for_each(|v| format.extend(v.to_le_bytes()));
    [block, 12, 5].iter().for_each(|v| format.extend(v.to_le_bytes()));
    format
}

fn noise(size: usize) -> Vec<u8> {
    let mut rng = Rng::new(size as u64);
    (0..size).map(|_| rng.next() as u8).collect()
}

/// Id, claimed length and content.
type Chunk<'a> = (&'a [u8; 4], i64, &'a [u8]);

fn wavs() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = fixtures("audio", &["wav", "wss"])?;
    let sound = noise(300);
    let mut long_format = format(1, 2, 4);
    long_format.extend([9; 22]);
    let old = &format(1, 3, 65535)[..];
    let other = format(2, 1, 1);
    let layouts: [&[Chunk]; 12] = [
        &[(b"fmt ", 14, &old[..14]), (b"data", 300, &sound)],
        &[(b"fmt ", 17, &old[..17]), (b"fact", 4, b"\x01\x02\0\0"), (b"data", 300, &sound)],
        &[(b"fmt ", 18, old), (b"LIST", 0, b""), (b"fact", 9, &old[..9]), (b"data", 0, &sound)],
        &[(b"LIST", 5, b"abcde"), (b"fmt ", 40, &long_format), (b"data", 300, &sound)],
        &[(b"LIST", 0, b""), (b"fmt ", 18, old), (b"data", 300, &sound)],
        // Sizes that lie.
        &[(b"fmt ", 18, old), (b"data", 301, &sound)],
        &[(b"fmt ", 18, old), (b"data", -1, &sound)],
        &[(b"fmt ", 18, old), (b"fact", 0, b""), (b"data", 300, &sound)],
        &[(b"fmt ", 18, old), (b"LIST", -8, b""), (b"data", 300, &sound)],
        &[(b"fmt ", 17, &old[..14])],
        // Not PCM, in the new and the old form.
        &[(b"fmt ", 18, &other), (b"data", 300, &sound)],
        &[(b"fmt ", 16, &other[..16]), (b"data", 300, &sound)],
    ];
    for layout in layouts {
        let mut data = b"RIFF\0\x01\0\0WAVE".to_vec();
        for (id, len, content) in layout {
            data.extend([*id, &(*len as u32).to_le_bytes(), *content].concat());
        }
        seeds.push(data);
    }
    Ok(seeds)
}

fn wsss() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = fixtures("audio", &["wav", "wss"])?;
    for pack in [0, 4, 8, 7, 0xf8] {
        for size in [1, 30, 3000] {
            let header = [b'W', b'S', b'S', b'0', pack, 1, 2, 3];
            seeds.push([&header[..], &format(1, 1, 2), &noise(size)].concat());
        }
    }
    seeds.push([format(1, 1, 2), noise(50)].concat());
    Ok(seeds)
}

fn buffers() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = Vec::new();
    for pack in [0i32, 4, 8, -1] {
        for (start, size) in [(12i32, 400i32), (10, 401), (0, i32::MAX), (-1, 5), (500, 1)] {
            let header = [start, size, pack].map(i32::to_le_bytes).concat();
            seeds.push([header, noise(400)].concat());
        }
        // Largest steps in one direction only, until the running total overflows.
        let header = [12, i32::MAX, pack].map(i32::to_le_bytes).concat();
        let code = if pack == 4 { 0xee } else { 0x7f };
        let count = if pack == 8 { 70_000 } else { 140_000 };
        seeds.push([header, vec![code; count]].concat());
    }
    Ok(seeds)
}

fn dump_format(out: &mut Dump, format: &WaveFormat) {
    out.int("tag", format.tag);
    out.int("channels", format.channels);
    out.int("samples per sec", format.samples_per_sec);
    out.int("bytes per sec", format.avg_bytes_per_sec);
    out.int("block align", format.block_align);
    out.int("bits", format.bits_per_sample);
    out.int("extra", format.extra_size);
}

fn dump_sound(out: &mut Dump, sound: Option<WaveBuffer<&[u8]>>) {
    out.int("sound", sound.is_some());
    let Some(mut sound) = sound else { return };
    dump_format(out, sound.format());
    let total = sound.unpacked_size();
    out.int("total", total as i64);
    let mut read = |offset: usize, size: usize| {
        let mut data = vec![0xee; size];
        out.int("read", sound.read(&mut data, offset) as i64);
        out.blob("data", &data);
    };
    read(0, total);
    (0..4).for_each(|i| read(i * 40, 40));
    let pieces =
        [(8, 20), (28, 2), (30, 4), (34, 3), (37, 11), (0, 1), (1, 3), (4, 2), (6, 2), (8, 8)];
    pieces.iter().for_each(|&(offset, size)| read(offset, size));
    read(total.saturating_sub(5), 20);
    read(total.saturating_sub(1), 3);
    read(total, 4);
    read(total + 9, 4);
}

fn read_wav(_: &Path, data: &[u8], out: &mut Dump) {
    dump_sound(out, WaveBuffer::from_wav(data).ok());
    let file = WavFile::open(data);
    out.int("open", file.is_ok());
    let Ok(file) = file else { return };
    dump_format(out, file.format());
    let chunk = file.data();
    out.int("data", chunk.is_ok());
    let Ok(mut chunk) = chunk else { return };
    out.int("offset", chunk.offset() as i64);
    out.int("size", chunk.size());
    out.int("samples", chunk.samples());
    for size in [100, 0, 1, 700, 5000, 100_000, 1] {
        let piece = chunk.read(size);
        out.int("error", piece.is_err());
        out.blob("piece", piece.unwrap_or_default());
    }
}

fn read_wss(_: &Path, data: &[u8], out: &mut Dump) {
    dump_sound(out, WaveBuffer::from_wss(data).ok());
}

fn read_buffer(_: &Path, data: &[u8], out: &mut Dump) {
    let [start, size, pack] = InStream::new(data).take(12).map_or([0; 3], <[i32; 3]>::from_wire);
    let format = WaveFormat::from_wire(&[0; WaveFormat::SIZE]);
    let sound = WaveBuffer::new(data, format, start, size, pack);
    out.int("packing", sound.delta_pack());
    out.blob("packed", sound.packed());
    out.blob("unpacked", &sound.unpack());
    dump_sound(out, Some(sound));
}
