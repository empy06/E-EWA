use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use poseidon_core::{lzss, text, OutStream, SeekDir};

use super::{Cipher, Property, MAGIC_COMPRESSED, MAGIC_ENCRYPTED, MAGIC_PROPERTIES};

/// Extensions the engine stores without compression.
pub const NO_COMPRESS: &[&[u8]] = &[b".pbo", b".ogg", b".wss", b".jpg"];
/// Extensions the engine encrypts when a cipher is given.
pub const ENCRYPT: &[&[u8]] = &[b".p3d", b".bin", b".cpp", b".sqm", b".sqs", b".ext", b".csv"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// Path inside the bank, with backslashes.
    pub name: Vec<u8>,
    /// Unix modification time.
    pub time: i32,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
pub struct PackOptions<'a> {
    pub compress: bool,
    /// Extensions, with the dot, to leave uncompressed.
    pub no_compress: &'a [&'a [u8]],
    pub properties: &'a [Property],
}

impl Default for PackOptions<'_> {
    fn default() -> Self {
        Self { compress: false, no_compress: NO_COMPRESS, properties: &[] }
    }
}

struct Header<'a> {
    name: &'a [u8],
    magic: i32,
    uncompressed_size: i32,
    time: i32,
    length: i32,
}

impl Header<'_> {
    const TERMINATOR: Self =
        Header { name: b"", magic: 0, uncompressed_size: 0, time: 0, length: 0 };

    fn write(&self, out: &mut OutStream) {
        out.write_cstr(self.name);
        // The offset field is always zero; readers compute it.
        for value in [self.magic, self.uncompressed_size, 0, self.time, self.length] {
            out.write_i32(value);
        }
    }
}

fn write_properties(out: &mut OutStream, properties: &[Property]) {
    if properties.is_empty() {
        return;
    }
    Header { magic: MAGIC_PROPERTIES, ..Header::TERMINATOR }.write(out);
    for property in properties {
        out.write_cstr(&property.name);
        out.write_cstr(&property.value);
    }
    out.write_cstr(b"");
}

fn has_extension(name: &[u8], list: &[&[u8]]) -> bool {
    // As in C++, "extension" means from the last dot anywhere, even in a directory name.
    let ext = name.iter().rposition(|&b| b == b'.').map_or(&b""[..], |dot| &name[dot..]);
    list.iter().any(|item| text::eq_ignore_case(item, ext))
}

/// Files in bank order: by name, ignoring case.
fn sorted(files: &[SourceFile]) -> Vec<&SourceFile> {
    let mut files: Vec<_> = files.iter().collect();
    files.sort_by(|a, b| text::cmp_ignore_case(&a.name, &b.name));
    files
}

fn plain_headers<'a>(files: &[&'a SourceFile]) -> Vec<Header<'a>> {
    let mut headers: Vec<_> = files
        .iter()
        .map(|f| Header {
            name: &f.name,
            time: f.time,
            length: size(&f.data),
            ..Header::TERMINATOR
        })
        .collect();
    headers.push(Header::TERMINATOR);
    headers
}

fn size(data: &[u8]) -> i32 {
    data.len() as i32
}

/// Build a bank. The output matches `FileBankManager::Create` byte for byte.
pub fn pack(files: &[SourceFile], options: &PackOptions<'_>) -> Vec<u8> {
    let files = sorted(files);
    let mut headers = plain_headers(&files);
    let mut out = OutStream::new();
    let write_headers = |out: &mut OutStream, headers: &[Header<'_>]| {
        write_properties(out, options.properties);
        headers.iter().for_each(|h| h.write(out));
    };

    write_headers(&mut out, &headers);
    for (header, file) in headers.iter_mut().zip(&files) {
        if options.compress && !has_extension(&file.name, options.no_compress) {
            let start = out.tell();
            lzss::encode(&mut out, &file.data);
            header.magic = MAGIC_COMPRESSED;
            header.uncompressed_size = header.length;
            header.length = (out.tell() - start) as i32;
        } else {
            out.write(&file.data);
        }
    }
    if options.compress {
        // C++ treats the terminator as one more file and marks it compressed too.
        if let Some(terminator) = headers.last_mut() {
            terminator.magic = MAGIC_COMPRESSED;
        }
        out.seek(0, SeekDir::Beg);
        write_headers(&mut out, &headers);
    }
    out.into_bytes()
}

/// Build a bank with encrypted headers, encrypting files whose extension is in `extensions`
/// (all files if `None`). `properties` should include the `encryption` name.
pub fn pack_encrypted(
    files: &[SourceFile],
    cipher: &dyn Cipher,
    properties: &[Property],
    extensions: Option<&[&[u8]]>,
) -> Vec<u8> {
    let files = sorted(files);
    let mut headers = plain_headers(&files);
    let mut data = OutStream::new();
    let terminator = SourceFile { name: Vec::new(), time: 0, data: Vec::new() };
    for (header, file) in headers.iter_mut().zip(files.iter().copied().chain([&terminator])) {
        if extensions.map_or(true, |list| has_extension(&file.name, list)) {
            let start = data.tell();
            cipher.encode(&mut data, &file.data);
            header.magic = MAGIC_ENCRYPTED;
            header.uncompressed_size = header.length;
            header.length = (data.tell() - start) as i32;
        } else {
            data.write(&file.data);
        }
    }

    let mut plain = OutStream::new();
    headers.iter().for_each(|h| h.write(&mut plain));
    let mut encoded = OutStream::new();
    cipher.encode(&mut encoded, plain.as_bytes());

    let mut out = OutStream::new();
    write_properties(&mut out, properties);
    out.write_i32(size(plain.as_bytes()));
    out.write_i32(size(encoded.as_bytes()));
    out.write(encoded.as_bytes());
    out.write(data.as_bytes());
    out.into_bytes()
}

/// Collect the files under `root`, skipping directories whose name starts with a dot.
pub fn scan_dir(root: &Path) -> io::Result<Vec<SourceFile>> {
    fn visit(dir: PathBuf, prefix: &[u8], files: &mut Vec<SourceFile>) -> io::Result<()> {
        for item in fs::read_dir(dir)? {
            let item = item?;
            let file_name = item.file_name();
            let mut name = prefix.to_vec();
            // Backslashes even for a `/` that is part of the name, like CanonicalBankEntryName.
            name.extend(text::replace_byte(file_name.as_encoded_bytes(), b'/', b'\\'));
            // Follows symlinks, like stat().
            let meta = fs::metadata(item.path())?;
            if meta.is_dir() {
                if !file_name.as_encoded_bytes().starts_with(b".") {
                    name.push(b'\\');
                    visit(item.path(), &name, files)?;
                }
                continue;
            }
            let time = meta
                .modified()?
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since_epoch| since_epoch.as_secs() as i32);
            files.push(SourceFile { name, time, data: fs::read(item.path())? });
        }
        Ok(())
    }
    let mut files = Vec::new();
    visit(root.to_path_buf(), b"", &mut files)?;
    Ok(files)
}

pub fn pack_dir(root: &Path, options: &PackOptions<'_>) -> io::Result<Vec<u8>> {
    Ok(pack(&scan_dir(root)?, options))
}
