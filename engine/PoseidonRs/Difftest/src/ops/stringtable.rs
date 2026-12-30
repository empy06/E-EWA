use std::fs;
use std::path::Path;

use poseidon_core::path;
use poseidon_core::InStream;
use poseidon_formats::codepage::Codepage;
use poseidon_formats::csv;
use poseidon_formats::fs::Disk;
use poseidon_formats::stringtable::{Languages, Layer, StringTables};

use super::fs::{beside, in_folder, rng_for};
use super::{no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const TABLES: Op =
    Op { name: "stringtable", extension: "txt", seeds: bundles, prepare, run: run_tables };

pub const LANGUAGES: Op =
    Op { name: "languages", extension: "txt", seeds: names, prepare: no_setup, run: run_languages };

/// Starts a line with the name of the file whose contents follow.
const MARKER: &[u8] = b"==> ";

fn bundle(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    files
        .iter()
        .flat_map(|(name, data)| [MARKER, name.as_bytes(), b"\n", data, b"\n"].concat())
        .collect()
}

fn fixture(name: &str) -> anyhow::Result<Vec<u8>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/stringtable");
    Ok(fs::read(root.join(name))?)
}

fn bundles() -> anyhow::Result<Vec<Vec<u8>>> {
    // What to load as which of the files that the actions name.
    let layouts: [&[(&str, &str)]; 9] = [
        &[
            ("stringtable.csv", "stringtable_test.csv"),
            ("campaign.csv", "stringtable_campaign.csv"),
            ("mission1.csv", "stringtable_mission.csv"),
            ("Mission2.csv", "stringtable_datefmt.csv"),
        ],
        &[
            ("stringtable.csv", "stringtable_pair.csv"),
            ("stringtable.utf8.csv", "stringtable_pair.utf8.csv"),
            ("mission1.csv", "stringtable_utf8_wins_first.utf8.csv"),
            ("mission2.csv", "stringtable_utf8_wins_later.csv"),
        ],
        &[
            ("stringtable.csv", "stringtable_shards.csv"),
            ("stringtable_10_legacy.csv", "stringtable_shards_10_legacy.csv"),
            ("stringtable_20_pair.csv", "stringtable_shards_20_pair.csv"),
            ("stringtable_20_pair.utf8.csv", "stringtable_shards_20_pair.utf8.csv"),
            ("STRINGTABLE_30_final.csv", "stringtable_shards_30_final.csv"),
        ],
        &[
            ("stringtable.csv", "stringtable_utf8_wins_later.csv"),
            ("stringtable_a.utf8.csv", "stringtable_utf8_wins_first.utf8.csv"),
            ("stringtable_b.csv", "stringtable_utf8_wins_later.csv"),
            ("mission1.utf8.csv", "stringtable_utf8_wins_first.utf8.csv"),
            ("mission2.csv", "stringtable_utf8_wins_later.csv"),
        ],
        &[
            ("stringtable.csv", "stringtable_package.csv"),
            ("stringtable_mainmenu.utf8.csv", "stringtable_package_mainmenu.utf8.csv"),
            ("campaign.csv", "weapon_modes_lang.csv"),
            ("mission1.csv", "object_names_lang.csv"),
        ],
        &[
            ("stringtable.csv", "stringtable_mp_version_malformed.csv"),
            ("campaign.csv", "stringtable_cp1250.csv"),
            ("mission1.csv", "stringtable_cp1252.csv"),
            ("mission2.csv", "stringtable_ru_cp1251.csv"),
        ],
        // The same names in another case.
        &[
            ("stringtable.csv", "stringtable_ru_cp1251.csv"),
            ("Stringtable.CSV", "stringtable_test.csv"),
            ("stringtable_x.csv", "stringtable_cp1250.csv"),
            ("STRINGTABLE_X.csv", "stringtable_cp1252.csv"),
            ("mission1.UTF8.csv", "stringtable_modern.utf8.csv"),
        ],
        &[
            ("stringtable.csv", "stringtable_credits_cp1250.csv"),
            ("stringtable_1.utf8.csv", "STRINGTABLE_BRIEFING_TITLE.utf8.csv"),
            ("campaign_1.utf8.csv", "stringtable_modern.utf8.csv"),
        ],
        &[("stringtable.utf8.csv", "STRINGTABLE_MAINMENU.utf8.csv")],
    ];
    let mut seeds = Vec::new();
    for layout in layouts {
        let files: Vec<_> = layout
            .iter()
            .map(|&(name, from)| Ok((name, fixture(from)?)))
            .collect::<anyhow::Result<_>>()?;
        seeds.push(bundle(&files));
    }

    let text = |text: &str| text.as_bytes().to_vec();
    // A byte order mark, line ends, comments, repeated and empty keys, missing cells, surplus
    // cells, a NUL, and titles that are empty or repeated.
    seeds.push(bundle(&[
        ("stringtable.csv", text("\u{feff}LANGUAGE,English\nK1,bom\n")),
        ("stringtable_1.utf8.csv", text("\u{feff}\nlanguage,English,Czech\r\nK1,a,č\r\n\r\nK2,b\r\n")),
        ("campaign.csv", text("K0,early\nLANGUAGE,English,French,German\nK1,,,\nk1,again\nK2,a,b,c,d,e\nK3\n,x\ncomment,y\nK4,,f\n")),
        ("mission1.csv", text("LANGUAGE,,English,ENGLISH,French,french,Czech\nK1,none,one,two,three,four,five,six,seven\nK\0a,z,x\0y\nK\0b,w\n")),
        ("mission2.csv", text("LANGUAGE,Klingon,Hungarian\nLANGUAGE,Qapla,Szia\nK1,\"a\nb\",\"c\"\"d\"")),
        ("folder.csv", text("LANGUAGE,English\nK1,file\n")),
    ]));
    seeds.push(bundle(&[
        ("stringtable.csv", text("no header here\nK1,x\n")),
        ("stringtable_.csv", text("LANGUAGE\nK1,x\n")),
        (
            "stringtable_a.csv",
            text("LANGUAGE,Czech,French\nK1,\u{f8},b,c,d\nK2,\"a,b\",\"c,d\",e\n"),
        ),
        ("campaign.csv", Vec::new()),
        ("mission1.csv", text("LANGUAGE,English\n")),
    ]));

    // Random tables with few keys and all kinds of cells.
    let mut rng = Rng::new(11);
    let languages = ["English", "French", "Czech", "Russian", "german", "Klingon", ""];
    let cells: [&[u8]; 12] = [
        b"",
        b"",
        b"plain",
        b"P\xf8\xedli\x9a",
        b"\xcf\xf0\xe8\xe2\xe5\xf2",
        b"\xc4\x8de\xc5\xa1ka",
        b"\"a,b\"",
        b"\"a\nb\"",
        b"caf\xe9",
        b"\"\"",
        b" x ",
        b"\x81",
    ];
    let names = [
        "stringtable.csv",
        "stringtable.utf8.csv",
        "stringtable_a.csv",
        "stringtable_B.utf8.csv",
        "campaign.csv",
        "campaign_a.csv",
        "mission1.csv",
        "mission1.utf8.csv",
        "mission2.csv",
        "Mission2.csv",
    ];
    for _ in 0..4 {
        let mut files = Vec::new();
        for name in names {
            if rng.below(3) == 0 {
                continue;
            }
            let mut data = b"LANGUAGE".to_vec();
            for _ in 0..rng.below(6) {
                data.push(b',');
                data.extend(languages[rng.below(languages.len())].as_bytes());
            }
            for _ in 0..rng.below(12) {
                data.extend(
                    [&b"\nK1"[..], b"\nK2", b"\nk2", b"\nK3", b"\nK4", b"\n"][rng.below(6)],
                );
                for _ in 0..rng.below(8) {
                    data.push(b',');
                    data.extend(cells[rng.below(cells.len())]);
                }
            }
            files.push((name, data));
        }
        seeds.push(bundle(&files));
    }
    Ok(seeds)
}

/// A plain name in the folder, whatever the input says.
fn safe_name(name: &[u8]) -> Vec<u8> {
    let mut name: Vec<u8> =
        name.iter().map(|&b| if b"/\\\0\t".contains(&b) { b'x' } else { b }).take(100).collect();
    if name.iter().all(|&b| b == b'.') {
        name.push(b'x');
    }
    name
}

fn prepare(input: &Path, data: &[u8]) -> anyhow::Result<()> {
    let root = beside(input, ".d");
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir(&root)?;
    // Folders whose names look like tables.
    fs::create_dir(root.join("folder.csv"))?;
    fs::create_dir(root.join("stringtable_folder.csv"))?;

    let mut files: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    for line in data.split_inclusive(|&b| b == b'\n') {
        if let Some(name) = line.strip_prefix(MARKER) {
            files.push((safe_name(name.strip_suffix(b"\n").unwrap_or(name)), Vec::new()));
        } else if let Some((_, contents)) = files.last_mut() {
            contents.extend(line);
        } else {
            files.push((b"stringtable.csv".to_vec(), line.to_vec()));
        }
    }
    let mut keys = vec![b"STR_MISSING".to_vec(), Vec::new(), b"STR".to_vec(), b"K1".to_vec()];
    for (name, contents) in &files {
        let target = root.join(path::from_bytes(name));
        if !target.is_dir() {
            fs::write(target, contents)?;
        }
        for mut row in csv::read_all(&mut InStream::new(contents)) {
            let key = row.swap_remove(0);
            if keys.len() < 40 && !key.iter().any(|b| b"\n\0".contains(b)) {
                keys.push(key.to_ascii_lowercase());
                keys.push(key);
            }
        }
    }
    keys.sort();
    keys.dedup();
    fs::write(beside(input, ".keys"), keys.join(&b'\n'))?;
    fs::write(beside(input, ".actions"), actions(input, &mut rng_for(data))?.join("\n"))?;
    Ok(())
}

fn actions(input: &Path, rng: &mut Rng) -> anyhow::Result<Vec<String>> {
    // Every branch once, then more at random.
    let mut actions: Vec<String> = [
        "load\tglobal\tstringtable.csv\t1",
        "register",
        "language\tEnglish",
        "register",
        "load\tCampaign\t./campaign.csv\t1",
        "load\tmission\tmission1.csv\t1",
        "language\tfrench",
        "load\tmission\tmission2.csv\t1",
        "language\tCzech",
        "language\tczech",
        "language\t",
        "lookup\tstringtable.csv",
        "lookup\tmission1.csv",
    ]
    .map(String::from)
    .into();
    let root = beside(input, ".d").canonicalize()?;
    let root = root.to_str().unwrap_or(".");
    let languages =
        ["English", "French", "GERMAN", "Czech", "Russian", "Polish", "Klingon", "Hungarian"];
    let folders = ["", "", "", "./", ".\\", "folder.csv/../", root];
    let files = [
        "stringtable.csv",
        "STRINGTABLE.CSV",
        "stringtable.utf8.csv",
        "campaign.csv",
        "mission1.csv",
        "mission2.csv",
        "Mission2.csv",
        "stringtable_a.csv",
        "folder.csv",
        "stringtable",
        "missing.csv",
        ".csv",
        "",
    ];
    for _ in 0..10 {
        let mut folder = folders[rng.below(folders.len())].to_string();
        if folder == root {
            folder.push('/');
        }
        let file = format!("{folder}{}", files[rng.below(files.len())]);
        actions.push(match rng.below(12) {
            0..=4 => {
                let layer = ["global", "campaign", "mission", "other"][rng.below(4)];
                format!("load\t{layer}\t{file}\t{}", rng.below(2))
            }
            5..=7 => format!("language\t{}", languages[rng.below(languages.len())]),
            8 | 9 => format!("lookup\t{file}"),
            10 => "register".into(),
            _ => "clear".into(),
        });
    }
    Ok(actions)
}

fn layer(name: &[u8]) -> Option<Layer> {
    [(&b"global"[..], Layer::Global), (b"campaign", Layer::Campaign), (b"mission", Layer::Mission)]
        .into_iter()
        .find_map(|(other, layer)| name.eq_ignore_ascii_case(other).then_some(layer))
}

fn run_tables(input: &Path, _: &[u8], out: &mut Dump) {
    let lines = |suffix| -> Vec<Vec<u8>> {
        let text = fs::read(beside(input, suffix)).expect("written by prepare");
        text.split(|&b| b == b'\n').map(<[u8]>::to_vec).collect()
    };
    let (keys, actions) = (lines(".keys"), lines(".actions"));
    in_folder(&beside(input, ".d"), || run_actions(&keys, &actions, out));
}

fn run_actions(keys: &[Vec<u8>], actions: &[Vec<u8>], out: &mut Dump) {
    let mut tables = StringTables::new(Languages::default(), b"");
    // C++ counts a load into an unknown layer as a change.
    let mut ignored = 0;
    let mut registered = 0;
    for line in actions {
        out.text("action", line);
        let action: Vec<&[u8]> = line.split(|&b| b == b'\t').collect();
        match action[0] {
            b"load" => match layer(action[1]) {
                Some(layer) => tables.load(&Disk, layer, action[2], action[3] == b"1"),
                None => ignored += 1,
            },
            b"language" => {
                // C++ returns true if the language is the current one.
                out.int("result", tables.set_language(&Disk, action[1]).is_ok());
            }
            b"clear" => {
                tables.clear();
                registered = 0;
            }
            b"lookup" => {
                for key in keys {
                    let found = tables.get_from_file(&Disk, action[1], key);
                    out.text("found", &found.unwrap_or_default());
                }
                continue;
            }
            _ => {
                for key in keys {
                    let id = tables.register(key);
                    out.int("id", id.map_or(-1, |id| id as i64));
                    registered += usize::from(id.is_some());
                }
            }
        }
        out.text("language", tables.language());
        out.int("generation", tables.generation() + ignored);
        for key in keys {
            out.text("text", tables.get(key).unwrap_or_default());
            out.text("fallback", tables.get_or(key, b"fallback"));
            for prefix in [&b"@"[..], b"$", b""] {
                out.text("localized", tables.localize(&[prefix, key].concat()));
            }
            out.text("decoded", &tables.decode(key));
        }
        out.text("registered", b"");
        for id in 0..=registered {
            out.text("registered", tables.registered(id).unwrap_or_default());
        }
    }
}

fn names() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(vec![
        "English\nfrench\nITALIAN\nespañol\nDeutsch\nČeština\nPolski\nРусский\nrU\ncz\nFR"
            .as_bytes()
            .to_vec(),
        b"en_US.UTF-8\nfr-FR\nit@euro\nes.\nDE_\ncs\npl\nru_RU\nenx\nde de\nc\n\n?\nKlingon\nHungarian"
            .to_vec(),
    ])
}

fn run_languages(_: &Path, data: &[u8], out: &mut Dump) {
    let languages = Languages::default();
    let index = |codepage| match codepage {
        Codepage::Utf8 => 0,
        Codepage::Cp1252 => 1,
        Codepage::Cp1250 => 2,
        Codepage::Cp1251 => 3,
    };
    for line in data.split(|&b| b == b'\n') {
        let found = languages.find(line);
        let position = languages.iter().position(|language| Some(language) == found);
        out.int("index", position.map_or(-1, |at| at as i64));
        out.text("name", languages.normalize(line, b"English"));
        out.text("fallback", languages.normalize(b"?", line));
        out.int("codepage", index(languages.codepage(line)));
    }
}
