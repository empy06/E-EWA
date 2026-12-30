//! Translated texts: `engine/Poseidon/UI/Locale/Stringtable/Stringtable.cpp`.
//!
//! A string table is a CSV file with a `LANGUAGE` row that names the columns and one row per
//! key. Rows above the `LANGUAGE` row are ignored, so a file that starts with a byte order mark
//! has no `LANGUAGE` row and is ignored as a whole.
//!
//! C++ keeps one global set of tables, the global `GLanguage` and `IDS_*` ids; here all of it is
//! a [`StringTables`] that the caller owns. Left out: the language change callbacks
//! ([`StringTables::set_language`] says whether to notify) and `StringtableSystem`, a flag
//! that silences log messages and that the caller has to check before it registers ids.

mod languages;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use poseidon_core::text::{cmp_ignore_case, eq_ignore_case, until_nul};
use poseidon_core::InStream;

use crate::codepage::{self, Codepage};
use crate::csv;

pub use languages::{Language, Languages};

const UTF8_SUFFIX: &[u8] = b".utf8.csv";
const CSV_SUFFIX: &[u8] = b".csv";

/// How string tables get at files. C++ uses `QIFStreamB`, which looks into banks and mod folders
/// before the disk, and `DirScanner`.
pub trait Files {
    fn exists(&self, path: &[u8]) -> bool;
    /// `None` counts as an empty file.
    fn read(&self, path: &[u8]) -> Option<Vec<u8>>;
    /// Names in a folder. The order only matters if two names differ only in case.
    fn list(&self, dir: &[u8]) -> Vec<Vec<u8>>;
}

/// Where a string table applies. Lookups try `Mission` first and `Global` last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Global,
    Campaign,
    Mission,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmptyLanguage;

impl fmt::Display for EmptyLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the name of the language is empty")
    }
}

impl std::error::Error for EmptyLanguage {}

#[derive(Clone, Debug)]
struct Item {
    value: Vec<u8>,
    from_utf8: bool,
}

/// Keys are case-sensitive here, although files may not repeat them in another case.
type Table = HashMap<Vec<u8>, Item>;

#[derive(Clone, Debug)]
struct Registered {
    key: Vec<u8>,
    value: Vec<u8>,
}

/// `StringTable` with `GLanguage` and `GetLanguageGeneration`.
#[derive(Clone, Debug)]
pub struct StringTables {
    languages: Languages,
    language: Vec<u8>,
    global: Table,
    campaign: Table,
    mission: Table,
    registered: Vec<Registered>,
    /// What to load again when the language changes.
    loaded: Vec<(Layer, Vec<u8>)>,
    generation: u32,
}

impl StringTables {
    pub fn new(languages: Languages, language: &[u8]) -> Self {
        Self {
            languages,
            language: until_nul(language).to_vec(),
            global: Table::new(),
            campaign: Table::new(),
            mission: Table::new(),
            registered: Vec::new(),
            loaded: Vec::new(),
            generation: 1,
        }
    }

    pub const fn languages(&self) -> &Languages {
        &self.languages
    }

    /// Replace the supported languages, as a game's `CfgLanguages` does. Affects later loads.
    pub fn set_languages(&mut self, languages: Languages) {
        self.languages = languages;
    }

    /// Assign to `GLanguage`: later loads use this language, but nothing is read again.
    pub fn assume_language(&mut self, language: &[u8]) {
        self.language = until_nul(language).to_vec();
    }

    pub fn language(&self) -> &[u8] {
        &self.language
    }

    /// Changes whenever looked up texts may have changed. Starts at 1.
    pub const fn generation(&self) -> u32 {
        self.generation
    }

    fn changed(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    /// `LoadStringtable`: add the texts of `path` and of the files beside it whose names start
    /// with its name and `_`. `init` empties the layer and forgets its files first.
    ///
    /// For each of them a file that ends in `.utf8.csv` instead of `.csv` is preferred. A file
    /// that does not exist is not an error.
    pub fn load(&mut self, files: &dyn Files, layer: Layer, path: &[u8], init: bool) {
        let path = until_nul(path);
        if init {
            self.layer(layer).clear();
            // Or a change of language would bring their texts back.
            self.loaded.retain(|(l, _)| *l != layer);
        }
        self.add_files(files, layer, path);
        // Ignores case even where file names do not, so of two such files only one is kept.
        if !self.loaded.iter().any(|(l, p)| *l == layer && eq_ignore_case(p, path)) {
            self.loaded.push((layer, path.to_vec()));
        }
        self.changed();
    }

    fn layer(&mut self, layer: Layer) -> &mut Table {
        match layer {
            Layer::Global => &mut self.global,
            Layer::Campaign => &mut self.campaign,
            Layer::Mission => &mut self.mission,
        }
    }

    fn add_files(&mut self, files: &dyn Files, layer: Layer, path: &[u8]) {
        // Keys set by this call, which its later files may replace.
        let mut fresh = HashSet::new();
        for file in files_to_load(files, path) {
            let from_utf8 = has_suffix(&file, UTF8_SUFFIX);
            let data = files.read(&file).unwrap_or_default();
            for (key, value) in read_table(&data, from_utf8, &self.language, &self.languages) {
                let table = self.layer(layer);
                let is_kept = table.get(&key).is_some_and(|old| old.from_utf8)
                    && !from_utf8
                    && !fresh.contains(&key);
                if !is_kept {
                    fresh.insert(key.clone());
                    table.insert(key, Item { value, from_utf8 });
                }
            }
        }
    }

    /// `ClearStringtable`: forget everything but the language.
    pub fn clear(&mut self) {
        self.global.clear();
        self.campaign.clear();
        self.mission.clear();
        self.registered.clear();
        self.loaded.clear();
        self.changed();
    }

    /// `SetLanguage`: read all files again in another language. `false` if it is the current
    /// one; its spelling is not updated then.
    pub fn set_language(
        &mut self,
        files: &dyn Files,
        language: &[u8],
    ) -> Result<bool, EmptyLanguage> {
        let language = until_nul(language);
        if language.is_empty() {
            return Err(EmptyLanguage);
        }
        if eq_ignore_case(language, &self.language) {
            return Ok(false);
        }
        self.language = language.to_vec();
        self.global.clear();
        self.campaign.clear();
        self.mission.clear();
        for (layer, path) in self.loaded.clone() {
            self.add_files(files, layer, &path);
        }
        for item in &mut self.registered {
            // A text missing in the new language stays in the old one.
            if let Some(new) = self.global.get(&item.key) {
                item.value.clone_from(&new.value);
            }
        }
        self.changed();
        Ok(true)
    }

    /// `LocalizeString(const char*)`, which gives "" for `None`.
    pub fn get(&self, key: &[u8]) -> Option<&[u8]> {
        let key = until_nul(key);
        [&self.mission, &self.campaign, &self.global]
            .into_iter()
            .find_map(|table| table.get(key))
            .map(|item| &item.value[..])
    }

    /// `LocalizeStringWithFallback`: `fallback` also replaces an empty text.
    pub fn get_or<'a>(&'a self, key: &[u8], fallback: &'a [u8]) -> &'a [u8] {
        self.get(key).filter(|value| !value.is_empty()).unwrap_or(fallback)
    }

    /// `Localize`: look up a text that starts with `@` or `$STR`, and return others as they are.
    /// A missing key gives an empty text.
    pub fn localize<'a>(&'a self, text: &'a [u8]) -> &'a [u8] {
        match text {
            [b'@', key @ ..] => self.get(key).unwrap_or_default(),
            [b'$', key @ ..] if key.starts_with(b"STR") => self.get(key).unwrap_or_default(),
            _ => until_nul(text),
        }
    }

    /// `DecodeLegacyTextToRString` with the current language: convert text from a config or
    /// script to UTF-8 if it is not.
    pub fn decode(&self, text: &[u8]) -> Vec<u8> {
        codepage::decode(until_nul(text), self.languages.codepage(&self.language))
    }

    /// `RegisterString`: an id for a text of the global layer, or `None` if there is none.
    /// Registering a key again gives another id.
    pub fn register(&mut self, key: &[u8]) -> Option<usize> {
        let key = until_nul(key);
        let value = self.global.get(key)?.value.clone();
        self.registered.push(Registered { key: key.to_vec(), value });
        Some(self.registered.len() - 1)
    }

    /// `LocalizeString(int)`, which gives "" for `None`. The text is that of the time of
    /// registration or of the last change of language, whatever was loaded since.
    pub fn registered(&self, id: usize) -> Option<&[u8]> {
        self.registered.get(id).map(|item| &item.value[..])
    }

    /// `LookupStringtableCsv`: find one text in a file without loading it.
    ///
    /// Unlike [`load`](Self::load) this ignores the case of the key and falls back to English,
    /// and it does not look at files beside `path`.
    pub fn get_from_file(&self, files: &dyn Files, path: &[u8], key: &[u8]) -> Option<Vec<u8>> {
        let (path, key) = (until_nul(path), until_nul(key));
        if path.is_empty() || key.is_empty() {
            return None;
        }
        let path = preferred_variant(files, path);
        if !files.exists(&path) {
            return None;
        }
        let from_utf8 = has_suffix(&path, UTF8_SUFFIX);
        let data = files.read(&path)?;
        let mut rows = Rows::new(&data, from_utf8)?;
        let columns = [rows.column(&self.language), rows.column(b"English")];
        if columns == [None, None] {
            return None;
        }
        let row = rows.find(|row| eq_ignore_case(&row[0], key))?;
        columns.into_iter().flatten().find_map(|column| {
            let value = row.get(column).filter(|value| !value.is_empty())?;
            Some(rows.decode(value, column, &self.languages))
        })
    }
}

/// The rows of one file below its `LANGUAGE` row.
struct Rows<'a> {
    stream: InStream<'a>,
    from_utf8: bool,
    header: Vec<Vec<u8>>,
    /// Old tables have unquoted commas in this column.
    french: Option<usize>,
}

impl<'a> Rows<'a> {
    fn new(data: &'a [u8], from_utf8: bool) -> Option<Self> {
        let mut stream = InStream::new(data);
        let header = std::iter::from_fn(|| csv::read_row(&mut stream))
            .find(|row| eq_ignore_case(&row[0], b"LANGUAGE"))?;
        let mut rows = Self { stream, from_utf8, header, french: None };
        rows.french = rows.column(b"French").filter(|_| !from_utf8);
        Some(rows)
    }

    /// An empty name finds a column without a title, as in C++.
    fn column(&self, language: &[u8]) -> Option<usize> {
        (1..self.header.len()).find(|&column| eq_ignore_case(&self.header[column], language))
    }

    fn decode(&self, value: &[u8], column: usize, languages: &Languages) -> Vec<u8> {
        let codepage =
            if self.from_utf8 { Codepage::Utf8 } else { languages.codepage(&self.header[column]) };
        decode_value(value, codepage)
    }
}

/// Codepage detection sees the whole cell, but an `RString` ends at the first NUL.
fn decode_value(value: &[u8], codepage: Codepage) -> Vec<u8> {
    let mut value = codepage::decode(value, codepage);
    value.truncate(until_nul(&value).len());
    value
}

impl Iterator for Rows<'_> {
    type Item = Vec<Vec<u8>>;

    /// `CsvReadRow` and `MergeSurplusLegacyCsvCells`. A row has at least one cell.
    fn next(&mut self) -> Option<Self::Item> {
        let mut row = csv::read_row(&mut self.stream)?;
        let surplus = row.len().saturating_sub(self.header.len());
        if let Some(french) = self.french.filter(|_| surplus > 0) {
            let merged = row[french..=french + surplus].join(&b',');
            row.splice(french..=french + surplus, [merged]);
        }
        Some(row)
    }
}

/// `StringTableDynamic::Load`: keys and texts in one language. Rows without a text are skipped.
fn read_table(
    data: &[u8],
    from_utf8: bool,
    language: &[u8],
    languages: &Languages,
) -> Vec<(Vec<u8>, Vec<u8>)> {
    let Some(mut rows) = Rows::new(data, from_utf8) else { return Vec::new() };
    let column = rows.column(language);
    let mut seen = HashSet::new();
    let mut table = Vec::new();
    while let Some(row) = rows.next() {
        let key = &row[0];
        if key.is_empty() || eq_ignore_case(key, b"COMMENT") {
            continue;
        }
        // The first of several rows counts, even if it has no text. Case does not matter, but
        // what follows a NUL does.
        if !seen.insert(key.to_ascii_lowercase()) {
            continue;
        }
        // Without the language, use the first column, but not that column's code page.
        let Some(value) = row.get(column.unwrap_or(1)).filter(|value| !value.is_empty()) else {
            continue;
        };
        let value = match column {
            Some(column) => rows.decode(value, column, languages),
            None if from_utf8 => decode_value(value, Codepage::Utf8),
            None => decode_value(value, Codepage::Cp1252),
        };
        table.push((until_nul(key).to_vec(), value));
    }
    table
}

fn has_suffix(path: &[u8], suffix: &[u8]) -> bool {
    path.len() >= suffix.len() && eq_ignore_case(&path[path.len() - suffix.len()..], suffix)
}

/// `path` without `.utf8.csv` or `.csv`, or `None` if it has neither.
fn csv_stem(path: &[u8]) -> Option<&[u8]> {
    [UTF8_SUFFIX, CSV_SUFFIX]
        .into_iter()
        .find(|suffix| has_suffix(path, suffix))
        .map(|suffix| &path[..path.len() - suffix.len()])
}

/// `ResolvePreferredStringtableVariant`: the `.utf8.csv` file for a `.csv` file if there is one.
fn preferred_variant(files: &dyn Files, path: &[u8]) -> Vec<u8> {
    if !has_suffix(path, UTF8_SUFFIX) {
        if let Some(stem) = csv_stem(path) {
            let variant = [stem, UTF8_SUFFIX].concat();
            if files.exists(&variant) {
                return variant;
            }
        }
    }
    path.to_vec()
}

/// `ResolveStringtableLoadList`: the file itself, then those that add to it, sorted by name.
fn files_to_load(files: &dyn Files, path: &[u8]) -> Vec<Vec<u8>> {
    if path.is_empty() {
        return Vec::new();
    }
    let base = preferred_variant(files, path);
    let mut found = Vec::new();
    if files.exists(&base) {
        found.push(base);
    }

    let (dir, name) = match path.iter().rposition(|b| b"/\\".contains(b)) {
        Some(slash) => (&path[..slash], &path[slash + 1..]),
        None => (&b"."[..], path),
    };
    let Some(stem) = csv_stem(name) else { return found };
    let prefix = [&stem.to_ascii_lowercase()[..], b"_"].concat();
    let mut shards: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
    for leaf in files.list(dir) {
        let Some(shard) = csv_stem(&leaf).map(<[u8]>::to_ascii_lowercase) else { continue };
        if !leaf.to_ascii_lowercase().starts_with(&prefix) {
            continue;
        }
        let file = if dir == b"." { leaf } else { [dir, b"/", &leaf].concat() };
        let file = preferred_variant(files, &file);
        if !files.exists(&file) {
            continue;
        }
        let is_better = shards.get(&shard).map_or(true, |old| {
            match (has_suffix(&file, UTF8_SUFFIX), has_suffix(old, UTF8_SUFFIX)) {
                (true, false) => true,
                (false, true) => false,
                _ => cmp_ignore_case(&file, old).is_lt(),
            }
        });
        if is_better {
            shards.insert(shard, file);
        }
    }
    found.extend(shards.into_values());
    found
}
