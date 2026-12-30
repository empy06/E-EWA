use std::borrow::Cow;
use std::io::Read;

use poseidon_core::{lzss, text, InStream, Keyed, StringMap};

use super::cipher::CipherLookup;
use super::{MAGIC_COMPRESSED, MAGIC_ENCRYPTED, MAGIC_PROPERTIES, MAGIC_STORED};

/// The separator used for entry names in memory. Lookups accept either.
#[cfg(windows)]
const SEPARATORS: (u8, u8) = (b'/', b'\\');
#[cfg(not(windows))]
const SEPARATORS: (u8, u8) = (b'\\', b'/');

const NAME_BUF: usize = 512;
const LOOKUP_BUF: usize = 128;
const PROPERTY_BUF: usize = 1024;
const MAX_HEADER_BYTES: i32 = 64 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// Lowercase, with native separators.
    pub name: Vec<u8>,
    /// How the data is stored; one of the `MAGIC_*` values.
    pub magic: i32,
    pub uncompressed_size: i32,
    /// Offset of the data from the start of the file.
    pub offset: i32,
    pub time: i32,
    /// Stored size of the data.
    pub length: i32,
}

impl Keyed for Entry {
    fn key(&self) -> &[u8] {
        &self.name
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    pub name: Vec<u8>,
    pub value: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BankError {
    /// The encrypted header block has a negative or absurd size.
    HeaderSize,
}

impl std::fmt::Display for BankError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("invalid encrypted header size")
    }
}

impl std::error::Error for BankError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadEntryError {
    NotFound,
    /// The data failed to decompress or decrypt.
    Decode,
    /// No cipher is registered under the bank's `encryption` name.
    UnknownCipher,
    UnknownMagic(i32),
}

impl std::fmt::Display for ReadEntryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => f.write_str("no such file in the bank"),
            Self::Decode => f.write_str("file data is corrupt"),
            Self::UnknownCipher => f.write_str("unknown bank encryption"),
            Self::UnknownMagic(magic) => write!(f, "unknown compression {magic:#010x}"),
        }
    }
}

impl std::error::Error for ReadEntryError {}

/// Where headers come from. C++ reads plain headers through the OS, where a short read uses
/// up what is left, and decrypted headers through `QIStream`, where it does not.
trait HeaderSource {
    fn byte(&mut self) -> Option<u8>;
    /// Zero when four bytes are not available.
    fn int(&mut self) -> i32;
}

/// A file, which ends where it cannot be read.
struct FileCursor<R> {
    file: R,
    pos: u64,
}

impl<R: Read> FileCursor<R> {
    fn take_up_to(&mut self, n: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        // What was read before an error is kept.
        let _ = self.file.by_ref().take(n as u64).read_to_end(&mut bytes);
        self.pos += bytes.len() as u64;
        bytes
    }

    /// NUL-terminated string; bytes that do not fit the C++ buffer are dropped.
    fn property_text(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        while let Some(byte) = self.byte().filter(|&b| b != 0) {
            if out.len() < PROPERTY_BUF - 1 {
                out.push(byte);
            }
        }
        out
    }
}

impl<R: Read> HeaderSource for FileCursor<R> {
    fn byte(&mut self) -> Option<u8> {
        let mut byte = [0];
        self.file.read_exact(&mut byte).ok()?;
        self.pos += 1;
        Some(byte[0])
    }

    fn int(&mut self) -> i32 {
        self.take_up_to(4).try_into().map_or(0, i32::from_le_bytes)
    }
}

impl HeaderSource for InStream<'_> {
    fn byte(&mut self) -> Option<u8> {
        self.get()
    }

    fn int(&mut self) -> i32 {
        let value = self.take_array().map_or(0, i32::from_le_bytes);
        if self.fail() {
            0
        } else {
            value
        }
    }
}

/// `LoadFileInfo`. Running out of data inside the name leaves `magic`, `uncompressed_size`
/// and `time` from the previous entry, which the caller can observe.
fn read_entry(entry: &mut Entry, src: &mut impl HeaderSource) {
    let mut name = Vec::new();
    while name.len() < NAME_BUF - 1 {
        match src.byte() {
            Some(0) => break,
            Some(byte) => name.push(byte),
            None => {
                entry.name.clear();
                entry.offset = 0;
                entry.length = 0;
                return;
            }
        }
    }
    entry.name = text::to_lower(&name);
    entry.magic = src.int();
    entry.uncompressed_size = src.int();
    entry.offset = src.int();
    entry.time = src.int();
    entry.length = src.int();
}

/// What a bank says about its files, which follow it in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Headers {
    /// In file order. A name can occur twice; the later entry counts.
    pub entries: Vec<Entry>,
    pub properties: Vec<Property>,
    /// Where the data of the first file starts.
    pub size: u64,
    /// Where the data of the last file should end.
    pub end: i64,
}

impl Headers {
    /// Read the headers from the start of a bank, which should be buffered. Damaged banks mostly
    /// give fewer entries rather than failing, because the engine tolerates them.
    pub fn read(bank: impl Read, ciphers: CipherLookup<'_>) -> Result<Self, BankError> {
        let mut entries = Vec::new();
        let mut properties = Vec::new();
        let mut src = FileCursor { file: bank, pos: 0 };
        // Running data offset. 64-bit, and truncated to 32 bits when stored, as in C++.
        let mut offset = 0i64;
        let mut entry = Entry::default();

        loop {
            read_entry(&mut entry, &mut src);
            entry.offset = offset as i32;
            offset += i64::from(entry.length);
            if entry.name.is_empty() || !(0..=i64::from(i32::MAX)).contains(&offset) {
                break;
            }
            add(&mut entries, &entry);
        }

        // An empty first entry may introduce properties, followed by the real entries.
        if entries.is_empty()
            && entry.magic == MAGIC_PROPERTIES
            && entry.length == 0
            && entry.time == 0
        {
            loop {
                let name = src.property_text();
                if name.is_empty() {
                    break;
                }
                properties.push(Property { name, value: src.property_text() });
            }
            let cipher_name = find_property(&properties, b"encryption");
            if cipher_name.is_empty() {
                read_entries(&mut entries, &mut entry, &mut offset, &mut src);
            } else {
                let size = src.int();
                let encoded_size = src.int();
                let valid = 0..=MAX_HEADER_BYTES;
                if !valid.contains(&size) || !valid.contains(&encoded_size) {
                    return Err(BankError::HeaderSize);
                }
                let encoded = src.take_up_to(encoded_size as usize);
                if encoded.len() == encoded_size as usize {
                    if let Some(headers) = ciphers(cipher_name)
                        .and_then(|c| c.decode(&mut InStream::new(&encoded), size as usize))
                    {
                        let mut src = InStream::new(&headers);
                        read_entries(&mut entries, &mut entry, &mut offset, &mut src);
                    }
                }
            }
        }

        let size = src.pos;
        for entry in &mut entries {
            entry.offset = (i64::from(entry.offset) + size as i64) as i32;
        }
        Ok(Self { entries, properties, size, end: offset + size as i64 })
    }
}

/// A parsed bank over any byte buffer (a `Vec`, a slice, a memory map).
#[derive(Clone, Debug)]
pub struct Bank<D> {
    data: D,
    entries: StringMap<Entry>,
    properties: Vec<Property>,
}

impl<D: AsRef<[u8]>> Bank<D> {
    /// See [`Headers::read`].
    pub fn parse(data: D, ciphers: CipherLookup<'_>) -> Result<Self, BankError> {
        let headers = Headers::read(data.as_ref(), ciphers)?;
        let mut entries = StringMap::new();
        headers.entries.into_iter().for_each(|entry| {
            entries.insert(entry);
        });
        Ok(Self { data, entries, properties: headers.properties })
    }

    /// Entries in the order the engine's `ForEach` visits them (hash order, not file order).
    /// A name that occurs twice appears once, with the values of the later entry.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn properties(&self) -> &[Property] {
        &self.properties
    }

    /// Value of the first property with this name, ignoring case; empty if absent.
    pub fn property(&self, name: &[u8]) -> &[u8] {
        find_property(&self.properties, name)
    }

    /// Look up a file, ignoring case and separator style. Names are cut to 127 bytes first,
    /// so entries with longer names can never be found.
    pub fn find(&self, name: &[u8]) -> Option<&Entry> {
        let name = text::to_lower(text::truncate_to_buf(name, LOOKUP_BUF));
        self.entries.get(&native_separators(&name))
    }

    pub fn read(
        &self,
        name: &[u8],
        ciphers: CipherLookup<'_>,
    ) -> Result<Cow<'_, [u8]>, ReadEntryError> {
        self.read_entry(self.find(name).ok_or(ReadEntryError::NotFound)?, ciphers)
    }

    /// Contents of an entry. Stored data running past the end of the file is cut short.
    ///
    /// DIVERGENCE: compressed or encrypted data running past the end is also cut short; C++
    /// decodes uninitialised memory there.
    pub fn read_entry(
        &self,
        entry: &Entry,
        ciphers: CipherLookup<'_>,
    ) -> Result<Cow<'_, [u8]>, ReadEntryError> {
        let data = self.data.as_ref();
        let start = usize::try_from(entry.offset).unwrap_or(0).min(data.len());
        let length = usize::try_from(entry.length).unwrap_or(0).min(data.len() - start);
        let raw = &data[start..start + length];
        let size = usize::try_from(entry.uncompressed_size).unwrap_or(0);
        match entry.magic {
            MAGIC_STORED => Ok(Cow::Borrowed(raw)),
            MAGIC_COMPRESSED => lzss::decode(&mut InStream::new(raw), size)
                .map(Cow::Owned)
                .map_err(|_| ReadEntryError::Decode),
            MAGIC_ENCRYPTED => ciphers(self.property(b"encryption"))
                .ok_or(ReadEntryError::UnknownCipher)?
                .decode(&mut InStream::new(raw), size)
                .map(Cow::Owned)
                .ok_or(ReadEntryError::Decode),
            magic => Err(ReadEntryError::UnknownMagic(magic)),
        }
    }
}

fn native_separators(name: &[u8]) -> Vec<u8> {
    text::replace_byte(name, SEPARATORS.0, SEPARATORS.1)
}

fn add(entries: &mut Vec<Entry>, entry: &Entry) {
    entries.push(Entry { name: native_separators(&entry.name), ..entry.clone() });
}

fn read_entries(
    entries: &mut Vec<Entry>,
    entry: &mut Entry,
    offset: &mut i64,
    src: &mut impl HeaderSource,
) {
    loop {
        read_entry(entry, src);
        entry.offset = *offset as i32;
        *offset += i64::from(entry.length);
        if entry.name.is_empty() {
            return;
        }
        add(entries, entry);
    }
}

fn find_property<'a>(properties: &'a [Property], name: &[u8]) -> &'a [u8] {
    properties
        .iter()
        .find(|p| text::eq_ignore_case(&p.name, name))
        .map_or(&[], |p| p.value.as_slice())
}
