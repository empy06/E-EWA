use std::path::Path;

use poseidon_core::{save_binary, InStream, OutStream};
use poseidon_formats::wrp::World;

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::{mutate, Rng};

pub const READ: Op =
    Op { name: "wrp", extension: "wrp", seeds: worlds, prepare: no_setup, run: read };

fn floats(out: &mut OutStream, values: &[f32]) {
    values.iter().for_each(|v| out.write(&v.to_le_bytes()));
}

fn padded(out: &mut OutStream, text: &[u8], size: usize) {
    out.write(text);
    out.write(&vec![0; size - text.len()]);
}

/// There is one fixture, of version 4, so the other versions are built here.
fn rvw(version: u8, x: i32, z: i32, names: &[&[u8]]) -> OutStream {
    let mut out = OutStream::new();
    out.write(&[version, b'W', b'V', b'R']);
    out.write_i32(x);
    out.write_i32(z);
    for i in 0..x * z {
        out.write(&(i * 37 - 500).to_le_bytes()[..2]);
    }
    for i in 0..x * z {
        out.write(&(i % 7 + 0x4100).to_le_bytes()[..2]);
    }
    for i in 0..512 {
        // Gaps, and one name without a terminator.
        let name = match i {
            0 | 5 => format!("landtext\\t{i}.pac"),
            6 => "u".repeat(32),
            _ => String::new(),
        };
        padded(&mut out, name.as_bytes(), 32);
    }
    for (i, name) in names.iter().enumerate() {
        let n = i as f32;
        match version {
            b'2' => {
                floats(&mut out, &[n * 10.5, -n, f32::MAX, n * 45.0]);
                padded(&mut out, name, 48);
            }
            _ => {
                floats(&mut out, &[1.0, 0.1, 0.2, 0.3, 1.0, 0.4, 0.5, 0.6, 1.0, n, n / 3.0, 7e3]);
                let id = version == b'4';
                if id {
                    out.write_i32(100 - 7 * i as i32);
                }
                padded(&mut out, name, if id { 76 } else { 80 });
            }
        }
    }
    out
}

struct Oprw {
    version: i32,
    x: i32,
    z: i32,
    mountains: i32,
    textures: i32,
    names: i32,
    objects: i32,
}

/// `noise` is the number of different cell values: more of them compress worse.
fn oprw(w: &Oprw, noise: usize) -> OutStream {
    oprw_with_tail(w, noise).0
}

/// Also returns where the uncompressed part begins: textures, names and objects.
fn oprw_with_tail(w: &Oprw, noise: usize) -> (OutStream, usize) {
    let mut rng = Rng::new(noise as u64 + 11);
    let mut out = OutStream::new();
    out.write(b"OPRW");
    out.write_i32(w.version);
    let (x, z) = if w.version == 2 { (256, 256) } else { (w.x, w.z) };
    if w.version != 2 {
        [x, z, x * 2, -z].iter().for_each(|&n| out.write_i32(n));
    }
    let cells = (x * z) as usize;
    let mut block = |out: &mut OutStream, size: usize| {
        let data: Vec<u8> = (0..size).map(|_| rng.below(noise) as u8).collect();
        save_binary(out, &data);
    };
    block(&mut out, cells * 4);
    block(&mut out, cells);
    out.write_i32(w.mountains);
    (0..w.mountains).for_each(|i| floats(&mut out, &[i as f32, 0.5, -1.25]));
    block(&mut out, cells * 2);
    block(&mut out, cells * 4);
    let heights: Vec<u8> = (0..cells)
        .flat_map(|i| match i {
            3 => f32::NAN.to_le_bytes(),
            _ => ((i % 50) as f32 * 0.75 - 9.0).to_le_bytes(),
        })
        .collect();
    save_binary(&mut out, &heights);
    let tail = out.tell();
    out.write_i32(w.textures);
    for i in 0..w.textures {
        out.write_cstr(format!("t\\{i}.paa").as_bytes());
        out.put((i % 2) as u8);
    }
    out.write_i32(w.names);
    (0..w.names).for_each(|i| out.write_cstr(format!("data3d\\o{i}.p3d").as_bytes()));
    for i in 0..w.objects {
        out.write_i32(i * 3);
        out.write_i32(i - 1); // the first and the last few refer to no name
        floats(&mut out, &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, i as f32, 2.0, 3.0]);
    }
    out.write_i32(-1);
    (out, tail)
}

fn worlds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = fixtures("wrp", &["wrp"])?;
    let long = [b'q'; 48];
    let names: [&[u8]; 5] = [b"data3d\\a.p3d", b"b", &long, b"", b"behind the end marker"];
    for version in *b"234" {
        seeds.push(rvw(version, 4, 3, &names).into_bytes());
        // No end marker, on a larger grid.
        let whole = rvw(version, 24, 20, &names[..3]).into_bytes();
        // Cut inside an object, a texture name and the texture indices.
        let indices = 12 + 480 * 2;
        for cut in [whole.len() - 5, indices + 480 * 2 + 5 * 32 + 9, indices + 700] {
            seeds.push(whole[..cut].to_vec());
        }
        seeds.push(whole);
    }
    let small = Oprw { version: 3, x: 3, z: 2, mountains: 2, textures: 3, names: 4, objects: 6 };
    // On either side of the 1024 bytes where blocks become compressed.
    for (x, z) in [(3, 2), (16, 16), (31, 34), (90, 70)] {
        for noise in [1, 5, 256] {
            seeds.push(oprw(&Oprw { x, z, ..small }, noise).into_bytes());
        }
    }
    seeds.push(oprw(&Oprw { version: 2, ..small }, 2).into_bytes());
    // Random damage nearly always breaks a compressed block, and the file is then refused.
    // Damage only what follows the blocks, so that contents are compared as well.
    let mut rng = Rng::new(5);
    for (version, x, z) in [(2, 0, 0), (3, 31, 34)] {
        let (world, tail) = oprw_with_tail(&Oprw { version, x, z, ..small }, 2);
        let (blocks, rest) = world.as_bytes().split_at(tail);
        seeds.extend((0..40).map(|_| [blocks, &mutate(rest, &mut rng)].concat()));
    }
    // A tiny world cut short in every field.
    let tiny = Oprw { x: 1, z: 2, mountains: 1, textures: 1, names: 1, objects: 1, ..small };
    let tiny = oprw(&tiny, 3).into_bytes();
    seeds.extend((0..=tiny.len()).step_by(7).map(|len| tiny[..len].to_vec()));
    // Counts at their limits, with nothing behind them.
    let empty = Oprw { mountains: 0, textures: 0, names: 0, objects: 0, ..small };
    let empty = oprw(&empty, 3).into_bytes();
    let textures = empty.len() - 12;
    for (at, count) in [(0, 65536), (0, 65537), (0, -1), (4, -1), (4, 4), (4, 5)] {
        let mut data = empty.clone();
        data[textures + at..][..4].copy_from_slice(&i32::to_le_bytes(count));
        seeds.push(data);
    }
    Ok(seeds)
}

fn read(_: &Path, data: &[u8], out: &mut Dump) {
    let mut stream = InStream::new(data);
    let world = World::read(&mut stream);
    out.int("load", world.is_ok());
    out.int("pos", stream.tell() as i64);
    out.int("fail", stream.fail());
    out.int("eof", stream.eof());
    let world = match world {
        Ok(world) => world,
        Err(error) => return out.text("error", error.to_string().as_bytes()),
    };
    let bytes = |values: &[f32]| values.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>();
    out.text("format", world.format.name().as_bytes());
    out.int("grid x", world.grid_x);
    out.int("grid z", world.grid_z);
    out.int("terrain x", world.terrain_x);
    out.int("terrain z", world.terrain_z);
    out.blob("heights", &bytes(&world.heights));
    out.float("min", world.min_height);
    out.float("max", world.max_height);
    out.blob("geography", &world.geography);
    out.blob("sound map", &world.sound_map);
    out.blob("texture indices", &world.texture_indices);
    out.blob("random", &world.random);
    out.blob("mountains", &bytes(&world.mountains.concat()));
    world.textures.iter().for_each(|name| out.text("texture", name));
    world.object_names.iter().for_each(|name| out.text("object name", name));
    for object in &world.objects {
        out.int("object", object.id);
        out.text("name", &object.name);
        out.floats("position", &object.position);
        out.float("heading", object.heading);
        out.int("matrix", object.transform.is_some());
        if let Some(transform) = object.transform {
            out.floats("transform", &transform.concat());
        }
    }
}
