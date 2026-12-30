use std::path::PathBuf;

use tempfile::TempDir;

use super::*;

struct Tree(TempDir);

impl Tree {
    /// Names that end in `/` are folders. Files contain their own name.
    fn new(names: &[&str]) -> Self {
        let tree = Self(tempfile::tempdir().unwrap());
        for name in names {
            let path = tree.path(name);
            if name.ends_with('/') {
                fs::create_dir_all(path).unwrap();
            } else {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, name).unwrap();
            }
        }
        tree
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn bytes(&self, name: &str) -> Vec<u8> {
        to_bytes(&self.path(name))
    }

    fn scan(&self, dir: &str, extension: Option<&str>) -> Vec<String> {
        let mut names: Vec<_> = scan(&self.bytes(dir), extension.map(str::as_bytes))
            .into_iter()
            .map(|entry| {
                String::from_utf8(entry.name).unwrap() + if entry.is_dir { "/" } else { "" }
            })
            .collect();
        names.sort();
        names
    }
}

#[test]
fn scan_filters_names() {
    let tree = Tree::new(&["One.pbo", "Two.PBO", ".pbo", ".x.pbo", "readme.txt", "Mission.Eden/"]);
    let (mut banks, mut all) = (vec![], vec![]);
    if cfg!(windows) {
        banks = vec![".pbo"];
        all = vec![".pbo", ".x.pbo"];
    }
    banks.extend([".x.pbo", "One.pbo", "Two.PBO"]);
    all.extend(["Mission.Eden/", "One.pbo", "Two.PBO", "readme.txt"]);
    assert_eq!(tree.scan("", Some(".pbo")), banks);
    assert_eq!(tree.scan("", None), all);
    assert_eq!(tree.scan("", Some("")), tree.scan("", None));
    assert!(tree.scan("missing", None).is_empty());
    assert!(tree.scan("readme.txt", None).is_empty());
}

#[test]
fn open_modes() {
    let tree = Tree::new(&[]);
    let path = tree.bytes("output.txt");
    assert!(!exists(&path));
    open_write(&path, true).unwrap().write_all(b"Alpha").unwrap();
    open_append(&path).unwrap().write_all(b"Beta").unwrap();
    assert_eq!(read(&path).unwrap(), b"AlphaBeta");
    open_write(&path, false).unwrap().write_all(b"Gam").unwrap();
    assert_eq!(read(&path).unwrap(), b"GamhaBeta");
    assert_eq!(open_file_size(&open_read(&path).unwrap()), Some(9));
    assert!(exists(&path));
}

#[test]
fn names_in_other_alphabets() {
    let tree = Tree::new(&[]);
    let mut names = ["BOŽE, TO JE ALE SPOUŠŤ.ogg", "café_naïve.ogg", "привет.ogg", "测试"];
    names.sort_unstable();
    for name in names {
        let path = tree.bytes(&format!("nested/{name}"));
        write(&path, b"og\0\x80\xff").unwrap();
        assert!(is_file(&path) && exists(&path));
        copy(&path, &tree.bytes(name), false).unwrap();
        assert_eq!(read(&tree.bytes(name)).unwrap(), b"og\0\x80\xff");
    }
    let mut listed = list(&tree.bytes("nested"));
    listed.sort_by(|a, b| a.name.cmp(&b.name));
    let expected = names.map(|name| Listed { name: name.into(), size: Some(5), is_dir: false });
    assert_eq!(listed, expected);
}

#[test]
fn folders() {
    let tree = Tree::new(&["file"]);
    let dir = tree.bytes("missions/Všechny vehikly - test.Intro");
    create_dir_all(&dir).unwrap();
    create_dir_all(&dir).unwrap();
    assert!(exists(&dir) && !is_file(&dir));
    assert!(read(&dir).is_err());
    assert!(create_dir_all(b"").is_err());
    assert!(create_dir_all(&tree.bytes("file")).is_err());
    assert!(write(&tree.bytes("file/x"), b"").is_err());
    let entry = |name: &str, size, is_dir| Listed { name: name.into(), size, is_dir };
    let mut listed = list(&tree.bytes(""));
    listed.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(listed, [entry("file", Some(4), false), entry("missions", Some(0), true)]);
}

#[test]
fn copy_refuses_folders_and_itself() {
    let tree = Tree::new(&["a", "b", "dir/"]);
    let path = |name| tree.bytes(name);
    assert!(copy(&path("a"), &path("b"), true).is_err());
    assert!(copy(&path("a"), &path("a"), false).is_err());
    assert!(copy(&path("a"), &path("dir"), false).is_err());
    assert!(copy(&path("dir"), &path("new"), false).is_err());
    assert!(copy(&path("a"), &path("none/new"), false).is_err());
    assert!(copy(b"", &path("b"), false).is_err());
    assert_eq!((read(&path("a")).unwrap(), read(&path("b")).unwrap()), (b"a".into(), b"b".into()));
    copy(&path("a"), &path("b"), false).unwrap();
    copy(&path("a"), &path("c"), true).unwrap();
    assert_eq!((read(&path("b")).unwrap(), read(&path("c")).unwrap()), (b"a".into(), b"a".into()));
}

#[test]
fn delete() {
    let tree = Tree::new(&["root/a.txt", "root/.hidden", "root/sub/deeper/c.txt", "other"]);
    let root = tree.bytes("root");
    delete_tree(b"", true);
    delete_tree(&root, false);
    assert!(exists(&root) && list(&root).is_empty());
    write(&tree.bytes("root/sub/b.txt"), b"").unwrap();
    let mut backslashes = tree.bytes("");
    backslashes.extend(b"\\root\\sub");
    delete_tree(&backslashes, true);
    assert!(list(&root).is_empty());
    delete_tree(&root, true);
    assert_eq!(tree.scan("", None), ["other"]);
}

#[cfg(target_os = "linux")]
mod case_sensitive {
    use std::os::unix::fs::{symlink, PermissionsExt};

    use super::*;

    #[test]
    fn names_in_another_case_are_found() {
        let tree = Tree::new(&["DTA/Config.BIN", "DTA/Abel.PBO"]);
        assert_eq!(resolve(&tree.bytes("dta\\config.bin")), Some(tree.bytes("DTA/Config.BIN")));
        assert_eq!(resolve(&tree.bytes("DTA\\\\Abel.PBO")), Some(tree.bytes("DTA//Abel.PBO")));
        assert_eq!(open_file_size(&open_read(&tree.bytes("dta/config.bin")).unwrap()), Some(14));
        assert_eq!(tree.scan("dta", Some(".pbo")), ["Abel.PBO"]);
        assert!(!exists(&tree.bytes("dta/config.bin/x")) && !exists(&tree.bytes("dta/none")));
    }

    #[test]
    fn only_resolve_turns_back_from_a_wrong_folder() {
        let tree = Tree::new(&["missions/", "Missions/01.ABEL/mission.sqm"]);
        let path = tree.bytes("missions/01.ABEL/mission.sqm");
        assert_eq!(resolve(&path), Some(tree.bytes("Missions/01.ABEL/mission.sqm")));
        assert!(open_read(&path).is_ok());
        assert!(tree.scan("missions/01.abel", None).is_empty());
        assert_eq!(tree.scan("MISSIONS/../Missions/01.abel", None), ["mission.sqm"]);
    }

    #[test]
    fn copy_and_repair_in_another_case() {
        let tree = Tree::new(&["Saved/Missions/save.fps"]);
        let (from, to) = ("Saved/missions/save.fps", "Saved/missions/continue.fps");
        copy(&tree.bytes(from), &tree.bytes(to), false).unwrap();
        let copied = tree.path("Saved/Missions/continue.fps");
        assert_eq!(fs::read(&copied).unwrap(), b"Saved/Missions/save.fps");

        fs::set_permissions(&copied, PermissionsExt::from_mode(0o000)).unwrap();
        assert!(repair_permissions(&tree.bytes(to)));
        assert_eq!(fs::metadata(copied).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!repair_permissions(&tree.bytes("saved")));
        assert!(!repair_permissions(&tree.bytes("none")));
    }

    #[test]
    fn symbolic_links() {
        let tree = Tree::new(&["root/", "other/precious.txt"]);
        symlink("../other", tree.path("root/dir")).unwrap();
        symlink("nowhere", tree.path("root/dangling")).unwrap();
        assert_eq!(tree.scan("root", None), ["dangling", "dir"], "links are not folders");
        let mut listed = list(&tree.bytes("root"));
        listed.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!((listed[0].size, listed[0].is_dir), (None, false));
        assert_eq!((listed[1].size, listed[1].is_dir), (Some(0), true));
        assert!(!exists(&tree.bytes("root/dangling")));

        copy(&tree.bytes("other/precious.txt"), &tree.bytes("root/dangling"), true).unwrap_err();
        symlink("../other/precious.txt", tree.path("root/file")).unwrap();
        delete_tree(&tree.bytes("root"), true);
        assert!(!exists(&tree.bytes("root")));
        let kept = fs::metadata(tree.path("other/precious.txt")).unwrap();
        assert_eq!(kept.permissions().mode() & 0o777, 0o644, "the target keeps its rights too");
    }

    #[test]
    fn paths_that_fill_the_buffer() {
        let tree = Tree::new(&["root/dir/file"]);
        let mut path = tree.bytes("root");
        path.extend(b"/.".repeat(MAX_FILE_NAME));
        for len in 2030..=2060 {
            delete_tree(&path[..len], false);
        }
        assert!(exists(&tree.bytes("root")));
    }
}
