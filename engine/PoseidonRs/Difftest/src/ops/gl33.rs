//! The whole OpenGL backend, `engine/PoseidonGL33`. Both sides are the C++ program of
//! `oracle/gl33`, built without and with `POSEIDON_USE_RUST`, on an OpenGL that writes down every
//! call. Here are only the scripts, which `oracle/gl33` reads.

use super::{fixtures, no_setup, Op};
use crate::mutate::Rng;

pub const OPS: &[Op] = &[
    op("gl33_frames", frames),
    op("gl33_texture", texture_files),
    op("gl33_textures", texture_bank),
    op("gl33_memory", texture_memory),
    op("gl33_shader", shaders),
    // Buffers, render targets and shadow maps.
    op("gl33_buffer_shape", || Ok(random(0x5a9e, &[60, 700, 2000, 4000, 4000, 6000]))),
    op("gl33_buffer_target", || Ok(random(0x7a26, &[2, 40, 80, 150, 150, 150, 200, 300]))),
    op("gl33_buffer_shadow", || {
        Ok(random(0x5ad0, &[300, 500, 500, 500, 500, 800, 1500, 1500, 2000, 3000]))
    }),
    op("gl33_buffer_second", || Ok(random(0x77, &[500, 900, 1500, 2500, 4000]))),
    op("gl33_buffer_none", || Ok(random(0x90e, &[100, 100]))),
    // State, queues, 2D and drawing.
    op("gl33_draw", || Ok(random(0xd3a, &[100, 500, 1500, 3000, 3000, 5000, 5000, 9000, 9000]))),
    op("gl33_draw_queue", || Ok(random(0x90e0e, &[500, 3000, 6000, 12000, 12000]))),
    op("gl33_draw_second", || Ok(random(0xd22, &[100, 400, 800, 1200]))),
    op("gl33_draw_none", || Ok(random(0xd0, &[40, 40]))),
];

const fn op(name: &'static str, seeds: fn() -> anyhow::Result<Vec<Vec<u8>>>) -> Op {
    Op { name, extension: "bin", seeds, prepare: no_setup, run: |_, _, _| unreachable!() }
}

fn random(seed: u64, sizes: &[usize]) -> Vec<Vec<u8>> {
    let mut rng = Rng::new(seed);
    sizes.iter().map(|&size| (0..size).map(|_| rng.next() as u8).collect()).collect()
}

fn frames() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(random(0x6c33, &[0, 400, 1500, 4000, 4000, 8000, 8000, 20000]))
}

/// How `gl33_texture` reads its input.
fn texture_files() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = Vec::new();
    for (kind, dir) in ["paa", "pac"].into_iter().enumerate() {
        for (i, file) in fixtures(dir, &[dir])?.into_iter().enumerate() {
            let limit = (i % 2) << 3 | (i % 4) << 6;
            for (pixels, levels) in [(0, 0), (1 << 4, 0o321)] {
                let head = [(kind | limit | pixels) as u8, levels];
                seeds.push([&head, &file[..]].concat());
            }
        }
    }
    Ok(seeds)
}

fn texture_bank() -> anyhow::Result<Vec<Vec<u8>>> {
    let sizes =
        [500, 1000, 150, 300, 500, 1000, 1000, 1000, 1000, 2000, 2000, 2000, 5000, 5000, 5000];
    let mut scripts = random(0x7e, &sizes);
    for (i, script) in scripts.iter_mut().enumerate() {
        // The first ones do what C++ often does not survive.
        script[0] = (i > 1).into();
    }
    Ok(scripts)
}

fn texture_memory() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(random(0x3e3, &[150, 300, 300, 300, 600, 1000, 1000]))
}

fn shaders() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = random(0x5eed, &[0, 6, 40, 300, 300, 1500, 1500, 1500, 4000, 4000, 8000, 8000]);
    // The game starts a second time with the program file damaged in each way.
    for damage in 0..14 {
        for at in [0, 1, 30, 71] {
            seeds.push(
                [&[1, 1, 1, 1, 7, 1, 0, at, damage, 1, 1, 1, 1, 7][..], &random(9, &[300])[0]]
                    .concat(),
            );
        }
    }
    Ok(seeds)
}
