use std::fs;
use std::path::{Path, PathBuf};

use poseidon_core::text;
use poseidon_formats::pbo::{
    pack, pack_encrypted, scan_dir, Bank, Cipher, PackOptions, Property, SourceFile, Xor1024,
    ENCRYPT,
};

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const READ: Op =
    Op { name: "pbo_read", extension: "pbo", seeds: banks, prepare: no_setup, run: read };

pub const PACK: Op = Op {
    name: "pbo_pack",
    extension: "seed",
    seeds: || Ok((0..8u8).map(|n| vec![n; 8]).collect()),
    prepare: make_source_dir,
    run: repack,
};

fn cipher(name: &[u8]) -> Option<Box<dyn Cipher>> {
    text::eq_ignore_case(name, b"XOR1024").then(|| Box::<Xor1024>::default() as Box<dyn Cipher>)
}

fn properties() -> [Property; 2] {
    [("encryption", "XOR1024"), ("prefix", "a\\b")]
        .map(|(name, value)| Property { name: name.into(), value: value.into() })
}

fn banks() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = fixtures("pbo", &["pbo"])?;
    let file = |name: String, size: usize| SourceFile {
        name: name.into_bytes(),
        time: 1_000_000 + size as i32,
        data: (0..size).map(|i| (i / 7) as u8).collect(),
    };
    let few =
        [file("Config.CPP".into(), 900), file("data\\a.paa".into(), 50), file("e.sqs".into(), 0)];
    // Enough entries to make the hash table grow, plus names around the lookup limit.
    let mut many: Vec<_> =
        (0..600).map(|i| file(format!("d{}\\f{i}.txt", i % 7), i % 40)).collect();
    many.extend([126, 127, 128, 300].map(|len| file("n".repeat(len), 9)));
    let props = properties();
    for files in [&few[..], &many[..]] {
        for compress in [false, true] {
            let options =
                PackOptions { compress, properties: &props[1..], ..PackOptions::default() };
            seeds.push(pack(files, &options));
        }
        seeds.push(pack_encrypted(files, &Xor1024::default(), &props, Some(ENCRYPT)));
    }
    Ok(seeds)
}

fn read(_: &Path, data: &[u8], out: &mut Dump) {
    out.int("open", 1);
    let bank = Bank::parse(data, &cipher);
    out.int("load", bank.is_ok());
    let Ok(bank) = bank else { return };
    for property in ["encryption", "prefix", "product"] {
        out.text(property, bank.property(property.as_bytes()));
    }
    for entry in bank.entries() {
        out.text("name", &entry.name);
        out.int("magic", entry.magic);
        out.int("uncompressed", entry.uncompressed_size);
        out.int("offset", entry.offset);
        out.int("time", entry.time);
        out.int("length", entry.length);
        let end = i64::from(entry.offset) + i64::from(entry.length);
        if entry.magic != 0 && (entry.offset < 0 || entry.length < 0 || end > data.len() as i64) {
            // Undefined in C++; here it only has to return.
            let _ = bank.read(&entry.name, &cipher);
            out.int("past end", 1);
            continue;
        }
        // By name, as the engine does, so that unreachable names show up as missing.
        match bank.read(&entry.name, &cipher) {
            Ok(data) => out.blob("data", &data),
            Err(_) => out.int("data", -1),
        }
    }
}

fn source_dir(input: &Path) -> PathBuf {
    let mut path = input.as_os_str().to_owned();
    path.push(".src");
    path.into()
}

/// A random folder tree derived from the input bytes.
fn make_source_dir(input: &Path, data: &[u8]) -> anyhow::Result<()> {
    let seed = data.iter().fold(1u64, |h, &b| h.wrapping_mul(31).wrapping_add(u64::from(b)));
    let mut rng = Rng::new(seed);
    let root = source_dir(input);
    let dirs = ["", "Data", "data2/Sub.dir", ".hidden"];
    let extensions = ["txt", "SQM", "p3d", "ogg", "JPG", "paa", "pbo"];
    for dir in dirs {
        fs::create_dir_all(root.join(dir))?;
    }
    for i in 0..rng.below(30) {
        let name =
            format!("{}{i}.{}", ["f", "F", "_", "."][rng.below(4)], extensions[rng.below(7)]);
        let symbols = 1 + rng.below(20);
        let size = [0, 5, 17, 18, 300, 6000][rng.below(6)];
        let content: Vec<u8> = (0..size).map(|_| rng.below(symbols) as u8).collect();
        fs::write(root.join(dirs[rng.below(4)]).join(name), content)?;
    }
    fs::write(root.join("no_extension"), "x")?;
    Ok(())
}

fn repack(input: &Path, _: &[u8], out: &mut Dump) {
    let files = scan_dir(&source_dir(input)).expect("source folder was just created");
    let props = properties();
    let options = PackOptions::default();
    out.blob("stored", &pack(&files, &options));
    out.blob("compressed", &pack(&files, &PackOptions { compress: true, ..options }));
    let named = PackOptions { compress: true, properties: &props[1..], ..options };
    out.blob("properties", &pack(&files, &named));
    let encrypted = pack_encrypted(&files, &Xor1024::default(), &props, Some(ENCRYPT));
    out.blob("encrypted", &encrypted);
}
