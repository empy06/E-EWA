use poseidon_core::math::{Matrix3, Vector3};

use super::{decode_count_fits, Compression, Id, Kind, Names, Problem, Rotation, Value};

/// `Get` of `NetworkMessageRaw`. What cannot be read gives `None` and leaves the position where it
/// was, or after the numbers that could be read.
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    /// There is no NUL from here to the end, so it is not looked for again.
    no_nul_from: usize,
    pub problems: Vec<Problem>,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8], pos: usize) -> Self {
        Self::resume(data, pos, usize::MAX)
    }

    /// Goes on where another reader of `data` stopped, with its [`Self::no_nul_from`].
    pub fn resume(data: &'a [u8], pos: usize, no_nul_from: usize) -> Self {
        Self { data, pos: pos.min(data.len()), no_nul_from, problems: Vec::new() }
    }

    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn no_nul_from(&self) -> usize {
        self.no_nul_from
    }

    fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    #[inline]
    fn take(&mut self, size: usize) -> Option<&'a [u8]> {
        let bytes = self.data[self.pos..].get(..size)?;
        self.pos += size;
        Some(bytes)
    }

    #[inline]
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    /// Whether `compression` is none. It is a problem if not.
    fn plain(&mut self, compression: Compression) -> Option<()> {
        if compression.is_plain() {
            Some(())
        } else {
            self.unsupported(compression)
        }
    }

    #[cold]
    fn unsupported<T>(&mut self, compression: Compression) -> Option<T> {
        self.problems.push(Problem::Unsupported(compression));
        None
    }

    /// Any byte but 0 is true.
    #[inline]
    pub fn bool(&mut self, compression: Compression) -> Option<bool> {
        self.byte(compression).map(|byte| byte != 0)
    }

    #[inline]
    pub fn byte(&mut self, compression: Compression) -> Option<u8> {
        self.plain(compression)?;
        self.array().map(|[byte]| byte)
    }

    /// Bits that do not fit are ignored, as is a number that does not end.
    #[inline]
    fn unsigned(&mut self) -> Option<u32> {
        let mut value = 0;
        let mut shift = 0;
        loop {
            let [byte] = self.array()?;
            if shift < 32 {
                value |= u32::from(byte & 0x7f) << shift;
                shift += 7;
            }
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
    }

    #[inline]
    fn signed(&mut self) -> Option<i32> {
        let value = self.unsigned()?;
        let number = (value >> 1) as i32;
        Some(if value & 1 == 0 { number } else { -number })
    }

    #[inline]
    pub fn int(&mut self, compression: Compression) -> Option<i32> {
        match compression {
            Compression::NONE => self.array().map(i32::from_le_bytes),
            Compression::SMALL_UNSIGNED => self.unsigned().map(|value| value as i32),
            Compression::SMALL_SIGNED => self.signed(),
            _ => self.unsupported(compression),
        }
    }

    #[inline]
    pub fn float(&mut self, compression: Compression) -> Option<f32> {
        if compression.is_plain_float() {
            self.array().map(f32::from_le_bytes)
        } else {
            self.unsupported(compression)
        }
    }

    /// `GetNoCompression`
    fn plain_text(&mut self) -> Option<Value<'a>> {
        if self.pos >= self.no_nul_from {
            return None;
        }
        let rest = &self.data[self.pos..];
        let Some(len) = rest.iter().position(|&byte| byte == 0) else {
            self.no_nul_from = self.pos;
            return None;
        };
        self.pos += len + 1;
        Some(Value::Text(&rest[..len]))
    }

    /// `Text` or `Name`
    pub fn text(&mut self, compression: Compression) -> Option<Value<'a>> {
        let names = match compression {
            Compression::NONE => return self.plain_text(),
            Compression::NAME => Names::Generic,
            Compression::MOVE => Names::Moves,
            _ => return self.unsupported(compression),
        };
        // Text follows after 0 and also after numbers that are too large.
        match self.unsigned()? as i32 {
            id @ 1.. => Some(Value::Name(names, id as usize - 1)),
            _ => self.plain_text(),
        }
    }

    #[inline]
    pub fn time(&mut self, compression: Compression) -> Option<i32> {
        self.plain(compression)?;
        self.array().map(i32::from_le_bytes)
    }

    /// `false` if not all of `values` could be read. The rest is unchanged.
    fn floats<const N: usize>(&mut self, values: [&mut f32; N]) -> bool {
        values.into_iter().all(|value| match self.array() {
            Some(bytes) => {
                *value = f32::from_le_bytes(bytes);
                true
            }
            None => false,
        })
    }

    pub fn vector(&mut self, value: &mut Vector3, compression: Compression) -> bool {
        let Vector3 { x, y, z } = value;
        self.plain(compression).is_some() && self.floats([x, y, z])
    }

    pub fn matrix(&mut self, value: &mut Matrix3, compression: Compression) -> bool {
        if compression == Compression::ROTATION {
            // DIVERGENCE: at the end of the data, C++ takes what happens to be in memory. Here it
            // is zeros. Both call it a success.
            *value = Rotation::from_bytes(self.array().unwrap_or_default()).matrix();
            return true;
        }
        let Matrix3 { aside, up, direction } = value;
        self.plain(compression).is_some()
            && self.floats([&mut aside.x, &mut up.x, &mut direction.x])
            && self.floats([&mut aside.y, &mut up.y, &mut direction.y])
            && self.floats([&mut aside.z, &mut up.z, &mut direction.z])
    }

    #[inline]
    pub fn id(&mut self, value: &mut Id, compression: Compression) -> bool {
        let mut int = |value: &mut i32| match self.int(Compression::NONE) {
            Some(number) => {
                *value = number;
                true
            }
            None => false,
        };
        if compression.is_plain() {
            int(&mut value.creator) && int(&mut value.id)
        } else {
            self.unsupported::<()>(compression);
            false
        }
    }

    /// `GetCount`: the size of an array, 0 if there cannot be as much.
    fn count(&mut self) -> usize {
        match self.int(Compression::SMALL_UNSIGNED) {
            Some(count) if decode_count_fits(count, self.remaining()) => count as usize,
            _ => 0,
        }
    }
}

/// An item of a format as C++ hands it over.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    /// Code of a [`Kind`].
    pub kind: u8,
    pub compression: u8,
    /// For nested messages, the number of their format in [`Formats`].
    pub format: u16,
}

/// The format of a message, which is the first one, and those of the messages in it.
#[derive(Clone, Copy)]
pub struct Formats<'f> {
    pub items: &'f [Item],
    /// Where the items of each format end.
    pub ends: &'f [u32],
}

impl<'f> Formats<'f> {
    fn get(&self, format: usize) -> Option<&'f [Item]> {
        let start = format.checked_sub(1).map_or(Some(&0), |before| self.ends.get(before))?;
        self.items.get(*start as usize..*self.ends.get(format)? as usize)
    }
}

/// Takes the values of a message in their order.
pub trait Sink<'a> {
    fn add(&mut self, value: Value<'a>);
}

impl<'a> Sink<'a> for Vec<Value<'a>> {
    fn add(&mut self, value: Value<'a>) {
        self.push(value);
    }
}

/// `DecodeMsg`. After something that could not be read, it goes on with the next item.
///
/// DIVERGENCE: what could not be read is 0 here. In C++ it is whatever was in memory, unless it
/// is part of an array.
pub fn decode<'a>(reader: &mut Reader<'a>, formats: &Formats, to: &mut impl Sink<'a>) {
    message(reader, formats, 0, 0, to);
}

/// The formats of the game do not nest deeper than 3 messages.
const MAX_DEPTH: usize = 16;

fn message<'a>(
    reader: &mut Reader<'a>,
    formats: &Formats,
    format: usize,
    depth: usize,
    to: &mut impl Sink<'a>,
) {
    let nested = |reader: &mut Reader<'a>, format: u16, to: &mut _| {
        let format = usize::from(format);
        if depth == MAX_DEPTH || formats.get(format).is_none() {
            Sink::add(to, Value::Nothing);
        } else {
            Sink::add(to, Value::Object);
            message(reader, formats, format, depth + 1, to);
        }
    };
    for item in formats.get(format).unwrap_or_default() {
        match Kind::from_code(item.kind.into()) {
            Some(Kind::Object) => nested(reader, item.format, to),
            Some(Kind::Objects) => {
                let count = reader.count();
                to.add(Value::Count(count));
                (0..count).for_each(|_| nested(reader, item.format, to));
            }
            Some(Kind::Data) => data(reader, to),
            Some(kind) => value(reader, kind, Compression(item.compression.into()), to),
            None => to.add(Value::Nothing),
        }
    }
}

/// A value of the kind that is said in front of it.
fn data<'a>(reader: &mut Reader<'a>, to: &mut impl Sink<'a>) {
    let mut code = || reader.int(Compression::SMALL_UNSIGNED).unwrap_or(0);
    let (kind, compression) = (code(), code());
    match Kind::from_code(kind) {
        Some(kind) if kind != Kind::Data && (0..Compression::COUNT).contains(&compression) => {
            let compression = Compression(compression);
            to.add(Value::Data(kind, compression));
            if matches!(kind, Kind::Object | Kind::Objects) {
                value(reader, Kind::Int, Compression::SMALL_UNSIGNED, to);
            } else {
                value(reader, kind, compression, to);
            }
        }
        _ => to.add(Value::Nothing),
    }
}

#[inline(always)]
fn value<'a>(
    reader: &mut Reader<'a>,
    kind: Kind,
    compression: Compression,
    to: &mut impl Sink<'a>,
) {
    match kind {
        Kind::Bool => to.add(Value::Bool(reader.bool(compression).unwrap_or_default())),
        Kind::Int => to.add(Value::Int(reader.int(compression).unwrap_or_default())),
        Kind::Float => to.add(Value::Float(reader.float(compression).unwrap_or_default())),
        Kind::Text => to.add(reader.text(compression).unwrap_or(Value::Nothing)),
        Kind::Time => to.add(Value::Time(reader.time(compression).unwrap_or_default())),
        Kind::Vector => {
            let mut value = Vector3::default();
            reader.vector(&mut value, compression);
            to.add(Value::Vector(value));
        }
        Kind::Matrix => {
            let mut value = Matrix3::default();
            reader.matrix(&mut value, compression);
            to.add(Value::Matrix(value));
        }
        Kind::Id => to.add(id(reader, compression)),
        Kind::Bytes => {
            let count = reader.count();
            if compression.is_plain() {
                to.add(Value::Bytes(reader.take(count).unwrap_or_default()));
            } else {
                (0..count).for_each(|_| reader.unsupported(compression).unwrap_or_default());
                to.add(Value::ZeroBytes(count));
            }
        }
        Kind::Ints => {
            array(reader, to, |r| Value::Int(r.int(compression).unwrap_or_default()));
        }
        Kind::Floats => {
            array(reader, to, |r| Value::Float(r.float(compression).unwrap_or_default()));
        }
        Kind::Ids => array(reader, to, |reader| id(reader, compression)),
        Kind::Texts => {
            let count = reader.count();
            to.add(Value::Count(count));
            for _ in 0..count {
                let Some(text) = reader.text(compression) else {
                    return to.add(Value::Nothing);
                };
                to.add(text);
            }
        }
        Kind::Sentence => {
            let count = reader.count();
            to.add(Value::Count(count));
            for _ in 0..count {
                let Some(text) = reader.text(compression) else {
                    return to.add(Value::Nothing);
                };
                let Some(pause) = reader.float(compression) else {
                    return to.add(Value::Nothing);
                };
                to.add(text);
                to.add(Value::Float(pause));
            }
        }
        Kind::Object | Kind::Objects | Kind::Data => {}
    }
}

fn id<'a>(reader: &mut Reader, compression: Compression) -> Value<'a> {
    let mut id = Id::default();
    reader.id(&mut id, compression);
    Value::Id(id)
}

fn array<'a>(
    reader: &mut Reader<'a>,
    to: &mut impl Sink<'a>,
    element: impl Fn(&mut Reader<'a>) -> Value<'a>,
) {
    let count = reader.count();
    to.add(Value::Count(count));
    (0..count).for_each(|_| to.add(element(reader)));
}
