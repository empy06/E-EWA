//! Paths are null-terminated; a null pointer counts as an empty path.

use std::ffi::{c_char, c_void, CStr};
use std::fs::File;
use std::io;
use std::mem::ManuallyDrop;

use poseidon_formats::fs;

use crate::{bytes, send, Reply, WriteFn};

/// # Safety
/// `text` must be null or a null-terminated string that stays unchanged for `'a`.
pub(crate) unsafe fn text<'a>(text: *const c_char) -> &'a [u8] {
    if text.is_null() {
        &[]
    } else {
        // SAFETY: promised by the caller.
        unsafe { CStr::from_ptr(text) }.to_bytes()
    }
}

#[cfg(unix)]
fn into_handle(file: File) -> isize {
    std::os::fd::IntoRawFd::into_raw_fd(file) as isize
}

#[cfg(windows)]
fn into_handle(file: File) -> isize {
    std::os::windows::io::IntoRawHandle::into_raw_handle(file) as isize
}

/// # Safety
/// `handle` must be an open file.
#[cfg(unix)]
pub(crate) unsafe fn borrow(handle: isize) -> ManuallyDrop<File> {
    // SAFETY: promised by the caller, who keeps the file: it is not closed here.
    ManuallyDrop::new(unsafe { std::os::fd::FromRawFd::from_raw_fd(handle as i32) })
}

/// # Safety
/// `handle` must be an open file.
#[cfg(windows)]
pub(crate) unsafe fn borrow(handle: isize) -> ManuallyDrop<File> {
    let handle = handle as std::os::windows::io::RawHandle;
    // SAFETY: promised by the caller, who keeps the file: it is not closed here.
    ManuallyDrop::new(unsafe { std::os::windows::io::FromRawHandle::from_raw_handle(handle) })
}

/// `mode`: `r` read, `w` write to an empty file, `+` write over what is there, `a` append.
///
/// # Safety
/// `path` must be null or null-terminated.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_open(path: *const c_char, mode: c_char) -> isize {
    // SAFETY: promised by the caller.
    let path = unsafe { text(path) };
    let file = match mode as u8 {
        b'r' => fs::open_read(path),
        b'w' => fs::open_write(path, true),
        b'+' => fs::open_write(path, false),
        b'a' => fs::open_append(path),
        _ => Err(io::ErrorKind::InvalidInput.into()),
    };
    file.map_or(-1, into_handle)
}

/// # Safety
/// `handle` must be an open file, or -1.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_open_file_size(handle: isize) -> i32 {
    if handle == -1 {
        return -1;
    }
    // SAFETY: promised by the caller.
    fs::open_file_size(unsafe { &borrow(handle) }).unwrap_or(-1)
}

/// # Safety
/// `path` must be null or null-terminated.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_exists(path: *const c_char) -> bool {
    // SAFETY: promised by the caller.
    fs::exists(unsafe { text(path) })
}

/// # Safety
/// `path` must be null or null-terminated, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_resolve(
    path: *const c_char,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    let resolved = fs::resolve(unsafe { text(path) });
    if let Some(resolved) = &resolved {
        // SAFETY: promised by the caller.
        unsafe { send(resolved, write, context) };
    }
    resolved.is_some()
}

/// # Safety
/// `dir` and `extension` must be null or null-terminated, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_scan(
    dir: *const c_char,
    extension: *const c_char,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let (dir, extension) = unsafe { (text(dir), text(extension)) };
    let mut reply = Reply::default();
    reply.list(&fs::scan(dir, Some(extension)), |reply, entry| {
        reply.bytes(&entry.name);
        reply.u32(entry.is_dir.into());
    });
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
}

/// # Safety
/// `dir` must be null or null-terminated, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_list(dir: *const c_char, write: WriteFn, context: *mut c_void) {
    let mut reply = Reply::default();
    // SAFETY: promised by the caller.
    reply.list(&fs::list(unsafe { text(dir) }), |reply, entry| {
        reply.bytes(&entry.name);
        reply.u64(entry.size.unwrap_or(u64::MAX));
        reply.u32(entry.is_dir.into());
    });
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
}

/// # Safety
/// `path` must be null or null-terminated.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_is_file(path: *const c_char) -> bool {
    // SAFETY: promised by the caller.
    fs::is_file(unsafe { text(path) })
}

/// # Safety
/// `path` must be null or null-terminated, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_read(path: *const c_char, write: WriteFn, context: *mut c_void) {
    // SAFETY: promised by the caller.
    if let Ok(data) = fs::read(unsafe { text(path) }) {
        // SAFETY: promised by the caller.
        unsafe { send(&data, write, context) };
    }
}

/// # Safety
/// `path` must be null or null-terminated, and `data` readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_write(path: *const c_char, data: *const u8, size: usize) -> bool {
    // SAFETY: promised by the caller.
    fs::write(unsafe { text(path) }, unsafe { bytes(data, size) }).is_ok()
}

/// # Safety
/// `path` must be null or null-terminated.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_create_dir(path: *const c_char) -> bool {
    // SAFETY: promised by the caller.
    fs::create_dir_all(unsafe { text(path) }).is_ok()
}

/// # Safety
/// `from` and `to` must be null or null-terminated.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_copy(
    from: *const c_char,
    to: *const c_char,
    fail_if_exists: bool,
) -> bool {
    // SAFETY: promised by the caller.
    fs::copy(unsafe { text(from) }, unsafe { text(to) }, fail_if_exists).is_ok()
}

/// # Safety
/// `path` must be null or null-terminated.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_repair_permissions(path: *const c_char) -> bool {
    // SAFETY: promised by the caller.
    fs::repair_permissions(unsafe { text(path) })
}

/// # Safety
/// `path` must be null or null-terminated.
#[no_mangle]
pub unsafe extern "C" fn prs_fs_delete_tree(path: *const c_char, delete_self: bool) {
    // SAFETY: promised by the caller.
    fs::delete_tree(unsafe { text(path) }, delete_self);
}
