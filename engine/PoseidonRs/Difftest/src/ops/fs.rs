use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};

use poseidon_core::path;
use poseidon_core::text::until_nul;
use poseidon_formats::fs as engine;

use super::{no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const PATH: Op =
    Op { name: "path", extension: "txt", seeds: paths, prepare: no_setup, run: run_path };

pub const NAMES: Op = Op {
    name: "fs_names",
    extension: "seed",
    seeds: numbers,
    prepare: prepare_names,
    run: run_names,
};

pub const CHANGE: Op = Op {
    name: "fs_change",
    extension: "seed",
    seeds: numbers,
    prepare: prepare_change,
    run: run_change,
};

fn paths() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = vec![
        b"a/b\\c\n/\n//\n\\\\server\\x\n/a//b//\na/\n//a\n.\n..\na/..\nC:\\x\n\n".to_vec(),
        [&b"a/b".repeat(900)[..], b"\n", &b"x\\".repeat(1024), b"\nend"].concat(),
    ];
    let mut rng = Rng::new(3);
    let alphabet = b"//\\\\ab..\n\0\xff";
    for size in [30, 300] {
        seeds.push((0..size).map(|_| alphabet[rng.below(alphabet.len())]).collect());
    }
    Ok(seeds)
}

fn run_path(_: &Path, data: &[u8], out: &mut Dump) {
    for line in data.split(|&b| b == b'\n') {
        out.text("local", &path::local(line));
        out.text("native", &path::native_separators(line));
        out.text("bytes", &path::to_bytes(&path::from_bytes(line)));
        let (parent, name) = path::split_last(line);
        out.text("parent", parent);
        out.text("name", name);
    }
}

/// The input bytes only select one of many random trees.
fn numbers() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok((0..8u8).map(|n| vec![n; 8]).collect())
}

pub(super) fn rng_for(data: &[u8]) -> Rng {
    Rng::new(data.iter().fold(1u64, |h, &b| h.wrapping_mul(31).wrapping_add(u64::from(b))))
}

pub(super) fn beside(input: &Path, suffix: &str) -> PathBuf {
    let mut path = input.as_os_str().to_owned();
    path.push(suffix);
    path.into()
}

/// Folders end in `/`; `a -> b` is a symbolic link. Links only lead to places at least one level
/// below the root, so that no path of [`random_path`] leaves the tree.
const TREE: [&[u8]; 34] = [
    b"Data/",
    b"data/",
    b"DATA/",
    b"missions/",
    b"Missions/",
    b"Missions/Demo.Abel/",
    b"Data/Sub.Dir/",
    b"DATA/sub.dir/",
    b".hidden/",
    b"file.pbo/",
    b"file.txt",
    b"FILE.TXT",
    b"empty",
    b".pbo",
    b".x.pbo",
    b"A.PBO",
    b"b.Pbo",
    b"b.pbo.bak",
    b"\xc4\x8d\xc5\xbe.txt",
    b"\xe8\xfe.txt",
    b"back\\slash.txt",
    b"Data/file.txt",
    b"data/File.txt",
    b"Data/Sub.Dir/deep.txt",
    b"DATA/sub.dir/Deep.txt",
    b"missions/demo.abel",
    b"Missions/Demo.Abel/mission.sqm",
    b".hidden/file.txt",
    b"to_file.pbo -> Data/file.txt",
    b"to_dir -> Missions",
    b"Missions/to_dir -> ../Data",
    b"Data/self -> .",
    b"dangling -> nowhere",
    b"loop -> loop",
];

fn make_tree(root: &Path, rng: &mut Rng) -> anyhow::Result<()> {
    if root.exists() {
        fs::remove_dir_all(root)?;
    }
    fs::create_dir(root)?;
    for item in TREE {
        if rng.below(4) == 0 {
            continue;
        }
        let split = item.windows(4).position(|part| part == b" -> ");
        let name = path::from_bytes(split.map_or(item, |at| &item[..at]));
        let target = root.join(&name);
        // An item in a folder that was left out is left out as well.
        if !target.parent().is_some_and(Path::is_dir) || target.symlink_metadata().is_ok() {
            continue;
        }
        if let Some(at) = split {
            symlink(path::from_bytes(&item[at + 4..]), target)?;
        } else if item.ends_with(b"/") {
            fs::create_dir(target)?;
        } else {
            fs::write(&target, if item == b"empty" { b"" } else { item })?;
            let mode = [0o644, 0o600, 0o000, 0o777][rng.below(4)];
            fs::set_permissions(target, fs::Permissions::from_mode(mode))?;
        }
    }
    Ok(())
}

/// A path that stays inside the tree, relative to `root` or to the current folder.
fn random_path(root: &[u8], rng: &mut Rng) -> Vec<u8> {
    const NAMES: [&[u8]; 14] = [
        b"nowhere",
        b"new.txt",
        b"file.txt",
        b"to_dir",
        b"to_file.pbo",
        b"dangling",
        b"self",
        b"Data",
        b"Sub.Dir",
        b"deep.txt",
        b"Missions",
        b"Demo.Abel",
        b"loop",
        b".",
    ];
    let mut path = if rng.below(3) == 0 { [root, b"/"].concat() } else { Vec::new() };
    if rng.below(100) == 0 {
        // About as long as the engine's buffers.
        let dots = (2040 + rng.below(12)).saturating_sub(path.len()) / 2;
        path.extend(b"./".repeat(dots));
    }
    if rng.below(5) == 0 {
        // Something in the tree, exactly.
        let item = TREE[rng.below(TREE.len())];
        let end = item.windows(4).position(|part| part == b" -> ").unwrap_or(item.len());
        path.extend(&item[..end]);
        return path;
    }
    let count = [0, 1, 1, 2, 2, 2, 3, 3, 4, 5][rng.below(10)];
    for i in 0..count {
        if i > 0 {
            path.extend([&b"/"[..], b"/", b"/", b"\\", b"//"][rng.below(5)]);
        }
        let mut name = NAMES[rng.below(NAMES.len())].to_vec();
        match rng.below(6) {
            0 => name.make_ascii_lowercase(),
            1 => name.make_ascii_uppercase(),
            2 => name[0] ^= if name[0].is_ascii_alphabetic() { 0x20 } else { 0 },
            _ => {}
        }
        path.extend(&name);
        if rng.below(10) == 0 && name != b"." {
            path.extend(b"/..");
        }
    }
    // Never a lone separator: that would be the root of the whole disk.
    if !path.is_empty() && rng.below(10) == 0 {
        path.push(b'/');
    }
    path
}

/// Stop unless `path`, relative to the current folder or absolute, is inside `root`, symbolic
/// links included. A second line of defence for the ops that delete and write.
fn assert_inside(root: &Path, path: &[u8]) {
    for path in [path.to_vec(), path::local(path)] {
        let full = root.join(path::from_bytes(&path));
        assert!(full.starts_with(root), "{} is outside", full.display());
        // The part that exists; what follows it can only be created below.
        let real = full.ancestors().find_map(|part| part.canonicalize().ok());
        assert!(real.is_some_and(|real| real.starts_with(root)), "{} leads out", full.display());
    }
}

fn prepare_names(input: &Path, data: &[u8]) -> anyhow::Result<()> {
    let mut rng = rng_for(data);
    let root = beside(input, ".d");
    make_tree(&root, &mut rng)?;
    let root = path::to_bytes(&root.canonicalize()?);
    let mut paths = vec![Vec::new(), b".".to_vec()];
    paths.extend((0..40).map(|_| random_path(&root, &mut rng)));
    fs::write(beside(input, ".paths"), paths.join(&b'\n'))?;
    Ok(())
}

/// Run `work` in another current folder. The ops run one after the other.
pub(super) fn in_folder(dir: &Path, work: impl FnOnce()) {
    let old = std::env::current_dir().expect("the current folder exists");
    std::env::set_current_dir(dir).expect("the folder was just created");
    work();
    std::env::set_current_dir(old).expect("the old folder still exists");
}

fn run_names(input: &Path, _: &[u8], out: &mut Dump) {
    let paths = fs::read(beside(input, ".paths")).expect("written by prepare");
    in_folder(&beside(input, ".d"), || {
        paths.split(|&b| b == b'\n').for_each(|path| dump_names(path, out));
    });
}

fn dump_names(path: &[u8], out: &mut Dump) {
    out.text("path", path);
    out.int("exists", engine::exists(path));
    out.text("resolved", &engine::resolve(path).unwrap_or(b"none".to_vec()));
    let file = engine::open_read(path);
    out.int("open", file.is_ok());
    if let Ok(file) = file {
        out.int("size", engine::open_file_size(&file).unwrap_or(-1));
        let mut data = Vec::new();
        out.int("read", file.take(4096).read_to_end(&mut data).is_ok());
        out.blob("data", &data);
    }
    for extension in [None, Some(&b""[..]), Some(b".pbo"), Some(b"XT"), Some(b".a_long_extension")]
    {
        for entry in engine::scan(path, extension) {
            out.text("name", &entry.name);
            out.int("folder", entry.is_dir);
        }
        out.int("end", 0);
    }
    for entry in engine::list(path) {
        out.text("entry", &entry.name);
        out.int("size", entry.size.map_or(-1, |size| size as i64));
        out.int("folder", entry.is_dir);
    }
    out.int("file", engine::is_file(path));
    out.blob("contents", &engine::read(path).unwrap_or_default());
}

fn prepare_change(input: &Path, data: &[u8]) -> anyhow::Result<()> {
    let roots = [beside(input, ".1.d"), beside(input, ".2.d")];
    for root in &roots {
        make_tree(root, &mut rng_for(data))?;
    }
    let mut rng = Rng::new(rng_for(data).next());
    let actions = [
        "create", "write", "copy", "copy", "copy new", "repair", "repair", "open", "open old",
        "append", "delete", "delete", "empty",
    ];
    let root = path::to_bytes(&roots[0].canonicalize()?);
    let mut lines = Vec::new();
    for _ in 0..12 {
        let action = actions[rng.below(actions.len())].as_bytes();
        let line = [action, &random_path(&root, &mut rng), &random_path(&root, &mut rng)];
        lines.push(line.join(&b'\t'));
    }
    fs::write(beside(input, ".actions"), lines.join(&b'\n'))?;
    Ok(())
}

fn run_change(input: &Path, _: &[u8], out: &mut Dump) {
    let actions = fs::read(beside(input, ".actions")).expect("written by prepare");
    let ours = path::to_bytes(&beside(input, ".2.d").canonicalize().expect("prepared"));
    // C++ may have deleted its own root by now.
    let theirs = [&ours[..ours.len() - 4], b".1.d"].concat();
    in_folder(&beside(input, ".2.d"), || {
        for line in actions.split(|&b| b == b'\n') {
            out.text("action", line);
            let mut parts = line.split(|&b| b == b'\t');
            let action = parts.next().unwrap_or_default();
            let mut path = || {
                let path = parts.next().unwrap_or_default();
                let path = match path.strip_prefix(&theirs[..]) {
                    Some(rest) => [&ours, rest].concat(),
                    None => path.to_vec(),
                };
                assert_inside(&path::from_bytes(&ours), &path);
                path
            };
            out.int("result", change(action, &path(), &path()));
            if !path::from_bytes(&ours).exists() {
                out.int("root deleted", 1);
                break;
            }
            dump_tree(Path::new("."), out);
        }
    });
}

fn change(action: &[u8], a: &[u8], b: &[u8]) -> bool {
    let write =
        |file: std::io::Result<fs::File>| file.and_then(|mut file| file.write_all(b"new")).is_ok();
    match action {
        b"create" => engine::create_dir_all(a).is_ok(),
        b"write" => engine::write(a, b"written").is_ok(),
        b"copy" => engine::copy(a, b, false).is_ok(),
        b"copy new" => engine::copy(a, b, true).is_ok(),
        b"repair" => engine::repair_permissions(a),
        b"open" => write(engine::open_write(a, true)),
        b"open old" => write(engine::open_write(a, false)),
        b"append" => write(engine::open_append(a)),
        _ => {
            engine::delete_tree(until_nul(a), action == b"delete");
            false
        }
    }
}

fn dump_tree(dir: &Path, out: &mut Dump) {
    let mut paths: Vec<_> =
        fs::read_dir(dir).expect("a folder").map(|entry| entry.expect("readable").path()).collect();
    paths.sort_by_key(|path| path::to_bytes(path));
    for path in paths {
        let info = path.symlink_metadata().expect("just listed");
        out.text("path", &path::to_bytes(&path));
        out.int("mode", info.permissions().mode() & 0o7777);
        if info.is_symlink() {
            out.text("link", &path::to_bytes(&fs::read_link(path).expect("a link")));
        } else if info.is_dir() {
            dump_tree(&path, out);
        } else {
            out.blob("data", &fs::read(path).expect("readable"));
        }
    }
}
