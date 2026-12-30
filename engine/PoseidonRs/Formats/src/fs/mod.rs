//! Files and folders on disk: `DirScanner`, `DirTree`, `FileOps` and `Utf8Paths` in
//! `engine/Poseidon/IO/Filesystem`, and `_findfirst` from `Foundation/Common/Platform.cpp` as
//! far as `DirTree` uses it.
//!
//! Game data was written for Windows, where the case of a file name does not matter. On other
//! systems a name that does not exist as written is looked up without regard to case. C++ does
//! this in three slightly different ways, which show when a folder has two names that differ
//! only in case: see [`resolve`], [`scan`] and [`delete_tree`]. The functions from `Utf8Paths`
//! ([`list`], [`is_file`], [`read`], [`write`], [`create_dir_all`]) take names exactly as
//! written, backslashes included; [`copy`] and [`repair_permissions`] do not.
//!
//! The order of names in a folder is up to the file system, here as in C++. It is often sorted
//! on Windows and hardly ever on Linux.
//!
//! Left out: `OpenFileUtf8`, which is `fopen`.

#[cfg(test)]
mod tests;

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};

use poseidon_core::path::{from_bytes, local, split_last, to_bytes, MAX_FILE_NAME, SEPARATOR};
use poseidon_core::text::{eq_ignore_case, truncate_to_buf, until_nul};

use crate::stringtable::Files;

/// String tables straight from the disk, without banks and mod folders.
#[derive(Clone, Copy, Debug, Default)]
pub struct Disk;

impl Files for Disk {
    fn exists(&self, path: &[u8]) -> bool {
        exists(path)
    }

    fn read(&self, path: &[u8]) -> Option<Vec<u8>> {
        let mut data = Vec::new();
        open_read(path).ok()?.read_to_end(&mut data).ok()?;
        Some(data)
    }

    fn list(&self, dir: &[u8]) -> Vec<Vec<u8>> {
        scan(dir, None).into_iter().map(|entry| entry.name).collect()
    }
}

fn metadata(path: &[u8]) -> io::Result<Metadata> {
    fs::metadata(from_bytes(path))
}

fn names_in(dir: &[u8]) -> io::Result<impl Iterator<Item = Vec<u8>>> {
    let entries = fs::read_dir(from_bytes(dir))?;
    Ok(entries.map_while(Result::ok).map(|entry| entry.file_name().into_encoded_bytes()))
}

/// Names in `dir` that match `name` without regard to case.
fn names_like<'a>(dir: &[u8], name: &'a [u8]) -> Option<impl Iterator<Item = Vec<u8>> + 'a> {
    Some(names_in(dir).ok()?.filter(move |other| eq_ignore_case(other, name)))
}

/// `snprintf(buf, sizeof(buf), "%s%c%s", ...)` into a path buffer: long paths are cut.
fn join(dir: &[u8], separator: &[u8], name: &[u8]) -> Vec<u8> {
    truncate_to_buf(&[dir, separator, name].concat(), MAX_FILE_NAME).to_vec()
}

/// `ci_resolve_rec`: follow `path` from `base`. If the name as written leads nowhere, others
/// that differ in case are tried.
fn resolve_from(base: &[u8], path: &[u8]) -> Option<Vec<u8>> {
    let Some(start) = path.iter().position(|&b| b != b'/') else { return Some(base.to_vec()) };
    let path = &path[start..];
    let end = path.iter().position(|&b| b == b'/').unwrap_or(path.len());
    let (name, rest) = path.split_at(end);
    let separator: &[u8] = if base.ends_with(b"/") { b"" } else { b"/" };

    let exact = join(base, separator, name);
    if metadata(&exact).is_ok() {
        if let Some(found) = resolve_from(&exact, rest) {
            return Some(found);
        }
    }
    names_like(base, name)?
        .filter(|other| other != name)
        .find_map(|other| resolve_from(&join(base, separator, &other), rest))
}

/// The path as `FileOps` hands it to the system: [`local`], or on Windows as it is.
fn for_system(path: &[u8]) -> Vec<u8> {
    if cfg!(windows) {
        until_nul(path).to_vec()
    } else {
        local(path)
    }
}

/// `ci_resolve_path` in `FileOps_posix.cpp`. Windows finds names in any case by itself.
fn resolve_ignoring_case(path: &[u8]) -> Option<Vec<u8>> {
    if cfg!(windows) {
        return None;
    }
    match path.strip_prefix(b"/") {
        Some(rest) => resolve_from(b"/", rest),
        None => resolve_from(b".", path),
    }
}

/// `ResolveFilePath`: the path under which a file or folder exists, or `None`.
///
/// A path that exists as written is returned with native separators and otherwise unchanged. If
/// not, a relative one comes back with `./` in front, and an empty one as `.`.
///
/// On Windows the path is returned unchanged, but cut to [`MAX_FILE_NAME`].
pub fn resolve(path: &[u8]) -> Option<Vec<u8>> {
    if cfg!(windows) {
        let path = until_nul(path);
        // A link to nothing counts here.
        let exists = !path.is_empty() && fs::symlink_metadata(from_bytes(path)).is_ok();
        return exists.then(|| truncate_to_buf(path, MAX_FILE_NAME).to_vec());
    }
    let path = local(path);
    match metadata(&path) {
        Ok(_) => Some(path),
        Err(error) if error.kind() == ErrorKind::NotFound => resolve_ignoring_case(&path),
        Err(_) => None,
    }
}

/// `FilePathExists`: whether there is a file or folder. True for an empty path on Linux.
pub fn exists(path: &[u8]) -> bool {
    resolve(path).is_some()
}

/// What others may do on Windows while a file is open. Elsewhere nothing is locked.
#[derive(Clone, Copy)]
enum Share {
    Nothing = 0,
    Reading = 1,
}

fn share(options: &mut OpenOptions, share: Share) -> &mut OpenOptions {
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(options, share as u32);
    let _ = share;
    options
}

/// `OpenFileForRead`. On Windows nobody can write to the file while it is open.
pub fn open_read(path: &[u8]) -> io::Result<File> {
    let path = for_system(path);
    let mut options = OpenOptions::new();
    share(options.read(true), Share::Reading);
    match options.open(from_bytes(&path)) {
        Err(error) if error.kind() == ErrorKind::NotFound => {
            options.open(from_bytes(&resolve_ignoring_case(&path).ok_or(error)?))
        }
        result => result,
    }
}

fn open_new(path: &[u8], options: &mut OpenOptions) -> io::Result<File> {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o644);
    options.create(true).open(from_bytes(&for_system(path)))
}

/// `OpenFileForWrite`. Does not look for names in another case. On Windows nobody else can open
/// the file meanwhile.
pub fn open_write(path: &[u8], truncate: bool) -> io::Result<File> {
    open_new(path, share(OpenOptions::new().write(true).truncate(truncate), Share::Nothing))
}

/// `OpenFileForAppend`. Does not look for names in another case. On Windows others can only read
/// the file meanwhile.
pub fn open_append(path: &[u8]) -> io::Result<File> {
    open_new(path, share(OpenOptions::new().append(true), Share::Reading))
}

/// `GetOpenFileSize`, cut to 32 bits as in C++, which returns -1 for `None`.
pub fn open_file_size(file: &File) -> Option<i32> {
    file.metadata().ok().map(|info| info.len() as i32)
}

/// Follow `path` name by name, taking the first match: the name as written if `is_there` accepts
/// it, else the first in the folder that differs only in case. Unlike [`resolve`] this does not
/// turn back.
fn resolve_greedily(path: &[u8], is_there: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
    if cfg!(windows) {
        return Some(path.to_vec());
    }
    let start: &[u8] = if path.starts_with(b"/") { b"/" } else { b"." };
    path.split(|&b| b == b'/').filter(|name| !name.is_empty()).try_fold(
        start.to_vec(),
        |found, name| {
            let exact = join(&found, b"/", name);
            if is_there(&exact) {
                return Some(exact);
            }
            Some(join(&found, b"/", &names_like(&found, name)?.next()?))
        },
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scanned {
    pub name: Vec<u8>,
    /// For a symbolic link to a folder: false, but true on Windows.
    pub is_dir: bool,
}

#[cfg(windows)]
fn has_dir_attribute(entry: &fs::DirEntry) -> bool {
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    entry.metadata().is_ok_and(|info| {
        std::os::windows::fs::MetadataExt::file_attributes(&info) & FILE_ATTRIBUTE_DIRECTORY != 0
    })
}

#[cfg(not(windows))]
fn has_dir_attribute(entry: &fs::DirEntry) -> bool {
    entry.file_type().is_ok_and(|kind| kind.is_dir())
}

/// `DirScanner`: names in `dir`, or nothing if it cannot be read.
///
/// With an extension: names that end in it and are longer, in any case. Only its first 15 bytes
/// count. Without: all names that do not start with a dot. An empty `dir` is the current folder.
///
/// Windows is different: names can start with a dot and consist of the extension only, all of
/// the extension counts, and an empty `dir` is the root of the drive. What C++ also does there
/// is left out: wildcards in the extension, matching the short 8.3 names, and returning names in
/// the code page of the system.
///
/// DIVERGENCE: where a file system does not tell the kind of an entry while listing, C++ calls
/// a symbolic link to a folder a folder. For an extension of just `.` C++ also returns `..`.
pub fn scan(dir: &[u8], extension: Option<&[u8]>) -> Vec<Scanned> {
    let dir = match until_nul(dir) {
        b"" if cfg!(windows) => b"\\",
        dir => dir,
    };
    let entries = match fs::read_dir(from_bytes(dir)) {
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let is_dir = |path: &[u8]| fs::read_dir(from_bytes(path)).is_ok();
            let Some(found) = resolve_greedily(&local(dir), is_dir) else { return Vec::new() };
            fs::read_dir(from_bytes(&found))
        }
        result => result,
    };
    let extension = until_nul(extension.unwrap_or_default());
    let extension = if cfg!(windows) { extension } else { truncate_to_buf(extension, 16) };
    let is_wanted = |name: &[u8]| {
        if cfg!(windows) {
            return name.len() >= extension.len()
                && eq_ignore_case(&name[name.len() - extension.len()..], extension);
        }
        if extension.is_empty() {
            return !name.starts_with(b".");
        }
        name.len() > extension.len()
            && eq_ignore_case(&name[name.len() - extension.len()..], extension)
    };
    entries
        .into_iter()
        .flat_map(|entries| entries.map_while(Result::ok))
        .map(|entry| Scanned {
            name: entry.file_name().into_encoded_bytes(),
            is_dir: has_dir_attribute(&entry),
        })
        .filter(|entry| is_wanted(&entry.name))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: Vec<u8>,
    /// 0 for a folder. `None`, in C++ the highest number, for what is neither file nor folder,
    /// such as a symbolic link to nothing.
    pub size: Option<u64>,
    /// True for a symbolic link to a folder.
    pub is_dir: bool,
}

/// `ListDirectoryEntriesUtf8`: everything in a folder but `.` and `..`, or nothing if it cannot
/// be read.
pub fn list(dir: &[u8]) -> Vec<Listed> {
    let entries = fs::read_dir(from_bytes(until_nul(dir)));
    entries
        .into_iter()
        .flat_map(|entries| entries.map_while(Result::ok))
        .map(|entry| {
            let info = fs::metadata(entry.path()).ok();
            let is_dir = info.as_ref().is_some_and(Metadata::is_dir);
            let size = info.filter(Metadata::is_file).map(|info| info.len());
            Listed {
                name: to_bytes(entry.file_name().as_ref()),
                size: if is_dir { Some(0) } else { size },
                is_dir,
            }
        })
        .collect()
}

/// `FileExistsUtf8`: whether this is a file, not a folder.
pub fn is_file(path: &[u8]) -> bool {
    metadata(until_nul(path)).is_ok_and(|info| info.is_file())
}

/// `ReadFileUtf8`, which returns nothing on failure.
///
/// DIVERGENCE: on Linux C++ throws for a folder, whose size it takes for 2^63 - 1. This is an
/// ordinary failure here.
pub fn read(path: &[u8]) -> io::Result<Vec<u8>> {
    let mut file = File::open(from_bytes(until_nul(path)))?;
    // Files without a size, such as those in /proc, are empty in C++.
    let size = file.seek(SeekFrom::End(0))?;
    file.rewind()?;
    let mut data = Vec::new();
    file.take(size).read_to_end(&mut data)?;
    if data.len() as u64 == size {
        Ok(data)
    } else {
        Err(ErrorKind::UnexpectedEof.into())
    }
}

/// `WriteFileUtf8`: replace a file, creating the folders above it.
///
/// DIVERGENCE: C++ reports success when a small file does not fit on the disk, because it checks
/// before the C++ library writes its buffer. This reports the failure.
pub fn write(path: &[u8], data: &[u8]) -> io::Result<()> {
    let path = until_nul(path);
    // If this fails, so does the next step.
    let _ = create_dir_all(split_last(path).0);
    File::create(from_bytes(path))?.write_all(data)
}

/// `CreateDirectoryUtf8`: create a folder and those above it. Not an error if it exists.
///
/// `std::fs::create_dir_all` does not create `a` for `a/.`, but C++ does.
///
/// DIVERGENCE: the C++ library on Linux refuses to create more than 1000 folders at once.
pub fn create_dir_all(path: &[u8]) -> io::Result<()> {
    let path = until_nul(path);
    let mut missing = Vec::new();
    let mut dir = path;
    while !dir.is_empty() {
        match metadata(dir) {
            Ok(info) if info.is_dir() => break,
            Ok(_) => return Err(ErrorKind::AlreadyExists.into()),
            Err(error) if is_missing(&error) => {}
            Err(error) => return Err(error),
        }
        let (parent, name) = split_last(dir);
        if !matches!(name, b"" | b"." | b"..") {
            missing.push(dir);
        }
        dir = parent;
    }
    for dir in missing.into_iter().rev() {
        match fs::create_dir(from_bytes(dir)) {
            // As after `a/../a`.
            Err(_) if metadata(dir).is_ok_and(|info| info.is_dir()) => {}
            result => result?,
        }
    }
    // Fails for an empty path.
    metadata(path).map(drop)
}

/// What the C++ library takes for a file that does not exist.
fn is_missing(error: &io::Error) -> bool {
    // `ErrorKind::NotADirectory` needs a newer compiler than this crate asks for.
    const ENOTDIR: i32 = 20;
    error.kind() == ErrorKind::NotFound || cfg!(unix) && error.raw_os_error() == Some(ENOTDIR)
}

#[cfg(unix)]
fn is_same_file(a: &Metadata, b: &Metadata, _: &[u8], _: &[u8]) -> bool {
    use std::os::unix::fs::MetadataExt;
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

#[cfg(not(unix))]
fn is_same_file(_: &Metadata, _: &Metadata, a: &[u8], b: &[u8]) -> bool {
    let full = |path| fs::canonicalize(from_bytes(path)).ok();
    full(a) == full(b)
}

/// `CopyFileUtf8`: copy a file and its permissions. Both names may be in another case; the
/// folder of `to` must exist.
pub fn copy(from: &[u8], to: &[u8], fail_if_exists: bool) -> io::Result<()> {
    let (from, to) = (until_nul(from), until_nul(to));
    if from.is_empty() || to.is_empty() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let from = resolve(from).ok_or(ErrorKind::NotFound)?;
    let to = resolve(to).unwrap_or_else(|| {
        let to = local(to);
        let (dir, name) = split_last(&to);
        match Some(dir).filter(|dir| !dir.is_empty()).and_then(resolve) {
            Some(dir) if dir.ends_with(&[SEPARATOR]) => [&dir, name].concat(),
            Some(dir) => [&dir, &[SEPARATOR][..], name].concat(),
            None => to,
        }
    });

    let source = metadata(&from)?;
    if !source.is_file() {
        return Err(ErrorKind::InvalidInput.into());
    }
    if let Ok(target) = metadata(&to) {
        if fail_if_exists || !target.is_file() || is_same_file(&source, &target, &from, &to) {
            return Err(ErrorKind::AlreadyExists.into());
        }
    } else if fail_if_exists && fs::symlink_metadata(from_bytes(&to)).is_ok() {
        // A link to nothing counts as a file here. Otherwise its target is created.
        return Err(ErrorKind::AlreadyExists.into());
    }
    fs::copy(from_bytes(&from), from_bytes(&to)).map(drop)
}

/// `chmod(path, _S_IREAD | _S_IWRITE)`. Follows symbolic links.
fn allow_owner(path: &[u8]) -> io::Result<()> {
    #[cfg(unix)]
    let permissions = std::os::unix::fs::PermissionsExt::from_mode(0o600);
    #[cfg(not(unix))]
    let permissions = {
        let mut permissions = metadata(path)?.permissions();
        // The lint warns of what this does on Unix.
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        permissions
    };
    fs::set_permissions(from_bytes(path), permissions)
}

#[cfg(unix)]
fn is_locked(info: &Metadata) -> bool {
    std::os::unix::fs::PermissionsExt::mode(&info.permissions()) & 0o777 == 0
}

#[cfg(not(unix))]
fn is_locked(_: &Metadata) -> bool {
    false
}

/// `RepairMissingFilePermissionsUtf8`: give the owner access to a file that nobody may access.
/// False if there is no such file.
pub fn repair_permissions(path: &[u8]) -> bool {
    let Some(path) = resolve(path) else { return false };
    metadata(&path)
        .is_ok_and(|info| info.is_file() && (!is_locked(&info) || allow_owner(&path).is_ok()))
}

/// If `path` is a link, delete the link but not what it leads to. Returns `false` if it is not
/// one. Junctions on Windows count, but not the online-only files of OneDrive and the like.
fn delete_link(path: &[u8]) -> bool {
    let path = from_bytes(path);
    let Ok(info) = fs::symlink_metadata(&path) else { return false };
    if !info.is_symlink() {
        return false;
    }
    #[cfg(windows)]
    if std::os::windows::fs::FileTypeExt::is_symlink_dir(&info.file_type()) {
        let _ = fs::remove_dir(path);
        return true;
    }
    let _ = fs::remove_file(path);
    true
}

/// `DeleteDirectoryStructure`: delete what is in a folder, and with `delete_self` the folder.
/// What cannot be deleted stays, without an error.
///
/// Links in it are deleted, but not what they lead to. `path` itself may be a link; then the
/// folder behind it is emptied. It is looked up in any case, but nothing in it is deleted unless
/// the case is right.
pub fn delete_tree(path: &[u8], delete_self: bool) {
    let path = local(path);
    if path.is_empty() {
        return;
    }
    if let Some((dir, names)) = find_all(&path) {
        for name in names {
            let is_dir = metadata(&join(&dir, b"/", &name)).is_ok_and(|info| info.is_dir());
            let inner = join(&path, &[SEPARATOR], &name);
            if delete_link(&inner) {
                continue;
            }
            if !is_dir {
                let _ = allow_owner(&inner);
                let _ = fs::remove_file(from_bytes(&inner));
            } else if inner != path {
                delete_tree(&inner, true);
            }
            // DIVERGENCE: when a path fills the buffer, so that no name fits behind it, C++ calls
            // itself with the same path until no more folders can be opened or the stack is
            // full. That is skipped here.
        }
    }
    if delete_self {
        let _ = allow_owner(&path);
        let _ = fs::remove_dir(from_bytes(&path));
    }
}

/// `_findfirst` for `<path>/*.*`: the folder as it is on disk and the names in it.
///
/// The pattern is cut if the path is very long, so it can match other things.
///
/// DIVERGENCE: if it is cut so far that it is the last name of `path`, C++ expands wildcards in
/// that name. This does not.
fn find_all(path: &[u8]) -> Option<(Vec<u8>, Vec<Vec<u8>>)> {
    let pattern = join(path, &[SEPARATOR], b"*.*");
    let slash = pattern.iter().rposition(|&b| b == SEPARATOR)?;
    let (dir, pattern) = (&pattern[..slash], &pattern[slash + 1..]);
    let dir = resolve_greedily(dir, |path| metadata(path).is_ok())?;
    let is_match = |name: &Vec<u8>| match pattern {
        b"*.*" | b"*" => true,
        b"*." => name.ends_with(b"."),
        _ => eq_ignore_case(name, pattern),
    };
    let names = names_in(&dir).ok()?.filter(is_match).collect();
    Some((dir, names))
}
