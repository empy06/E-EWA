use std::path::Path;

use poseidon_core::text::until_nul;
use poseidon_formats::codepage::{decode, select, transcode, Codepage};

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const DECODE: Op =
    Op { name: "codepage", extension: "txt", seeds: texts, prepare: no_setup, run };

const CODEPAGES: [Codepage; 4] =
    [Codepage::Utf8, Codepage::Cp1252, Codepage::Cp1250, Codepage::Cp1251];

fn texts() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = fixtures("stringtable", &["csv"])?;
    // Every byte alone, between lower case letters, and beside an upper case one.
    for template in [&b"?"[..], b"a?b", b"?X", b"x ? y?", b"?\xf2\xe5"] {
        let line = |byte: u8| {
            let mut line: Vec<u8> =
                template.iter().map(|&b| if b == b'?' { byte } else { b }).collect();
            line.push(b'\n');
            line
        };
        seeds.push((0..=255).flat_map(line).collect());
    }
    seeds.push(
        b"English\nczech\nPOLISH\nSlovak\nHungarian\nSlovenian\nCroatian\nRomanian\nRussian\n\
          Ukrainian\nBulgarian\nDutch\nGerman\nKlingon\n"
            .to_vec(),
    );
    // Well-formed, overlong, cut and misplaced UTF-8 sequences.
    let mut rng = Rng::new(7);
    let leads = [0x7f, 0x80, 0xbf, 0xc0, 0xc1, 0xc2, 0xd8, 0xdb, 0xdc, 0xdf, 0xe0, 0xe1];
    let leads = [&leads[..], &[0xed, 0xef, 0xf0, 0xf4, 0xf5, 0xf7, 0xf8, 0xff]].concat();
    for _ in 0..3 {
        let mut seed = Vec::new();
        for i in 0..200 {
            seed.push(leads[i % leads.len()]);
            for _ in 0..rng.below(5) {
                seed.push([0x80, 0x97, 0x98, 0x9b, 0x9c, 0xbf, b'a'][rng.below(7)]);
            }
            seed.push(b'\n');
        }
        seeds.push(seed);
    }
    // Words of letters that count as evidence for one code page or another.
    let alphabets: [&[u8]; 4] = [
        b"abcXYZ \xc8\xf8\xec\xe8\x8a\x9e\xb3\xb9\x8d\x9d\x9f\xea",
        b"abcXYZ \xe5\xc5\xe6\xc6\xe4\xf6\xf8\xd8\xfc\x81",
        b"ab<>/ \xcf\xf0\xe8\xe2\xe5\xf2\xc0\xc2\xc5\xe0\xee\xed\x98",
        b"aB<> \xc8\xf8\xe5\xe8\xcf\xf0\xf2\xd9\x8e\xe6\0",
    ];
    for alphabet in alphabets {
        for longest in [3, 6, 30] {
            let mut seed = Vec::new();
            for _ in 0..150 {
                for _ in 0..=rng.below(longest) {
                    seed.push(alphabet[rng.below(alphabet.len())]);
                }
                seed.push(b'\n');
            }
            seeds.push(seed);
        }
    }
    Ok(seeds)
}

fn dump_text(text: &[u8], out: &mut Dump) {
    let index = |codepage| CODEPAGES.iter().position(|&c| c == codepage).unwrap_or(9) as i64;
    out.int("language", index(Codepage::of_unlisted_language(text)));
    for codepage in CODEPAGES {
        out.text("transcoded", &transcode(text, codepage));
        out.int("selected", index(select(text, codepage)));
        out.text("decoded", &decode(text, codepage));
        out.text("string", &decode(until_nul(text), codepage));
    }
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    dump_text(data, out);
    data.split(|&b| b == b'\n').for_each(|line| dump_text(line, out));
}
