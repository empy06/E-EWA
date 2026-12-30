use std::path::Path;

use poseidon_core::InStream;
use poseidon_formats::font::{bucket_pixel_size, FontData};

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const FXY: Op =
    Op { name: "font_fxy", extension: "fxy", seeds: fonts, prepare: no_setup, run: read };

pub const BUCKET: Op = Op {
    name: "font_bucket",
    extension: "bin",
    seeds: || {
        Ok((0..4).map(|n| (0..700).flat_map(|i| size(n, i).to_le_bytes()).collect()).collect())
    },
    prepare: no_setup,
    run: |_, data, out| {
        for bytes in data.chunks_exact(4) {
            let ideal = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            // Beyond this the C++ conversion to int is undefined.
            if ideal.abs() < 2e9 {
                out.int("bucket", bucket_pixel_size(ideal));
            }
        }
    },
};

fn size(seed: usize, i: usize) -> f32 {
    (i as f32 * 0.25 - 5.0) * [1.0, 1.01, -3.0, 1e7][seed]
}

fn fonts() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = fixtures("font", &["fxy"])?;
    // Codes out of order, repeated and out of range; sizes around powers of two.
    let mut rng = Rng::new(3);
    let sizes = [0, 1, 2, 3, 4, 5, 63, 64, 65, 32768, 32769, 65535];
    let data: Vec<u8> = (0..40)
        .flat_map(|_| {
            let mut size = || sizes[rng.below(sizes.len())];
            let (width, height) = (size(), size());
            let set = [0, 1, 9, 10, 99, 100, 65535][rng.below(7)];
            [rng.below(50) as u16, set, rng.next() as u16, rng.next() as u16, width, height]
        })
        .flat_map(u16::to_le_bytes)
        .collect();
    seeds.extend([0, 1, 5, 11, 12, 13, 47].map(|len| data[..len].to_vec()));
    seeds.push(data);
    Ok(seeds)
}

fn read(_: &Path, data: &[u8], out: &mut Dump) {
    for name in [&b"TaHoMa\xc4%s"[..], &[b'N'; 249], &[b'N'; 300]] {
        let font = FontData::parse(&mut InStream::new(data), name);
        out.text("name", &font.name);
        out.int("valid", font.is_valid());
        out.int("glyphs", font.glyphs.len() as i64);
        out.int("max width", font.max_width);
        out.int("max height", font.max_height);
        font.texture_numbers.iter().for_each(|&number| out.int("texture", number));
        font.texture_names().iter().for_each(|name| out.text("texture name", name));
        for g in &font.glyphs {
            let place = [g.char_code, g.texture_number, g.x, g.y];
            let size = [g.width, g.height, g.texture_width, g.texture_height];
            place.iter().chain(&size).for_each(|&field| out.int("g", field));
            out.text("glyph texture", &g.texture_name);
        }
    }
}
