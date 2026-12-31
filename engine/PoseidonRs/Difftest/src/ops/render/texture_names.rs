use poseidon_render::texture::*;

use super::{no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const NAMES: Op = Op {
    name: "render_texture_names",
    extension: "bin",
    seeds: || Ok(record(40, 30, names)),
    prepare: no_setup,
    run: |_, data, out| play(data, out, names),
};

/// Decoded pictures, which C++ gets as TGA files.
pub const PICTURES: Op = Op {
    name: "render_pictures",
    extension: "bin",
    seeds: || Ok(record(40, 30, pictures)),
    prepare: no_setup,
    run: |_, data, out| play(data, out, pictures),
};

/// Pieces of names and patterns, chosen by a script.
fn name(script: &mut Script, longest: u32) -> Vec<u8> {
    const PIECES: [&[u8]; 28] = [
        b"a",
        b"fire",
        b"road",
        b"default",
        b"x",
        b".",
        b".",
        b"..",
        b"01",
        b"7",
        b"9999999999",
        b"\\",
        b"/",
        b"\\",
        b"paa",
        b".paa",
        b".PAC",
        b".jpg",
        b".JpEg",
        b".png",
        b"*",
        b"?",
        b"?",
        b"??????",
        b"-1",
        b" ",
        &[b'b'; 73],
        &[b'c'; 250],
    ];
    (0..script.choice(longest)).flat_map(|_| PIECES[script.choice(28)].to_vec()).collect()
}

fn names(script: &mut Script, out: &mut Dump) {
    match script.choice(3) {
        0 => {
            let mut path = name(script, 9);
            if script.flag() {
                path.extend(b"\\fire.");
                path.extend([&b"01"[..], b"7", b"12x", b"123456", b"007"][script.choice(5)]);
                path.extend([&b".paa"[..], b".x.paa", b""][script.choice(3)]);
            }
            out.int("number", animated_number(&path));
            let parts = animated_name(&path);
            // C++ cannot take others.
            if path.len() < 256 && path.iter().any(|byte| b"/\\".contains(byte)) {
                let (prefix, postfix) = parts.unwrap_or((&path, b""));
                out.text("prefix", prefix);
                out.text("postfix", postfix);
            }
        }
        1 => {
            let count = script.choice(6);
            let mut patterns: Vec<_> = (0..count).map(|_| name(script, 5)).collect();
            if script.flag() {
                patterns.push(b"default".to_vec());
            }
            let patterns: Vec<&[u8]> = patterns.iter().map(Vec::as_slice).collect();
            for _ in 0..4 {
                // Every second name is made to match one of them.
                let mut path = name(script, 6);
                if script.flag() && !patterns.is_empty() {
                    path = patterns[script.choice(patterns.len() as u32)].to_vec();
                    let end = path.len() - path.len().min(6 * script.choice(2));
                    path.truncate(end);
                    path.extend(b".paa");
                }
                out.int("surface", find_surface(&path, &patterns).map_or(-1, |index| index as i64));
            }
        }
        _ => {
            // Which of the four files are there.
            let there = script.choice(32);
            let mut path = b"dir/".to_vec();
            let extensions =
                [&b".paa"[..], b".PAC", b".jpg", b".jpeg", b".png", b".tga", b".x", b""];
            path.extend([&b"a"[..], b"a.b", b".", b"a."][script.choice(4)]);
            path.extend(extensions[script.choice(8)]);
            let candidates = loose_paths(&path);
            let found = candidates.iter().enumerate().find(|(i, _)| there >> i & 1 != 0);
            out.text("file", found.map_or(&path, |(_, candidate)| candidate));
        }
    }
}

fn pictures(script: &mut Script, out: &mut Dump) {
    const SIDES: [usize; 10] = [1, 2, 4, 8, 16, 32, 64, 128, 3, 12];
    let (width, height) = (SIDES[script.choice(10)], SIDES[script.choice(10)]);
    let words: Vec<_> = (0..=script.choice(16)).map(|_| script.bits().to_le_bytes()).collect();
    let rgba: Vec<u8> = words.concat().into_iter().cycle().take(width * height * 4).collect();
    let count = picture_level_count(width as i32, height as i32);
    out.int("levels", count.unwrap_or(0));
    if count.is_none() {
        return;
    }
    out.int("average", picture_average(&rgba));
    for format in TextureFormat::VALUES {
        out.blob("texture", &picture_to_texture(&rgba, format).unwrap_or_default());
    }
}
