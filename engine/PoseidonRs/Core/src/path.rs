//! File names as the engine passes them around: bytes with either separator.
//!
//! The parts of `engine/Poseidon/IO/Filesystem/Utf8Paths.cpp` that do not touch the disk, with
//! `LocalPath` and `unixPath` from `Foundation/platform.hpp`.

use std::path::{Path, PathBuf};

use crate::text::truncate_to_buf;

/// `MaxFileName`: the size of the engine's path buffers, including the final NUL.
pub const MAX_FILE_NAME: usize = 2048;

/// `PATH_SEP`
pub const SEPARATOR: u8 = std::path::MAIN_SEPARATOR as u8;

/// `platformPath`: use the separator of this system everywhere.
///
/// On Linux a backslash therefore cannot be part of a name.
pub fn native_separators(path: &[u8]) -> Vec<u8> {
    path.iter().map(|&b| if is_separator(b) { SEPARATOR } else { b }).collect()
}

const fn is_separator(byte: u8) -> bool {
    matches!(byte, b'/' | b'\\')
}

/// `LocalPath`: [`native_separators`] on what fits into a path buffer.
pub fn local(path: &[u8]) -> Vec<u8> {
    native_separators(truncate_to_buf(path, MAX_FILE_NAME))
}

/// `FilesystemPathFromUtf8`. On Unix any bytes are a path.
#[cfg(unix)]
pub fn from_bytes(path: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::OsStr::from_bytes(path).into()
}

/// `FilesystemPathFromUtf8`. Text that is not UTF-8 is read in the code page of the system.
#[cfg(windows)]
pub fn from_bytes(path: &[u8]) -> PathBuf {
    match std::str::from_utf8(path) {
        Ok(path) => path.into(),
        Err(_) => from_system_code_page(path),
    }
}

/// The standard library has no function for this, so it is the one place outside `Ffi` that
/// calls foreign code.
#[cfg(windows)]
#[allow(unsafe_code)]
fn from_system_code_page(text: &[u8]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn MultiByteToWideChar(
            code_page: u32,
            flags: u32,
            text: *const u8,
            text_size: i32,
            wide: *mut u16,
            wide_size: i32,
        ) -> i32;
    }
    const CP_ACP: u32 = 0;

    // No code page gives more than one unit per byte.
    let mut wide = vec![0; text.len()];
    let Ok(size) = i32::try_from(text.len()) else { return PathBuf::new() };
    // SAFETY: both pointers are valid for `size` elements, and the buffers do not overlap.
    let size =
        unsafe { MultiByteToWideChar(CP_ACP, 0, text.as_ptr(), size, wide.as_mut_ptr(), size) };
    wide.truncate(usize::try_from(size).unwrap_or(0));
    std::ffi::OsString::from_wide(&wide).into()
}

/// `FilesystemPathToUtf8`. On Windows a name with an unpaired surrogate gives bytes that are not
/// UTF-8, where C++ gives U+FFFD.
pub fn to_bytes(path: &Path) -> Vec<u8> {
    path.as_os_str().as_encoded_bytes().to_vec()
}

/// `std::filesystem::path::parent_path` and `filename`. `std::path` differs: it ignores a
/// separator at the end, whereas here the last name is empty then.
///
/// Drive letters get no special treatment.
pub fn split_last(path: &[u8]) -> (&[u8], &[u8]) {
    let is_separator = |&b: &u8| b == b'/' || b == SEPARATOR;
    let name = path.iter().rposition(is_separator).map_or(0, |slash| slash + 1);
    let (parent, name) = path.split_at(name);
    // Drop the separators between the two, but keep the root.
    let end = parent.iter().rposition(|b| !is_separator(b)).map_or(0, |last| last + 1);
    match end {
        0 if name.is_empty() => (parent, name),
        0 => (&parent[..parent.len().min(1)], name),
        _ => (&parent[..end], name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separators_and_length() {
        let native = |text: &str| text.replace('/', std::path::MAIN_SEPARATOR_STR).into_bytes();
        assert_eq!(local(b"a\\b/c\0d"), native("a/b/c"));
        assert_eq!(local(&[b'x'; 3000]).len(), 2047);
        assert_eq!(native_separators(b""), b"");
    }

    #[test]
    fn split_like_cpp() {
        for (path, parent, name) in [
            ("a/b.c", "a", "b.c"),
            ("a//b", "a", "b"),
            ("a/b/", "a/b", ""),
            ("a//", "a", ""),
            ("a", "", "a"),
            ("/a", "/", "a"),
            ("//a", "/", "a"),
            ("/", "/", ""),
            ("//", "//", ""),
            ("", "", ""),
        ] {
            let expected = (parent.as_bytes(), name.as_bytes());
            assert_eq!(split_last(path.as_bytes()), expected, "{path}");
        }
    }

    #[test]
    fn round_trip() {
        for name in [&b"BO\xc5\xbdE.ogg"[..], b"a/b", b""] {
            assert_eq!(to_bytes(&from_bytes(name)), name);
        }
        #[cfg(unix)]
        assert_eq!(to_bytes(&from_bytes(b"\xff\\")), b"\xff\\");
        // The same in all Windows code pages for European languages.
        #[cfg(windows)]
        assert_eq!(to_bytes(&from_bytes(b"\xa9 a\\b")), "© a\\b".as_bytes());
    }
}
