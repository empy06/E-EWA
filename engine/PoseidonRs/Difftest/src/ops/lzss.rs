use std::path::Path;

use poseidon_core::{lzss, InStream, OutStream};

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const DECODE: Op = Op {
    name: "lzss_decode",
    extension: "bin",
    seeds: || {
        Ok(plain_seeds()?
            .iter()
            .map(|plain| {
                let mut out = OutStream::new();
                out.write_i32(plain.len() as i32);
                lzss::encode(&mut out, plain);
                out.into_bytes()
            })
            .collect())
    },
    prepare: no_setup,
    run: decode,
};

pub const ENCODE: Op = Op {
    name: "lzss_encode",
    extension: "bin",
    seeds: plain_seeds,
    prepare: no_setup,
    run: |_, data, out| {
        let mut packed = OutStream::new();
        lzss::encode(&mut packed, data);
        out.blob("packed", packed.as_bytes());
    },
};

fn plain_seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = fixtures("config", &["txt"])?;
    seeds.extend(fixtures("mlod", &["p3d"])?);
    seeds.extend((0..24).map(|len| b"abcabcabcabcabcabcabcabc"[..len].to_vec()));
    seeds.push(vec![0; 10_000]);
    // Few distinct symbols: many equally long matches, so the choice between them shows.
    let mut rng = Rng::new(7);
    for symbols in [2, 4, 16, 256] {
        seeds.push((0..20_000).map(|_| rng.below(symbols) as u8).collect());
    }
    Ok(seeds)
}

fn decode(_: &Path, data: &[u8], out: &mut Dump) {
    let mut stream = InStream::new(data);
    let size = stream.take_array().map_or(0, i32::from_le_bytes) & 0xf_ffff;
    let result = lzss::decode(&mut stream, size as usize);
    out.int("ok", result.is_ok());
    if let Ok(data) = result {
        out.blob("data", &data);
    }
    out.int("pos", stream.tell() as i64);
    out.int("fail", stream.fail());
    out.int("eof", stream.eof());
}
