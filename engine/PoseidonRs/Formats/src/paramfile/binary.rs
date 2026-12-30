//! The binary form (`SerializeBin`): the classes as a tree, with each distinct text stored once,
//! followed by the variables of the evaluator.

use std::collections::HashMap;

use poseidon_core::serialize::{BinLoader, SerializeError};
use poseidon_core::{InStream, OutStream};

use super::hooks::Files;
use super::tree::{AccessMode, ClassId, Node, ParamFile};
use super::value::{Text, Value};
use super::{Messages, ParamError, MAX_DEPTH};

const MAGIC: &[u8; 4] = b"\0raP";
const VERSION: i32 = 4;
/// From this version on, indexes into the table of texts are packed.
const PACKED_INDEXES: i32 = 3;
/// From this version on, counts are packed.
const PACKED_COUNTS: i32 = 4;

// Kinds of entries.
const CLASS: i8 = 0;
const VALUE: i8 = 1;
const ARRAY: i8 = 2;

// Types of values.
const TEXT: u8 = 0;
const FLOAT: u8 = 1;
const INT: u8 = 2;
const NESTED: u8 = 3;

/// A count in a damaged file can be as large as the file, at every level of nesting, and the
/// entries that the file is too short for become empty values.
///
/// DIVERGENCE: C++ creates them all, however much memory that takes. This stops with
/// [`ParamError::TooManyEntries`].
const MAX_PAST_END: usize = 1 << 20;

impl ParamFile {
    /// `ParseBin(const char*)`; see [`Self::load_binary`].
    pub fn load_binary_file(&mut self, name: &[u8], files: &dyn Files) -> Result<(), ParamError> {
        self.set_name(name);
        let Some(data) = files.read(name) else {
            self.clear_entries();
            return Err(ParamError::NotFound);
        };
        self.load_binary(&data)
    }

    /// `ParseBinOrTxt`: a binary file, or else a text file. As in C++, a file that does not
    /// exist is no error, but the old entries are gone.
    pub fn load_file(&mut self, name: &[u8], files: &dyn Files) -> Result<Messages, ParamError> {
        match self.load_binary_file(name, files) {
            Ok(()) => Ok(Messages::new()),
            Err(_) => self.parse_file(name, files),
        }
    }

    /// Replace everything, including the name but not the access mode of the root, with the
    /// content of a binary config.
    ///
    /// After [`ParamError::Binary`] the entries that could be read are there, as in C++, and so
    /// may be a few that could not. After other errors there are none.
    pub fn load_binary(&mut self, data: &[u8]) -> Result<(), ParamError> {
        self.load_from(&mut BinLoader::new(InStream::new(data)))
    }

    /// Like [`Self::load_binary`], but from a stream that may go on after the config.
    pub fn load_from(&mut self, f: &mut BinLoader<'_>) -> Result<(), ParamError> {
        self.load_classes(f)?;
        self.evaluator.load(f);
        f.error().map_or(Ok(()), |e| Err(ParamError::Binary(e)))
    }

    /// `SerializeBin` when loading: everything but the variables, which follow in the stream.
    pub fn load_classes(&mut self, f: &mut BinLoader<'_>) -> Result<(), ParamError> {
        self.clear_entries();
        if !f.version(i32::from_le_bytes(*MAGIC)) {
            f.set_error(SerializeError::BadFileType);
            return Err(ParamError::Binary(SerializeError::BadFileType));
        }
        let version = f.value().unwrap_or(VERSION);
        if version < 2 {
            f.set_error(SerializeError::BadVersion);
            return Err(ParamError::Binary(SerializeError::BadVersion));
        }
        // Errors in the data are kept in `f` while loading carries on, as C++ does.
        let mut loader = Loader { f: &mut *f, file: self, version, texts: Vec::new(), past_end: 0 };
        if let Err(e) = loader.class(ClassId::ROOT, 1) {
            self.clear_entries();
            return Err(e);
        }
        if let Some(e) = f.error() {
            return Err(ParamError::Binary(e));
        }
        self.bind();
        Ok(())
    }

    /// `SaveBin`
    pub fn to_binary(&self) -> Vec<u8> {
        let mut out = OutStream::new();
        self.save_binary(&mut out);
        out.into_bytes()
    }

    /// `SaveBin` into a stream.
    pub fn save_binary(&self, out: &mut OutStream) {
        out.write(MAGIC);
        out.write_i32(VERSION);
        Saver { out, file: self, texts: HashMap::new() }.class(ClassId::ROOT);
        self.evaluator.save(out);
    }
}

struct Loader<'a, 'd, 'f> {
    f: &'a mut BinLoader<'d>,
    file: &'f mut ParamFile,
    version: i32,
    texts: Vec<Vec<u8>>,
    past_end: usize,
}

impl Loader<'_, '_, '_> {
    /// `TransferIndex`. A plain int that is cut off gives `default`.
    fn index(&mut self, packed_since: i32, default: i32) -> i32 {
        if self.version >= packed_since {
            self.packed_int()
        } else {
            self.f.value().unwrap_or(default)
        }
    }

    /// Seven bits per byte, lowest first. Reads nothing and gives 0 once there was an error.
    fn packed_int(&mut self) -> i32 {
        let mut value = 0u32;
        let mut shift = 0;
        while self.f.error().is_none() {
            if self.f.stream.rest() == 0 || shift >= 32 {
                self.f.set_error(SerializeError::FileStructure);
                break;
            }
            let byte = self.f.char() as u8;
            value |= u32::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                break;
            }
            shift += 7;
        }
        value as i32
    }

    /// `TransferString`: an index into the table, with the text itself if it is new. `None` (C++:
    /// string left unchanged) for an index that is out of order.
    fn text(&mut self) -> Option<Vec<u8>> {
        let index = usize::try_from(self.index(PACKED_INDEXES, -1)).ok();
        match index {
            Some(index) if index < self.texts.len() => Some(self.texts[index].clone()),
            Some(index) if index == self.texts.len() => {
                let text = self.f.string();
                self.texts.push(text.clone());
                Some(text)
            }
            _ => {
                self.f.set_error(SerializeError::FileStructure);
                None
            }
        }
    }

    /// Number of entries or elements. Each takes at least a byte, so `None` if there are too few.
    ///
    /// DIVERGENCE: in versions before 4, a class whose count is cut off has a random number of
    /// entries in C++. Here it has none.
    fn count(&mut self) -> Option<usize> {
        let count = usize::try_from(self.index(PACKED_COUNTS, 0)).ok();
        let count = count.filter(|&n| n <= self.f.stream.rest());
        if count.is_none() {
            self.f.set_error(SerializeError::FileStructure);
        }
        count
    }

    fn check_end(&mut self) -> Result<(), ParamError> {
        self.past_end += usize::from(self.f.stream.rest() == 0);
        if self.past_end > MAX_PAST_END {
            return Err(ParamError::TooManyEntries);
        }
        Ok(())
    }

    /// `ParamClass::SerializeBin`
    fn class(&mut self, id: ClassId, depth: usize) -> Result<(), ParamError> {
        if depth > MAX_DEPTH {
            return Err(ParamError::TooDeep);
        }
        if let Some(name) = self.text() {
            self.file.node_mut(id).name = name;
        }
        let base = self.f.string();
        if !base.is_empty() {
            let Some(parent) = self.file.node(id).parent else {
                self.f.set_error(SerializeError::FileStructure);
                return Ok(());
            };
            // This class is not a member of its parent yet. An unknown base is ignored.
            if let Some(at) = self.file.find(parent, &base, true, true, None) {
                let Some(base) = self.file.class_at(at) else {
                    self.f.set_error(SerializeError::FileStructure);
                    return Ok(());
                };
                self.file.node_mut(id).base = Some(base);
            }
        }
        let Some(count) = self.count() else { return Ok(()) };
        for _ in 0..count {
            self.check_end()?;
            let node = match self.f.char() {
                CLASS => {
                    let inner = self.file.new_class(&[], Some(id));
                    self.class(inner, depth + 1)?;
                    Node::Class(inner)
                }
                ARRAY => {
                    let name = self.text().unwrap_or_default();
                    Node::value(name, Value::Array(self.items(depth + 1)?))
                }
                _ => {
                    let kind = self.kind();
                    let name = self.text().unwrap_or_default();
                    let value = self.value(kind);
                    if name == b"access" {
                        self.file.node_mut(id).access = AccessMode(value.int(self.file));
                    }
                    Node::value(name, value)
                }
            };
            self.file.node_mut(id).entries.push(node);
        }
        self.file.class_mut(id).check_inherited_access();
        Ok(())
    }

    /// DIVERGENCE: if the type is cut off, C++ uses whatever is on the stack. This takes text.
    fn kind(&mut self) -> u8 {
        self.f.value().unwrap_or(TEXT)
    }

    /// Unknown types count as text.
    ///
    /// DIVERGENCE: if a number is cut off, C++ leaves the value uninitialised. Here it is 0, as
    /// it is in arrays in C++.
    fn value(&mut self, kind: u8) -> Value {
        match kind {
            FLOAT => Value::Float(self.f.value().unwrap_or(0.0)),
            INT => Value::Int(self.f.value().unwrap_or(0)),
            _ => Value::Text(Text { bytes: self.text().unwrap_or_default(), bound: false }),
        }
    }

    /// `ParamRawArray::SerializeBin`
    fn items(&mut self, depth: usize) -> Result<Vec<Value>, ParamError> {
        if depth > MAX_DEPTH {
            return Err(ParamError::TooDeep);
        }
        let mut items = Vec::new();
        for _ in 0..self.count().unwrap_or(0) {
            self.check_end()?;
            items.push(match self.kind() {
                NESTED => Value::Array(self.items(depth + 1)?),
                kind => self.value(kind),
            });
        }
        Ok(items)
    }
}

struct Saver<'a> {
    out: &'a mut OutStream,
    file: &'a ParamFile,
    texts: HashMap<&'a [u8], u32>,
}

impl<'a> Saver<'a> {
    fn packed_int(&mut self, mut value: u32) {
        while value > 0x7f {
            self.out.put(value as u8 | 0x80);
            value >>= 7;
        }
        self.out.put(value as u8);
    }

    fn text(&mut self, text: &'a [u8]) {
        let next = self.texts.len() as u32;
        let index = *self.texts.entry(text).or_insert(next);
        self.packed_int(index);
        if index == next {
            self.out.write_cstr(text);
        }
    }

    fn class(&mut self, id: ClassId) {
        let file = self.file;
        let node = file.node(id);
        self.text(&node.name);
        self.out.write_cstr(node.base.map_or(b"", |base| &file.node(base).name));
        self.packed_int(node.entries.len() as u32);
        for entry in &node.entries {
            match entry {
                Node::Class(id) => {
                    self.out.put(CLASS as u8);
                    self.class(*id);
                }
                Node::Value { name, value: Value::Array(items), .. } => {
                    self.out.put(ARRAY as u8);
                    self.text(name);
                    self.items(items);
                }
                Node::Value { name, value, .. } => {
                    self.out.put(VALUE as u8);
                    self.out.put(kind(value));
                    self.text(name);
                    self.value(value);
                }
            }
        }
    }

    fn items(&mut self, items: &'a [Value]) {
        self.packed_int(items.len() as u32);
        for item in items {
            self.out.put(kind(item));
            self.value(item);
        }
    }

    fn value(&mut self, value: &'a Value) {
        match value {
            Value::Text(text) => self.text(text.as_bytes()),
            Value::Float(value) => self.out.write(&value.to_le_bytes()),
            Value::Int(value) => self.out.write_i32(*value),
            Value::Array(items) => self.items(items),
        }
    }
}

const fn kind(value: &Value) -> u8 {
    match value {
        Value::Text(_) => TEXT,
        Value::Float(_) => FLOAT,
        Value::Int(_) => INT,
        Value::Array(_) => NESTED,
    }
}
