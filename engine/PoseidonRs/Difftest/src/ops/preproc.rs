//! The preprocessor reads several files, so each input stands for a folder: `<input>.src`.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use poseidon_formats::preproc::{preprocess, preprocess_script};

use super::{fixtures, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

/// Damaged text. The input holds the files of the folder, separated by [`SEPARATOR`].
pub const TEXT: Op = Op {
    name: "preproc_text",
    extension: "txt",
    seeds: texts,
    prepare: |input, data| write_files(input, data),
    run,
};

/// Mostly valid text, new for each input.
pub const GEN: Op = Op {
    name: "preproc_gen",
    extension: "seed",
    seeds: || Ok((0..30u8).map(|n| vec![n; 8]).collect()),
    prepare: |input, data| write_files(input, &generate(&mut rng_from(data))),
    run,
};

/// Large and deeply nested text. Some of it makes C++ run out of stack, memory or time.
pub const HOSTILE: Op = Op {
    name: "preproc_hostile",
    extension: "seed",
    seeds: || Ok((0..3u8).map(|n| vec![n; 8]).collect()),
    prepare: |input, data| write_files(input, &hostile(&mut rng_from(data))),
    run,
};

/// Nesting that C++ can still do, up to exact depths. An input is a kind and a depth.
pub const DEPTH: Op = Op {
    name: "preproc_depth",
    extension: "seed",
    seeds: || {
        let depths: [&[u16]; 3] =
            [&[199, 200, 201, 4000, 12000], &[199, 200, 201, 3999], &[99, 100, 101, 950]];
        let inputs = depths.iter().zip(0u8..).flat_map(|(depths, kind)| {
            depths.iter().map(move |depth| [&[kind][..], &depth.to_le_bytes()].concat())
        });
        Ok(inputs.collect())
    },
    prepare: |input, data| write_files(input, &nested(data)),
    run,
};

const SEPARATOR: u8 = 0x1e;

/// Where the parts of an input go; further parts are called `x7.hpp` and so on. The two `c.hpp`
/// show which one is preferred.
const FILES: [&str; 7] = [
    "mission/main.hpp",
    "mission/a.hpp",
    "mission/sub/b.hpp",
    "mission/sub/c.hpp",
    "c.hpp",
    "mission/sub/Deep.dir/d.hpp",
    "e.hpp",
];

fn folder(input: &Path) -> PathBuf {
    let mut path = input.as_os_str().to_owned();
    path.push(".src");
    path.into()
}

fn write_files(input: &Path, data: &[u8]) -> anyhow::Result<()> {
    let root = folder(input);
    fs::create_dir_all(root.join("mission/sub/Deep.dir"))?;
    fs::create_dir_all(root.join("scripts"))?;
    for (i, part) in data.split(|&byte| byte == SEPARATOR).enumerate() {
        match FILES.get(i) {
            Some(name) => fs::write(root.join(name), part)?,
            None => fs::write(root.join(format!("x{i}.hpp")), part)?,
        }
    }
    fs::copy(root.join(FILES[0]), root.join("main.hpp"))?;
    fs::copy(root.join(FILES[0]), root.join("scripts/main.hpp"))?;
    Ok(())
}

/// `ci_resolve_rec` in `FileOps_posix.cpp`.
fn resolve_ignoring_case(base: &Path, name: &str) -> Option<PathBuf> {
    let name = name.trim_start_matches('/');
    if name.is_empty() {
        return Some(base.to_path_buf());
    }
    let (first, rest) = name.split_once('/').unwrap_or((name, ""));
    let exact = base.join(first);
    if exact.exists() {
        if let Some(found) = resolve_ignoring_case(&exact, rest) {
            return Some(found);
        }
    }
    fs::read_dir(base).ok()?.flatten().find_map(|entry| {
        let other = entry.file_name();
        let matches = other != first && other.eq_ignore_ascii_case(first);
        matches.then(|| resolve_ignoring_case(&entry.path(), rest)).flatten()
    })
}

/// What `QIFStreamB` finds without banks and mods when `root` is the current folder.
fn open(root: &Path, name: &[u8]) -> Option<Vec<u8>> {
    // No file here has a name that is not UTF-8.
    let name = std::str::from_utf8(name).ok()?.replace('\\', "/");
    let mut path = root.join(&name);
    if name.is_empty() {
        path = root.to_path_buf(); // found as "."
    } else if let Err(error) = fs::metadata(&path) {
        if error.kind() != ErrorKind::NotFound {
            return None;
        }
        let base = if name.starts_with('/') { Path::new("/") } else { root };
        path = resolve_ignoring_case(base, &name)?;
    }
    // A folder exists too, and reads as an empty file.
    Some(fs::read(path).unwrap_or_default())
}

fn dump_text(out: &mut Dump, text: &[u8]) {
    out.blob("size", text);
    out.text("text", &text[..text.len().min(4096)]);
}

fn run(input: &Path, _: &[u8], out: &mut Dump) {
    let root = folder(input);
    let read = |name: &[u8]| open(&root, name).expect("written by prepare");
    let mut source = |name: &[u8]| open(&root, name);
    for name in ["mission/main.hpp", "mission\\main.hpp", "main.hpp"] {
        let name = name.as_bytes();
        let result = preprocess(name, &read(name), &mut source);
        out.int("ok", result.is_ok());
        let output = result.unwrap_or_else(|error| {
            out.int("error", error.kind.code().unwrap_or(-1));
            out.int("line", error.line);
            out.text("file", &error.file);
            error.output
        });
        dump_text(out, &output);
        out.int("config same", 1);
    }
    let name = b"scripts\\main.hpp";
    dump_text(out, &preprocess_script(name, &read(name), &mut source).unwrap_or_default());
}

fn rng_from(data: &[u8]) -> Rng {
    Rng::new(data.iter().fold(7u64, |h, &b| h.wrapping_mul(0x100_0193).wrapping_add(b.into())))
}

fn texts() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds: Vec<Vec<u8>> = [
        "",
        "#",
        "#define",
        "#define X",
        "#define\nX 1\nX",
        "#include",
        "#include \"",
        "#include \"\"\nx",
        "#include <sub>\nx",
        "#include \"a.hpp\"\nx\x1e",
        "#include \"a.hpp\"\n\n/* */ X __FILE__ __LINE__\x1e#define X 1",
        "#ifdef A\nx\n#endif",
        "#ifndef A\nx",
        "#ifndef A\n#else\n#else\n#endif",
        "#ifndef A\n#endif\n#ifndef B\nx",
        "#ifdef A\n#ifdef B\nx\n#endif\ny\n#else\nz\n#endif\n#endif",
        // The included file closes the conditional.
        "#ifndef A\n1\n#include \"a.hpp\"\n2\n#endif\n3\x1e4\n#endif\n5\n#error",
        "#ifndef A\n1\n#include \"a.hpp\"\n2\n#endif\n3\x1e4\n#else\n5\n#error",
        "#define f(a) <a>\nf(1)f((1,2))f(\"1,2)\")f(f(3))f(1,2)f()f x\nf(\n1\n)",
        "#define f(a,b) a##b #a # b \"a\"\nf(x,y) f(x) f(x,y,z) f(p q,)",
        "#define f() 1\nf() f\n#define g(a a) a\ng(1,2)\n#define h(a b) b a\nh(1,2)",
        "#define A B\n#define B C A\n#define C 42 B\nA B C A1 1A A_",
        "#define A 1\n#define P 2\n#define _ 3\n#define n 4\n#undef P\nA P _ n\n#undef A\nA P _ n",
        "#define f(x) x\n#ifndef A\nf(1,2)\n",
        "#define f(x) x\nf(1",
        "#define A \"// \\\n /* x */ // y\\\nA \"A\" \\\nB\nA",
        "#define LONG_MACRO \\\n    value1 = 1; \\\r\n    value2 = 2;\r\nLONG_MACRO\r\n",
        "#define inner(x) x outer\n#define f(outer) inner(outer 2)\nf(1)",
        "#include \"SUB\\B.HPP\"\nmain\x1ea\x1e#include \"c.hpp\"\n#include \"deep.DIR/d.hpp\"\nb\x1ec1\x1ec2\x1e#include \"e.hpp\"\nd\x1ee",
    ]
    .iter()
    .map(|text| text.as_bytes().to_vec())
    .collect();
    let long = "N".repeat(127);
    seeds.push(format!("#define {long} 1\n{long} {long}N {long}1\n#include \"{long}x\"").into());
    seeds.push(format!("#include \"{}a.hpp\"xy\n1\x1e2", "./".repeat(61)).into());
    seeds.extend(fixtures("config-replace/bin", &["cpp"])?);
    seeds.extend(fixtures("missions/Tank.Intro", &["ext"])?);
    seeds.extend((1000..1030).map(|n| generate(&mut Rng::new(n))));
    Ok(seeds)
}

/// The first four share a chain of the C++ hash table, which matters to `#undef`.
const NAMES: [&str; 12] = ["A", "P", "_", "n", "B", "f", "g", "h", "x", "y", "FOO", "else"];

fn pick<'a>(rng: &mut Rng, from: &[&'a str]) -> &'a str {
    from[rng.below(from.len())]
}

fn append_tokens(text: &mut String, rng: &mut Rng, count: usize) {
    for _ in 0..count {
        match rng.below(20) {
            0..=6 => text.push_str(pick(rng, &NAMES)),
            7..=9 => {
                // A call, often with a wrong number of arguments.
                text.push_str(pick(rng, &NAMES));
                text.push('(');
                for i in 0..rng.below(4) {
                    text.push_str(if i > 0 { "," } else { "" });
                    let count = rng.below(3);
                    append_tokens(text, rng, count);
                }
                text.push_str(if rng.below(40) == 0 { "" } else { ")" });
            }
            10 => {
                let inner = pick(rng, &["A", "a,b", "// B", "/* B", ")", "(", "#f", "\\"]);
                text.push_str(&format!("\"{inner}\""));
            }
            11 => text.push_str(pick(rng, &["#", "##", "# ", " ## "])),
            12 => text.push_str(pick(rng, &["/* A */", "/**/", "/*\n\n*/", "/", "\\", "//"])),
            13 => text.push_str(pick(rng, &["(", ")", ",", "\"", "\\\n", "\n", "\t", "\r", "\0"])),
            _ => text.push_str(pick(rng, &[" ", " ", "=", ";", "1", "42", "\u{e4}", "{", "a b"])),
        }
        if rng.below(3) == 0 {
            text.push(' ');
        }
    }
}

/// Includes only go to later files, so that they end.
fn append_include(text: &mut String, rng: &mut Rng, file: usize) {
    const FROM_MISSION: [&str; 6] =
        ["a.hpp", "sub/b.hpp", "sub/c.hpp", "c.hpp", "sub/deep.dir/D.hpp", "e.hpp"];
    const FROM_SUB: [&str; 6] = ["", "", "c.hpp", "./c.hpp", "Deep.dir\\d.hpp", "E.HPP"];
    let target = file + rng.below(FROM_MISSION.len() - file);
    let name = match (rng.below(60), file) {
        (0, _) => pick(rng, &["missing.hpp", "sub", "a.hpp ", "b.hpp"]).to_owned(),
        (1..=5, _) => String::new(),
        (6..=15, 0 | 1) => FROM_MISSION[target].replace('/', "\\"),
        (6..=45, 0 | 1) => FROM_MISSION[target].to_owned(),
        (6..=45, 2 | 3) => FROM_SUB[target].to_owned(),
        _ => FILES[target + 1].to_owned(),
    };
    let quotes = if rng.below(3) == 0 { ('<', '>') } else { ('"', '"') };
    text.push_str(&format!("#include {}{name}{}", quotes.0, quotes.1));
}

fn generate(rng: &mut Rng) -> Vec<u8> {
    let files: Vec<String> = (0..FILES.len())
        .map(|file| {
            let lines = if file == 0 { 40 } else { 6 };
            generate_file(rng, file, lines)
        })
        .collect();
    files.join("\x1e").into()
}

fn generate_file(rng: &mut Rng, file: usize, max_lines: usize) -> String {
    let mut text = String::new();
    // Whether an #else can follow, for each conditional.
    let mut open = Vec::new();
    for _ in 0..rng.below(max_lines) + 1 {
        text.push_str(pick(rng, &["", "", "", "\t", " ", "\r"]));
        match rng.below(20) {
            0..=4 => {
                text.push_str(&format!("#define {}", pick(rng, &NAMES)));
                if rng.below(2) == 0 {
                    text.push('(');
                    for i in 0..rng.below(3) {
                        text.push_str(if i > 0 { pick(rng, &[",", ", ", " ,"]) } else { "" });
                        text.push_str(pick(rng, &NAMES[5..11]));
                    }
                    text.push(')');
                }
                text.push_str(pick(rng, &[" ", " ", "  ", "", "\t"]));
                let count = rng.below(5);
                append_tokens(&mut text, rng, count);
            }
            5 => text.push_str(&format!("#undef {}", pick(rng, &NAMES[..11]))),
            6 | 7 => {
                let directive = pick(rng, &["#ifdef", "#ifndef", "#ifdef  ", "#ifndef\t"]);
                text.push_str(&format!("{directive} {}", pick(rng, &NAMES[..11])));
                open.push(true);
            }
            8 if open.last() == Some(&true) => {
                text.push_str("#else");
                open.pop();
                open.push(false);
            }
            8 | 9 if open.pop().is_some() => text.push_str("#endif"),
            10 if file + 1 < FILES.len() => append_include(&mut text, rng, file),
            11 if rng.below(8) == 0 => {
                text.push_str(pick(rng, &["#if A", "# define A", "#", "##", "#else", "#endif"]));
            }
            _ => {
                // Rarely start with a #, which would be a directive.
                text.push_str(if rng.below(20) == 0 { "" } else { "= " });
                let count = rng.below(9);
                append_tokens(&mut text, rng, count);
            }
        }
        text.push_str(pick(rng, &["\n", "\n", "\n", "\r\n", " \n", " // A\n", "\n\n"]));
    }
    for _ in 0..open.len() {
        text.push_str("#endif\n");
    }
    if rng.below(3) == 0 {
        text.pop();
    }
    text
}

fn nested(data: &[u8]) -> Vec<u8> {
    let byte = |i: usize| usize::from(data.get(i).copied().unwrap_or(0));
    let depth = byte(1) | byte(2) << 8;
    match byte(0) % 3 {
        0 => {
            let depth = depth % 12_001;
            let ids: String =
                (1..=depth).map(|i| format!("#define ID{i} (ID{} + 1)\n", i - 1)).collect();
            format!("#define ID0 1\n{ids}idc = ID{depth};\n").into()
        }
        1 => {
            let depth = depth % 4000;
            format!("#define f(x) <x>\n{}1{}", "f(".repeat(depth), ")".repeat(depth)).into()
        }
        _ => chain_of_files(depth % 951),
    }
}

fn chain_of_files(length: usize) -> Vec<u8> {
    let mut files = vec!["#include \"x7.hpp\"\nmain\n".to_owned()];
    files.resize(FILES.len(), String::new());
    files.extend((8..8 + length).map(|i| format!("#include <x{i}.hpp>\n{i}\n")));
    files.push("end".into());
    files.join("\x1e").into()
}

fn hostile(rng: &mut Rng) -> Vec<u8> {
    let deep = 50_000 + rng.below(50_000);
    let shallow = 1 + rng.below(950);
    let medium = 1 + rng.below(4000);
    let chain = |length: usize| -> String {
        (0..length).map(|i| format!("#define m{i} {i} m{}\n", i + 1)).collect()
    };
    let kind = match rng.below(14) {
        // The slowest one; try it less often.
        4 | 5 if rng.below(8) > 0 => 9,
        kind => kind,
    };
    match kind {
        // Endless includes, on their own and two for each.
        0 => "x\n#include \"main.hpp\"\n".into(),
        1 => "#include \"a.hpp\"\n#include \"a.hpp\"\n\x1e#include \"mission/main.hpp\"\n".into(),
        2 => format!("#define f(x) x\n{}1", "f(".repeat(deep)).into(),
        3 => format!("{}m0", chain(deep * 2)).into(),
        // Doubling, with and without output.
        4 | 5 => {
            let end = if rng.below(2) == 0 { "" } else { "text" };
            let levels: String =
                (0..60).map(|i| format!("#define d{i} d{} d{}\n", i + 1, i + 1)).collect();
            format!("{levels}#define d60 {end}\nd0").into()
        }
        6 => format!("#define f(x) x x\n{}y{}", "f(".repeat(60), ")".repeat(60)).into(),
        // Conditionals have no limit in Rust.
        7 => "#ifndef A\n".repeat(deep).into(),
        8 => ["#ifndef A\n1\n".repeat(medium), "2\n#endif\n".repeat(medium)].concat().into(),
        9 => format!("#define f(x) <x>\n{}1{}", "f(".repeat(medium), ")".repeat(medium)).into(),
        10 => format!("{}m0", chain(medium * 3)).into(),
        11 => chain_of_files(shallow),
        // Enough macros to grow the table, once or twice.
        _ => {
            let count = 100 + rng.below(1200);
            let mut text = String::new();
            for _ in 0..count * 2 {
                let i = rng.below(count);
                match rng.below(5) {
                    0 => text.push_str(&format!("#undef m{i}\n")),
                    1 => text.push_str(&format!("m{i}\n")),
                    _ => text.push_str(&format!("#define m{i} {i}\n")),
                }
            }
            (0..count).for_each(|i| text.push_str(&format!("m{i}\n")));
            text.into()
        }
    }
}
