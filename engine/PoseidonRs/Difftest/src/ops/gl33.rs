//! The whole OpenGL backend, `engine/PoseidonGL33`. Both sides are the C++ program of
//! `oracle/gl33`, built without and with `POSEIDON_USE_RUST`, on an OpenGL that writes down every
//! call. Here are only the scripts, which `oracle/gl33` reads.

use super::{fixtures, no_setup, Op};
use crate::mutate::Rng;

pub const OPS: &[Op] = &[
    op("gl33_frames", frames),
    op("gl33_texture", textures),
    // Buffers, render targets and shadow maps.
    op("gl33_buffer_shape", || Ok(random(0x5a9e, &[60, 700, 2000, 4000, 4000, 6000]))),
    op("gl33_buffer_target", || Ok(random(0x7a26, &[2, 40, 80, 150, 150, 150, 200, 300]))),
    op("gl33_buffer_shadow", || {
        Ok(random(0x5ad0, &[300, 500, 500, 500, 500, 800, 1500, 1500, 2000, 3000]))
    }),
    op("gl33_buffer_none", || Ok(random(0x90e, &[100, 100]))),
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
fn textures() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = Vec::new();
    for (kind, dir) in ["paa", "pac"].into_iter().enumerate() {
        for (i, file) in fixtures(dir, &[dir])?.into_iter().enumerate() {
            for levels in [0, 0o321] {
                seeds.push([&[kind as u8 | (i as u8) << 1, levels], &file[..]].concat());
            }
        }
    }
    Ok(seeds)
}
