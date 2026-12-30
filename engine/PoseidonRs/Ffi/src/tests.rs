use std::ffi::{c_char, CString};

use poseidon_formats::paramfile::ParamFile;
use poseidon_formats::pbo::{self, Property, SourceFile, Xor1024};

use super::*;

fn stream(data: &[u8]) -> Stream {
    Stream { data: data.as_ptr(), size: data.len(), pos: 0, fail: false, eof: false }
}

unsafe extern "C" fn open(
    _: *mut c_void,
    name: *const u8,
    name_size: usize,
    reply: WriteFn,
    reply_context: *mut c_void,
) -> bool {
    // SAFETY: called by prs_preprocess.
    let found = unsafe { bytes(name, name_size) } == b"cfg/a.hpp";
    if found {
        let text = b"#define A 1";
        // SAFETY: as above.
        unsafe { reply(reply_context, text.as_ptr(), text.len()) };
    }
    found
}

#[test]
fn preprocess_through_the_c_interface() {
    let run = |text: &[u8], relative| {
        let name = b"cfg/main.cpp";
        let mut out: Vec<u8> = Vec::new();
        // SAFETY: all pointers come from live buffers of the stated sizes.
        let error = unsafe {
            prs_preprocess(
                name.as_ptr(),
                name.len(),
                text.as_ptr(),
                text.len(),
                relative,
                open,
                std::ptr::null_mut(),
                append,
                (&raw mut out).cast(),
            )
        };
        (error, out)
    };
    let include = b"#include \"a.hpp\"\nx = A;";
    assert_eq!(run(include, true), (0, b"\nx = 1;".to_vec()));
    assert_eq!(run(include, false).0, 1);
    assert_eq!(run(b"#ifdef B\n", true).0, -2);
}

#[test]
fn round_trip_through_the_c_interface() {
    let plain = b"hello hello hello hello";
    let mut packed: Vec<u8> = Vec::new();
    let mut plain_again = [0u8; 23];
    let mut state;
    // SAFETY: all pointers come from live buffers of the stated sizes.
    let ok = unsafe {
        prs_lzss_encode(plain.as_ptr(), plain.len(), append, (&raw mut packed).cast());
        state = stream(&packed);
        prs_lzss_decode(plain_again.as_mut_ptr(), 23, &mut state)
    };
    assert!(ok && !state.fail && !state.eof);
    assert_eq!((state.pos, &plain_again), (packed.len(), plain));
}

/// Calls a function that answers through a [`WriteFn`].
fn reply(call: impl FnOnce(WriteFn, *mut c_void)) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    call(append, (&raw mut out).cast());
    out
}

/// What `Reply` makes of `put`.
fn expected(put: impl FnOnce(&mut Reply)) -> Vec<u8> {
    let mut reply = Reply::default();
    put(&mut reply);
    reply.0
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("poseidon-ffi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn c_path(path: &std::path::Path) -> CString {
    CString::new(path.to_str().unwrap()).unwrap()
}

#[test]
fn csv_rows_leave_the_stream_where_cpp_would() {
    let data = b"a,\"b,c\"\nd";
    let mut state = stream(data);
    let mut row = || {
        let mut more = false;
        // SAFETY: `state` refers to `data`.
        let row = reply(|write, context| more = unsafe { prs_csv_row(&mut state, write, context) });
        (more, row, state.pos, state.eof)
    };
    let two = expected(|r| r.list(&[&b"a"[..], b"b,c"], |r, cell| r.bytes(cell)));
    assert_eq!(row(), (true, two, 8, false));
    assert!(row().0);
    assert!(!row().0);
}

#[test]
fn files_and_folders() {
    let dir = temp_dir("fs");
    let file = c_path(&dir.join("sub/a.txt"));
    let folder = c_path(&dir.join("sub"));
    let missing = c_path(&dir.join("missing"));
    let null = std::ptr::null();
    // SAFETY: all paths are null or null-terminated, and the handle is closed once.
    unsafe {
        assert!(prs_fs_write(file.as_ptr(), b"text".as_ptr(), 4));
        assert_eq!(reply(|write, context| prs_fs_read(file.as_ptr(), write, context)), b"text");
        assert_eq!(
            reply(|write, context| prs_fs_list(folder.as_ptr(), write, context)),
            expected(|r| {
                r.count(1);
                r.bytes(b"a.txt");
                r.u64(4);
                r.u32(0);
            })
        );
        let handle = prs_fs_open(file.as_ptr(), b'r' as c_char);
        assert_eq!(prs_fs_open_file_size(handle), 4);
        // The size did not close the file.
        assert_eq!(prs_fs_open_file_size(handle), 4);
        drop(std::mem::ManuallyDrop::into_inner(crate::fs::borrow(handle)));

        assert_eq!(prs_fs_open(missing.as_ptr(), b'r' as c_char), -1);
        assert_eq!(prs_fs_open_file_size(-1), -1);
        assert!(!prs_fs_is_file(null) && !prs_fs_create_dir(null));
        prs_fs_delete_tree(folder.as_ptr(), true);
        assert!(!prs_fs_exists(folder.as_ptr()));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// XOR1024 under another name, as C++ registers ciphers.
unsafe extern "C" fn decode(
    _: *mut c_void,
    cipher: *const u8,
    cipher_size: usize,
    data: *const u8,
    size: usize,
    plain: *mut u8,
    plain_size: usize,
) -> bool {
    // SAFETY: called by prs_pbo_headers.
    if unsafe { bytes(cipher, cipher_size) } != b"mine" {
        return false;
    }
    let mut ok = false;
    // SAFETY: as above.
    let decoded = reply(|write, context| unsafe {
        ok = prs_xor1024_decode(data, size, plain_size, write, context);
    });
    // SAFETY: `plain` has room for `plain_size` bytes, and that is how many there are.
    unsafe { plain.copy_from_nonoverlapping(decoded.as_ptr(), decoded.len()) };
    ok
}

#[test]
fn encrypted_bank_headers() {
    let property = |value: &str| Property { name: b"encryption".to_vec(), value: value.into() };
    let dir = temp_dir("pbo");
    let headers = |cipher: &str| {
        let files = [SourceFile { name: b"A.sqs".to_vec(), time: 7, data: b"hint".to_vec() }];
        let bank = pbo::pack_encrypted(&files, &Xor1024::default(), &[property(cipher)], None);
        let path = dir.join("bank.pbo");
        std::fs::write(&path, &bank).unwrap();
        // SAFETY: the path is null-terminated, and the handle is closed once.
        let result = reply(|write, context| unsafe {
            let handle = prs_fs_open(c_path(&path).as_ptr(), b'r' as c_char);
            assert!(prs_pbo_headers(handle, decode, std::ptr::null_mut(), write, context));
            drop(std::mem::ManuallyDrop::into_inner(crate::fs::borrow(handle)));
        });
        (result, bank.len())
    };
    let start = |r: &mut Reply, cipher: &[u8]| {
        r.count(1);
        r.bytes(b"encryption");
        r.bytes(cipher);
    };
    let (found, size) = headers("mine");
    let entry = expected(|r| {
        start(r, b"mine");
        r.count(1);
        r.bytes(b"a.sqs");
        for value in [pbo::MAGIC_ENCRYPTED, 4, (size - 1024) as i32, 7, 1024] {
            r.i32(value);
        }
        r.u64((size - 1024) as u64);
        r.u64(size as u64);
    });
    assert_eq!(found, entry);
    // With a cipher that nobody knows there are properties but no files.
    let (found, _) = headers("other");
    let empty = expected(|r| {
        start(r, b"other");
        r.count(0);
    });
    assert!(found.starts_with(&empty));
    std::fs::remove_dir_all(dir).unwrap();
}

unsafe extern "C" fn table_exists(path: *const u8, size: usize) -> bool {
    // SAFETY: called by the string tables.
    unsafe { bytes(path, size) == b"main.csv" }
}

thread_local! {
    static BUSY: std::cell::Cell<*mut Strings> = const { std::cell::Cell::new(std::ptr::null_mut()) };
}

unsafe extern "C" fn read_table(_: *const u8, _: usize, write: WriteFn, context: *mut c_void) {
    // An error message about this file might look up a text.
    let strings = BUSY.get();
    if !strings.is_null() {
        // SAFETY: the test keeps the tables.
        assert!(!unsafe { prs_strings_get(strings, c"HI".as_ptr(), write, context) });
    }
    // SAFETY: called by the string tables.
    unsafe { send(b"LANGUAGE,English,Czech\nHI,hello,p\xf8\n", write, context) };
}

unsafe extern "C" fn list_tables(_: *const u8, _: usize, _: WriteFn, _: *mut c_void) {}

#[test]
fn string_tables() {
    let languages = [
        ListedLanguage { name: c"English".as_ptr(), codepage: 1 },
        ListedLanguage { name: c"Czech".as_ptr(), codepage: 2 },
    ];
    let host = Host {
        exists: table_exists,
        read: read_table,
        list: list_tables,
        language: c"English".as_ptr(),
        languages: languages.as_ptr(),
        language_count: languages.len(),
    };
    // SAFETY: everything stays valid until the tables are freed.
    unsafe {
        let strings = prs_strings_new();
        BUSY.set(strings);
        let get =
            |key: &std::ffi::CStr| reply(|w, c| _ = prs_strings_get(strings, key.as_ptr(), w, c));
        prs_strings_load(strings, &host, 0, c"main.csv".as_ptr(), true);
        assert_eq!(get(c"HI"), b"hello");
        assert_eq!(prs_strings_register(strings, c"HI".as_ptr()), 0);
        assert_eq!(prs_strings_register(strings, c"NO".as_ptr()), -1);
        prs_strings_set_language(strings, &host, c"Czech".as_ptr());
        assert_eq!(get(c"HI"), "př".as_bytes());
        assert_eq!(reply(|w, c| _ = prs_strings_registered(strings, 0, w, c)), "př".as_bytes());
        assert!(!prs_strings_registered(strings, -1, append, std::ptr::null_mut()));
        // This does not use the tables.
        BUSY.set(std::ptr::null_mut());
        let one = reply(|write, context| {
            let (path, key) = (c"main.csv".as_ptr(), c"hi".as_ptr());
            assert!(prs_strings_get_from_file(&host, path, key, write, context));
        });
        assert_eq!(one, b"hello");
        prs_strings_clear(strings);
        assert_eq!(get(c"HI"), b"");
        prs_strings_free(strings);
    }
}

unsafe extern "C" fn evaluate_float(_: *const u8, size: usize) -> f32 {
    size as f32
}

unsafe extern "C" fn evaluate_string(_: *const u8, _: usize, write: WriteFn, context: *mut c_void) {
    // SAFETY: called by the parser.
    unsafe { send(b"2.5", write, context) };
}

unsafe extern "C" fn execute(_: *const u8, _: usize) {}
unsafe extern "C" fn set_constant(_: *const u8, _: usize, _: f32) {}

fn put_config(r: &mut Reply) {
    let int = |r: &mut Reply, value| {
        r.u32(1);
        r.i32(value);
    };
    r.i32(-1); // the root: access, base, entries
    r.count(0);
    r.count(2);
    r.bytes(b"A");
    r.u32(0);
    r.i32(-1);
    r.count(0);
    r.count(1);
    r.bytes(b"x");
    r.u32(2);
    r.floats(&[2.5]);
    r.bytes(b"B");
    r.u32(0);
    r.i32(-1);
    r.count(2); // A is the second class
    r.count(1);
    r.bytes(b"y");
    r.u32(4);
    r.count(2);
    int(r, 1);
    r.u32(4);
    r.count(1);
    r.u32(3);
    r.bytes(b"t");
}

const CONFIG: &[u8] = b"class A { x = __EVAL(1+1.5); }; class B: A { y[] = {1, {\"t\"}}; };";

fn parse(text: &[u8]) -> Vec<u8> {
    let evaluator = EvaluatorFns { evaluate_float, evaluate_string, execute, set_constant };
    // SAFETY: everything outlives the call.
    reply(|write, context| unsafe {
        prs_config_parse(&mut stream(text), c"a.cpp".as_ptr(), -1, &evaluator, write, context);
    })
}

#[test]
fn configs() {
    let good = expected(|r| {
        r.count(0); // messages
        put_config(r);
    });
    assert_eq!(parse(CONFIG), good);
    // After an error there is a message, and what came before it.
    let bad = parse(b"x = 1; class");
    assert_ne!(bad[..4], [0; 4]);

    let mut config = ParamFile::new();
    config.set_name("a.cpp");
    config.parse(b"class A { x = 2.5; }; class B: A { y[] = {1, {\"t\"}}; };").unwrap();
    let mut data = config.to_binary();
    let size = data.len() - 4;
    data.extend(b"rest");
    let mut state = stream(&data);
    // SAFETY: `state` refers to `data`, and the name is null-terminated.
    let load = |state: &mut Stream, write, context| unsafe {
        prs_config_load(state, c"other".as_ptr(), -1, write, context)
    };
    let loaded = reply(|write, context| assert_eq!(load(&mut state, write, context), 0));
    let good = expected(|r| {
        r.bytes(b"a.cpp");
        put_config(r);
    });
    // The variables and what follows are left for the caller.
    assert_eq!((loaded, state.pos), (good, size));
    let mut state = stream(b"text");
    let failed = reply(|write, context| assert_eq!(load(&mut state, write, context), 1));
    assert!(failed.starts_with(&expected(|r| r.bytes(b"other"))));
}
