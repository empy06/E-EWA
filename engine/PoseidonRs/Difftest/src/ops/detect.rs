use std::path::Path;

use poseidon_core::text;
use poseidon_formats::detect::{detect, detect_file, FormatInfo};

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;

pub const HEADER: Op = Op {
    name: "detect_header",
    extension: "p3d",
    seeds: headers,
    prepare: no_setup,
    run: |input, data, out| {
        dump(out, &detect_file(input));
        dump(out, &detect(data, b"ext"));
    },
};

pub const PATH: Op =
    Op { name: "detect_path", extension: "txt", seeds: paths, prepare: no_setup, run: by_path };

fn headers() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds: Vec<_> = fixtures("mlod", &["p3d"])?;
    // Damage has to hit the first 8 bytes to matter.
    seeds.iter_mut().for_each(|data| data.truncate(12));
    let versions = [0x0100, 0x0101, 0x0102, 0x0200, 0x0001_0101, 7, 8, 9, 0x0107];
    for signature in [b"MLOD", b"ODOL", b"P3DM", b"\0\x1f\x7f\xff"] {
        seeds.extend(versions.map(|v: u32| [*signature, v.to_le_bytes()].concat()));
    }
    Ok(seeds)
}

fn paths() -> anyhow::Result<Vec<Vec<u8>>> {
    let model =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/mlod/camera_path_a.p3d");
    let names = ["a.p3d", "a.", "none", "", "dir.x/file", "a.b.c", ".", "..", "/", "/usr", model];
    Ok(names.map(|name| name.as_bytes().to_vec()).to_vec())
}

fn by_path(_: &Path, data: &[u8], out: &mut Dump) {
    let path: String =
        text::until_nul(data).iter().filter(|b| b.is_ascii()).map(|&b| char::from(b)).collect();
    dump(out, &detect_file(Path::new(&path)));
}

fn dump(out: &mut Dump, info: &FormatInfo) {
    out.int("supported", info.is_supported());
    out.int("error", info.error.map_or(-1, |error| error as i64));
    out.text("signature", &info.signature.map_or(Vec::new(), Vec::from));
    out.int("version", info.version);
    out.text("version", info.version_string().as_bytes());
    out.text("extension", &info.extension);
}
