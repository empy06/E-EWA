use std::path::Path;

use poseidon_core::InStream;
use poseidon_formats::rtm::{Animation, Input, Phase, StdStream};

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const RTM: Op = Op { name: "rtm", extension: "rtm", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = fixtures("rtm", &["rtm"])?;
    for (magic, bones, phases) in [
        (b"RTM_0100", 2, 3),
        (b"RTM_0101", 0, 4),
        (b"RTM_0100", 3, 0),
        (b"RTM_0100", 1000, 1),
        (b"RTM_0101", 1001, 1),
        (b"RTM_0101", 1, 100_001),
    ] {
        seeds.push(animation(magic, bones, phases));
    }
    // Every way to run out of data, which the two kinds of stream handle differently.
    let short = animation(b"RTM_0101", 1, 1);
    seeds.extend((0..short.len()).map(|n| short[..n].to_vec()));
    Ok(seeds)
}

fn animation(magic: &[u8], bones: i32, phases: i32) -> Vec<u8> {
    let mut rng = Rng::new(5);
    let mut file = magic.to_vec();
    let steps = if magic == b"RTM_0100" { 1 } else { 3 };
    // Random bit patterns, NaN included.
    let floats = |n: usize, rng: &mut Rng| -> Vec<u8> {
        (0..n).flat_map(|_| (rng.next() as u32).to_le_bytes()).collect()
    };
    file.extend(floats(steps, &mut rng));
    file.extend(phases.to_le_bytes());
    file.extend(bones.to_le_bytes());
    let names: Vec<[u8; 32]> = (0..bones)
        .map(|i| {
            // Upper case, bytes above 127, and some without a terminator.
            let mut name = [b'A' + (i % 60) as u8 * 3; 32];
            if i % 3 != 0 {
                name[(i % 32) as usize] = 0;
            }
            name
        })
        .collect();
    file.extend(names.iter().flatten());
    for _ in 0..phases.min(8) {
        file.extend(floats(1, &mut rng));
        for name in &names {
            file.extend(name);
            file.extend(floats(12, &mut rng));
        }
    }
    file
}

fn dump(out: &mut Dump, animation: &Animation) {
    out.int("version", animation.version as i32);
    out.floats("step", &animation.step);
    out.int("bones", animation.bone_names.len() as i64);
    for name in &animation.bone_names {
        out.text("bone", name);
    }
    out.int("phases", animation.phases.len() as i64);
    let is_empty = |phase: &&Phase| phase.transforms.is_empty() && phase.time.to_bits() == 0;
    for phase in animation.phases.iter().filter(|phase| !is_empty(phase)) {
        out.float("time", phase.time);
        out.int("transforms", phase.transforms.len() as i64);
        for transform in &phase.transforms {
            out.floats("m", transform);
        }
    }
    out.int("empty", animation.phases.iter().filter(is_empty).count() as i64);
}

fn read(input: &mut impl Input, out: &mut Dump) {
    let mut animation = Animation::default();
    let header = animation.read_header(input);
    out.int("header", header.is_ok());
    dump(out, &animation);
    if header.is_ok() {
        out.int("read", animation.read_phases(input).is_ok());
        dump(out, &animation);
    }
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    out.int("memory", Animation::parse(data).is_ok());
    read(&mut StdStream::new(data), out);
    let mut engine = InStream::new(data);
    read(&mut engine, out);
    out.int("rest", engine.rest() as i64);
}
