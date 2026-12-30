use std::path::Path;

use super::Layer::{Campaign, Global, Mission};
use super::*;

/// Files in memory, found by name without regard to case.
struct Folder(Vec<(Vec<u8>, Vec<u8>)>);

impl Folder {
    fn fixtures() -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/stringtable");
        let file = |entry: std::io::Result<std::fs::DirEntry>| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_encoded_bytes();
            (name, std::fs::read(entry.path()).unwrap())
        };
        Self(std::fs::read_dir(dir).unwrap().map(file).collect())
    }

    fn new(files: &[(&str, &[u8])]) -> Self {
        Self(files.iter().map(|&(name, data)| (name.into(), data.into())).collect())
    }
}

impl Files for Folder {
    fn exists(&self, path: &[u8]) -> bool {
        self.read(path).is_some()
    }
    fn read(&self, path: &[u8]) -> Option<Vec<u8>> {
        self.0.iter().find(|(name, _)| eq_ignore_case(name, path)).map(|(_, data)| data.clone())
    }
    fn list(&self, dir: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!(dir, b".");
        self.0.iter().map(|(name, _)| name.clone()).collect()
    }
}

fn load(files: &Folder, language: &str, file: &str) -> StringTables {
    let mut tables = StringTables::new(Languages::default(), language.as_bytes());
    tables.load(files, Global, file.as_bytes(), true);
    tables
}

#[track_caller]
fn has(tables: &StringTables, key: &str, expected: &str) {
    let value = tables.get(key.as_bytes()).unwrap_or_else(|| panic!("no {key}"));
    assert_eq!(String::from_utf8_lossy(value), expected, "{key}");
}

/// Load a fixture in one language and look up one key.
#[track_caller]
fn fixture_has(file: &str, language: &str, key: &str, expected: &str) {
    has(&load(&Folder::fixtures(), language, file), key, expected);
}

#[test]
fn languages_choose_the_column() {
    for (language, hello, goodbye) in [
        ("English", "Hello", "Goodbye"),
        ("Czech", "Ahoj", "Sbohem"),
        ("German", "Hallo", "Auf Wiedersehen"),
    ] {
        fixture_has("stringtable_test.csv", language, "STR_HELLO", hello);
        fixture_has("stringtable_test.csv", language, "STR_GOODBYE", goodbye);
    }
    // An unknown language uses the first column.
    fixture_has("stringtable_test.csv", "Klingon", "STR_HELLO", "Hello");
}

#[test]
fn cells_and_comments() {
    let tables = load(&Folder::fixtures(), "English", "stringtable_test.csv");
    has(&tables, "STR_WEAPON_RIFLE", "Synthetic Rifle");
    has(&tables, "STR_QUOTED", "He said \"hello\"");
    has(&tables, "STR_MULTILINE", "Line one\nLine two");
    assert_eq!(tables.get(b"COMMENT"), None);
    assert_eq!(tables.get(b"str_hello"), None, "keys are case-sensitive");
    assert_eq!(tables.get_or(b"STR_HELLO", b"fb"), b"Hello");
    assert_eq!(tables.get_or(b"STR_DOES_NOT_EXIST", b"fb"), b"fb");
}

#[test]
fn localize_prefixes() {
    let tables = load(&Folder::fixtures(), "English", "stringtable_test.csv");
    for (text, expected) in [
        ("@STR_HELLO", "Hello"),
        ("$STR_HELLO", "Hello"),
        ("@STR_NONE", ""),
        ("$STR_NONE", ""),
        ("STR_HELLO", "STR_HELLO"),
        ("@", ""),
        ("", ""),
        ("$", "$"),
        ("$VAR", "$VAR"),
        ("price $5", "price $5"),
    ] {
        assert_eq!(tables.localize(text.as_bytes()), expected.as_bytes(), "{text}");
    }
}

#[test]
fn registered_texts() {
    let files = Folder::fixtures();
    let mut tables = load(&files, "English", "stringtable_cp1252.csv");
    assert_eq!(tables.register(b"STR_NEVER_REGISTERED_ANYWHERE"), None);
    let greeting = tables.register(b"STR_GREETING").unwrap();
    let ascii = tables.register(b"STR_ASCII").unwrap();
    assert_ne!(tables.register(b"STR_GREETING"), Some(greeting));
    for (language, expected) in [("French", "Bonjour"), ("Spanish", "Hola"), ("English", "Hello")] {
        assert_eq!(tables.set_language(&files, language.as_bytes()), Ok(true));
        assert_eq!(tables.registered(greeting), Some(expected.as_bytes()));
        assert_eq!(tables.registered(ascii), Some(&b"plain"[..]));
    }
    assert_eq!(tables.registered(99999), None);
    tables.clear();
    assert_eq!((tables.registered(greeting), tables.get(b"STR_GREETING")), (None, None));
}

#[test]
fn layers() {
    let files = Folder::new(&[
        ("g.csv", b"LANGUAGE,English\nA,global a\nB,global b\nC,global c\n"),
        ("c.csv", b"LANGUAGE,English\nA,campaign a\nB,campaign b\n"),
        ("m.csv", b"LANGUAGE,English\nA,mission a\n"),
    ]);
    let mut tables = load(&files, "English", "g.csv");
    tables.load(&files, Campaign, b"c.csv", true);
    tables.load(&files, Mission, b"m.csv", true);
    has(&tables, "A", "mission a");
    has(&tables, "B", "campaign b");
    has(&tables, "C", "global c");
    let id = tables.register(b"A").unwrap();
    assert_eq!(tables.registered(id), Some(&b"global a"[..]), "only the global layer");
    tables.load(&files, Mission, b"none.csv", true);
    has(&tables, "A", "campaign a");
}

#[test]
fn set_language_does_not_bring_back_replaced_files() {
    let files = Folder::new(&[
        ("1.csv", b"LANGUAGE,English,German\nA,a1,A1\nB,b1,B1\n"),
        ("2.csv", b"LANGUAGE,English,German\nA,a2,A2\n"),
    ]);
    let mut tables = StringTables::new(Languages::default(), b"English");
    tables.load(&files, Mission, b"1.csv", true);
    tables.load(&files, Mission, b"2.csv", true);
    assert_eq!(tables.get(b"B"), None);
    tables.set_language(&files, b"German").unwrap();
    has(&tables, "A", "A2");
    assert_eq!(tables.get(b"B"), None);
}

#[test]
fn set_language() {
    let files = Folder::fixtures();
    let mut tables = load(&files, "English", "stringtable_cp1252.csv");
    let start = tables.generation();
    assert_eq!(tables.set_language(&files, b""), Err(EmptyLanguage));
    assert_eq!(tables.set_language(&files, b"ENGLISH"), Ok(false));
    assert_eq!((tables.language(), tables.generation()), (&b"English"[..], start));
    has(&tables, "STR_GREETING", "Hello");
    assert_eq!(tables.set_language(&files, b"German"), Ok(true));
    assert_ne!(tables.generation(), start);
    has(&tables, "STR_GREETING", "Grüß Gott");
}

#[test]
fn legacy_encodings() {
    for (file, language, key, expected) in [
        ("stringtable_cp1252.csv", "English", "STR_COPYRIGHT", "© 2026 Fixture Lab"),
        ("stringtable_cp1252.csv", "French", "STR_ACCENT", "café naïve"),
        ("stringtable_cp1252.csv", "Spanish", "STR_ACCENT", "señor"),
        ("stringtable_cp1252.csv", "French", "STR_EURO", "100€"),
        ("stringtable_cp1250.csv", "Czech", "STR_CZECH_CHARS", "čtyři pátů"),
        ("stringtable_cp1250.csv", "Polish", "STR_POLISH", "Cześć"),
        ("stringtable_ru_cp1251.csv", "Russian", "STR_SUNDAY", "Воскресенье"),
        // Czech names in the columns of other languages.
        ("stringtable_credits_cp1250.csv", "English", "STR_CREDITSN01", "Krad Štěpěl"),
        ("stringtable_credits_cp1250.csv", "Czech", "STR_CREDITSN07", "Flar Řekán\\nBuboš Pěcal"),
        ("stringtable_modern.utf8.csv", "English", "STR_COPYRIGHT", "© 2025 Modern"),
        ("stringtable_modern.utf8.csv", "Czech", "STR_COPYRIGHT", "© 2025 Modernní"),
        ("stringtable_modern.utf8.csv", "Russian", "STR_EMOJI", "щит"),
        ("stringtable_pair.csv", "English", "STR_SOURCE", "MODERN (© UTF-8)"),
        ("stringtable_package.csv", "English", "STR_DISP_MAIN_OPT_AUDIO", "Audio"),
        ("stringtable_package.csv", "English", "STR_PACKAGE_BASE_ONLY", "Base package"),
    ] {
        fixture_has(file, language, key, expected);
    }
}

#[test]
fn shards_are_added_in_order() {
    let files = Folder::fixtures();
    let mut tables = load(&files, "English", "stringtable_shards.csv");
    let id = tables.register(b"STR_OVERRIDE_CHAIN").unwrap();
    let keys = ["BASE_ONLY", "LEGACY_ONLY", "PAIR_SOURCE", "UTF8_ONLY", "FINAL_ONLY"];
    for (language, expected, chain) in [
        (
            "English",
            ["Base", "Legacy ©", "utf8 pair ©", "Modern ✓", "Final legacy"],
            "final-thirty",
        ),
        ("Czech", ["Základ", "Žába", "utf8 pár", "Příliš", "Třicet"], "třicet"),
        ("Russian", ["База", "Щит", "utf8 пара", "современный", "Финал"], "тридцать"),
    ] {
        tables.set_language(&files, language.as_bytes()).unwrap();
        for (key, expected) in keys.iter().zip(expected) {
            has(&tables, &format!("STR_{key}"), expected);
        }
        assert_eq!(tables.registered(id), Some(chain.as_bytes()));
    }
}

#[test]
fn utf8_texts_survive_a_later_legacy_file() {
    let files = Folder::fixtures();
    let mut tables = load(&files, "English", "stringtable_utf8_wins_first.utf8.csv");
    tables.load(&files, Global, b"stringtable_utf8_wins_later.csv", false);
    has(&tables, "STR_SHARED", "UTF8 ř");
    has(&tables, "STR_UTF8_ONLY", "Modern only");
    has(&tables, "STR_LEGACY_ONLY", "Legacy only");
}

#[test]
fn get_from_file() {
    let files = Folder::fixtures();
    let get = |language: &str, path: &str, key: &str| {
        let tables = StringTables::new(Languages::default(), language.as_bytes());
        tables
            .get_from_file(&files, path.as_bytes(), key.as_bytes())
            .map(|value| String::from_utf8(value).unwrap())
    };
    let file = "stringtable_test.csv";
    assert_eq!(get("English", file, "STR_HELLO").as_deref(), Some("Hello"));
    assert_eq!(get("German", file, "str_hello").as_deref(), Some("Hallo"));
    assert_eq!(get("Russian", file, "STR_HELLO").as_deref(), Some("Hello"), "falls back");
    assert_eq!(get("English", "stringtable_pair.csv", "STR_SOURCE").unwrap(), "MODERN (© UTF-8)");
    for (path, key) in [(file, "STR_NOT_THERE"), (file, ""), ("", "A"), ("none.csv", "STR_HELLO")] {
        assert_eq!(get("English", path, key), None, "{path} {key}");
    }
}

#[test]
fn unquoted_commas_in_french() {
    let file = "stringtable_mp_version_malformed.csv";
    for (language, expected) in [
        ("English", "English version"),
        // The CSV reader drops the blank after the comma.
        ("French", "French version,server rejected"),
        ("German", "German version"),
        ("Czech", "Czech version"),
    ] {
        fixture_has(file, language, "STR_MSG_MP_VERSION", expected);
    }
}

#[test]
fn damaged_tables() {
    let table = |data: &[u8]| {
        read_table(data, false, b"English", &Languages::default())
            .into_iter()
            .map(|(key, value)| format!("{}={}", key.escape_ascii(), value.escape_ascii()))
            .collect::<Vec<_>>()
    };
    // The first of two rows counts, even without a text, and in any case.
    assert_eq!(table(b"LANGUAGE,English\nA,1\na,2\nB,\nB,3\nC\nD,4"), ["A=1", "D=4"]);
    assert_eq!(table(b"language\nA,1\n"), ["A=1"]);
    assert_eq!(table(b"ignored,row\nLANGUAGE,Czech,english\nA,1,2\n,3,4\n"), ["A=2"]);
    // A NUL ends the text but not the comparison of keys.
    assert_eq!(table(b"LANGUAGE,English\nA\0x,1\nA\0y,2\0z\nB,\0\n"), ["A=1", "A=2", "B="]);
    assert!(table(b"A,1\n").is_empty());
    assert!(table(b"\xef\xbb\xbfLANGUAGE,English\nA,1\n").is_empty(), "byte order mark");
}
