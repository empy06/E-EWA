//! The tables of the game. A lookup while files are being loaded, as from an error message about
//! one of them, finds nothing.

use std::cell::RefCell;
use std::ffi::{c_char, c_void};

use poseidon_formats::stringtable::{Files, Language, Languages, Layer, StringTables};

use crate::fs::text;
use crate::text::codepage;
use crate::{append, send, WriteFn};

pub struct Strings(RefCell<StringTables>);

#[repr(C)]
pub struct ListedLanguage {
    pub(crate) name: *const c_char,
    pub(crate) codepage: i32,
}

/// What the tables need from C++: how to get at files, and the languages.
#[repr(C)]
pub struct Host {
    pub(crate) exists: unsafe extern "C" fn(path: *const u8, size: usize) -> bool,
    pub(crate) read: unsafe extern "C" fn(path: *const u8, size: usize, WriteFn, *mut c_void),
    pub(crate) list: unsafe extern "C" fn(dir: *const u8, size: usize, WriteFn, *mut c_void),
    pub(crate) language: *const c_char,
    pub(crate) languages: *const ListedLanguage,
    pub(crate) language_count: usize,
}

impl Files for Host {
    fn exists(&self, path: &[u8]) -> bool {
        // SAFETY: whoever passes a `Host` promises that its functions can be called.
        unsafe { (self.exists)(path.as_ptr(), path.len()) }
    }

    fn read(&self, path: &[u8]) -> Option<Vec<u8>> {
        let mut data: Vec<u8> = Vec::new();
        // SAFETY: as above; `data` outlives the call.
        unsafe { (self.read)(path.as_ptr(), path.len(), append, (&raw mut data).cast()) };
        Some(data)
    }

    fn list(&self, dir: &[u8]) -> Vec<Vec<u8>> {
        let mut names: Vec<u8> = Vec::new();
        // SAFETY: as above; `names` outlives the call.
        unsafe { (self.list)(dir.as_ptr(), dir.len(), append, (&raw mut names).cast()) };
        names.split_inclusive(|&b| b == 0).map(|name| name[..name.len() - 1].to_vec()).collect()
    }
}

impl Host {
    /// # Safety
    /// The names must be null-terminated, and `languages` readable for `language_count` entries.
    unsafe fn configure(&self, tables: &mut StringTables) {
        let listed = if self.language_count == 0 {
            &[]
        } else {
            // SAFETY: promised by the caller.
            unsafe { std::slice::from_raw_parts(self.languages, self.language_count) }
        };
        let languages = listed.iter().map(|language| Language {
            // SAFETY: promised by the caller.
            name: unsafe { text(language.name) }.to_vec(),
            autonym: Vec::new(),
            code: Vec::new(),
            codepage: codepage(language.codepage),
            locale_aliases: Vec::new(),
        });
        tables.set_languages(Languages::new(languages.collect()));
        // SAFETY: promised by the caller.
        tables.assume_language(unsafe { text(self.language) });
    }
}

#[no_mangle]
pub extern "C" fn prs_strings_new() -> *mut Strings {
    let tables = StringTables::new(Languages::default(), b"");
    Box::into_raw(Box::new(Strings(RefCell::new(tables))))
}

/// # Safety
/// `strings` must come from [`prs_strings_new`] and not be used again.
#[no_mangle]
pub unsafe extern "C" fn prs_strings_free(strings: *mut Strings) {
    // SAFETY: promised by the caller.
    drop(unsafe { Box::from_raw(strings) });
}

/// # Safety
/// `strings` must be valid.
#[no_mangle]
pub unsafe extern "C" fn prs_strings_clear(strings: *const Strings) {
    // SAFETY: promised by the caller.
    unsafe { &*strings }.0.borrow_mut().clear();
}

/// # Safety
/// `strings` and `host` must be valid, and `path` null or null-terminated.
#[no_mangle]
pub unsafe extern "C" fn prs_strings_load(
    strings: *const Strings,
    host: *const Host,
    layer: i32,
    path: *const c_char,
    init: bool,
) {
    let layer = match layer {
        0 => Layer::Global,
        1 => Layer::Campaign,
        _ => Layer::Mission,
    };
    // SAFETY: promised by the caller.
    let (strings, host, path) = unsafe { (&*strings, &*host, text(path)) };
    let mut tables = strings.0.borrow_mut();
    // SAFETY: promised by the caller.
    unsafe { host.configure(&mut tables) };
    tables.load(host, layer, path, init);
}

/// # Safety
/// `strings` and `host` must be valid, and `language` null or null-terminated.
#[no_mangle]
pub unsafe extern "C" fn prs_strings_set_language(
    strings: *const Strings,
    host: *const Host,
    language: *const c_char,
) {
    // SAFETY: promised by the caller.
    let (strings, host, language) = unsafe { (&*strings, &*host, text(language)) };
    let mut tables = strings.0.borrow_mut();
    // SAFETY: promised by the caller.
    unsafe { host.configure(&mut tables) };
    // C++ has checked that the name is not empty.
    let _ = tables.set_language(host, language);
}

/// # Safety
/// `strings` must be valid, and `key` null or null-terminated.
#[no_mangle]
pub unsafe extern "C" fn prs_strings_register(strings: *const Strings, key: *const c_char) -> i32 {
    // SAFETY: promised by the caller.
    let (strings, key) = unsafe { (&*strings, text(key)) };
    let id = strings.0.try_borrow_mut().ok().and_then(|mut tables| tables.register(key));
    id.map_or(-1, |id| id as i32)
}

/// # Safety
/// `strings` must be valid, `key` null or null-terminated, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_strings_get(
    strings: *const Strings,
    key: *const c_char,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    let (strings, key) = unsafe { (&*strings, text(key)) };
    let Ok(tables) = strings.0.try_borrow() else { return false };
    let Some(value) = tables.get(key) else { return false };
    // SAFETY: promised by the caller.
    unsafe { send(value, write, context) };
    true
}

/// # Safety
/// `strings` must be valid, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_strings_registered(
    strings: *const Strings,
    id: i32,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    let Ok(tables) = unsafe { &*strings }.0.try_borrow() else { return false };
    let Some(value) = usize::try_from(id).ok().and_then(|id| tables.registered(id)) else {
        return false;
    };
    // SAFETY: promised by the caller.
    unsafe { send(value, write, context) };
    true
}

/// # Safety
/// `host` must be valid, `path` and `key` null or null-terminated, and `write` callable with
/// `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_strings_get_from_file(
    host: *const Host,
    path: *const c_char,
    key: *const c_char,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    let (host, path, key) = unsafe { (&*host, text(path), text(key)) };
    let mut tables = StringTables::new(Languages::default(), b"");
    // SAFETY: promised by the caller.
    unsafe { host.configure(&mut tables) };
    let value = tables.get_from_file(host, path, key);
    if let Some(value) = &value {
        // SAFETY: promised by the caller.
        unsafe { send(value, write, context) };
    }
    value.is_some()
}
