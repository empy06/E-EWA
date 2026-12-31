//! C interface of `poseidon_net::message`; declared in `include/PoseidonRs/NetMessage.h`.

use std::cell::Cell;
use std::ffi::{c_char, c_void, CStr};
use std::ptr;

use poseidon_core::math::{Matrix3, Vector3};
use poseidon_net::message::*;

use crate::{bytes, WriteFn};

pub type ProblemFn = extern "C" fn(problem: i32, compression: i32);

fn report(problems: &[Problem], report: ProblemFn) {
    for problem in problems {
        match problem {
            Problem::Unsupported(compression) => report(0, compression.0),
            Problem::NotFinite => report(1, 0),
            Problem::TooSmall => report(2, 0),
            Problem::TooLarge => report(3, 0),
        }
    }
}

/// `prs_message_value`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MessageValue {
    what: u8,
    compression: u8,
    size: u32,
    data: MessageData,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union MessageData {
    number: i32,
    real: f32,
    data: *const c_void,
}

impl MessageValue {
    fn compression(&self) -> Compression {
        Compression(self.compression.into())
    }

    /// # Safety
    /// The members that belong to `what` must be set, and `data` readable for `'a`.
    unsafe fn value<'a>(&self) -> Value<'a> {
        // SAFETY: promised by the caller. For slices, C++ gives a null pointer with size 0.
        unsafe fn slice<'a, T>(value: &MessageValue) -> &'a [T] {
            if value.size == 0 {
                &[]
            } else {
                // SAFETY: as above.
                unsafe { std::slice::from_raw_parts(value.data.data.cast(), value.size as usize) }
            }
        }
        // SAFETY: promised by the caller; ints and floats may have any bits.
        unsafe {
            match self.what {
                0 => Value::Bool(self.data.number != 0),
                1 => Value::Byte(self.data.number as u8),
                2 => Value::Int(self.data.number),
                3 => Value::Float(self.data.real),
                4 => Value::Time(self.data.number),
                5 => Value::Text(CStr::from_ptr(self.data.data.cast()).to_bytes()),
                6 => Value::Vector(self.data.data.cast::<Vector3>().read()),
                7 => Value::Matrix(self.data.data.cast::<Matrix3>().read()),
                8 => Value::Id(self.data.data.cast::<Id>().read()),
                9 => Value::Bytes(slice(self)),
                10 => Value::Ints(slice(self)),
                11 => Value::Floats(slice(self)),
                12 => Value::Ids(slice(self)),
                13 => Value::Count(self.size as usize),
                14 => Kind::from_code(self.size as i32).map_or(Value::Nothing, |kind| {
                    Value::Data(kind, Compression(self.data.number))
                }),
                _ => Value::Nothing,
            }
        }
    }
}

/// # Safety
/// `values` must have `count` elements, or `count` be 0.
unsafe fn values<'a>(values: *const MessageValue, count: usize) -> &'a [MessageValue] {
    if count == 0 {
        &[]
    } else {
        // SAFETY: promised by the caller.
        unsafe { std::slice::from_raw_parts(values, count) }
    }
}

thread_local! {
    /// Kept from one message to the next, so that not each one has to allocate.
    static BYTES: Cell<Vec<u8>> = const { Cell::new(Vec::new()) };
    static WORDS: Cell<Vec<u32>> = const { Cell::new(Vec::new()) };
}

/// Buffers that grew for a large message are not kept.
const KEPT: usize = 1 << 16;

/// # Safety
/// `list` must have `count` values as [`MessageValue::value`] wants them, and `write` must be
/// callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_message_write(
    list: *const MessageValue,
    count: usize,
    write: WriteFn,
    context: *mut c_void,
    problem: ProblemFn,
) {
    let mut writer = Writer { data: BYTES.take(), ..Writer::default() };
    // SAFETY: promised by the caller.
    for value in unsafe { values(list, count) } {
        // SAFETY: the same.
        writer.put(&unsafe { value.value() }, value.compression());
    }
    let Writer { mut data, problems } = writer;
    // SAFETY: the same.
    unsafe { crate::send(&data, write, context) };
    report(&problems, problem);
    if data.capacity() <= KEPT {
        data.clear();
        BYTES.set(data);
    }
}

/// # Safety
/// `list` must have `count` values as [`MessageValue::value`] wants them.
#[no_mangle]
pub unsafe extern "C" fn prs_message_size(
    list: *const MessageValue,
    count: usize,
    problem: ProblemFn,
) -> i32 {
    let mut problems = Vec::new();
    // SAFETY: promised by the caller.
    let sum = unsafe { values(list, count) }.iter().fold(0_i32, |sum, value| {
        // SAFETY: the same.
        let value = (unsafe { value.value() }, value.compression());
        sum.wrapping_add(size(&value.0, value.1, &mut problems))
    });
    report(&problems, problem);
    sum
}

/// -1 if it depends on the value.
#[no_mangle]
pub extern "C" fn prs_message_item_size(item: Item) -> i32 {
    let kind = Kind::from_code(item.kind.into());
    kind.map_or(Some(0), |kind| fixed_size(kind, Compression(item.compression.into())))
        .unwrap_or(-1)
}

/// The words `prs_message_read` gives to C++.
struct Words<'a> {
    words: Vec<u32>,
    data: &'a [u8],
}

impl Words<'_> {
    fn position(&self, part: &[u8]) -> u32 {
        (part.as_ptr() as usize).wrapping_sub(self.data.as_ptr() as usize) as u32
    }
}

fn vector_words(value: Vector3) -> [u32; 3] {
    [value.x, value.y, value.z].map(f32::to_bits)
}

impl<'a> Sink<'a> for Words<'a> {
    // Nearly nothing is left of it where the kind of value is known.
    #[inline(always)]
    fn add(&mut self, value: Value<'a>) {
        match value {
            Value::Nothing => self.words.push(0),
            Value::Bool(value) => self.words.push(value.into()),
            Value::Byte(value) => self.words.push(value.into()),
            Value::Int(value) | Value::Time(value) => self.words.push(value as u32),
            Value::Float(value) => self.words.push(value.to_bits()),
            Value::Text(text) => self.words.extend([1, self.position(text)]),
            Value::Name(names, index) => self.words.extend([2 + names as u32, index as u32]),
            Value::Vector(value) => self.words.extend(vector_words(value)),
            Value::Matrix(value) => {
                let axes = [value.aside, value.up, value.direction].map(vector_words);
                self.words.extend(axes.concat());
            }
            Value::Id(value) => self.words.extend([value.creator as u32, value.id as u32]),
            Value::Bytes(bytes) => {
                self.words.extend([bytes.len() as u32, self.position(bytes)]);
            }
            Value::ZeroBytes(count) => self.words.extend([count as u32, u32::MAX]),
            Value::Count(count) => self.words.push(count as u32),
            Value::Object => self.words.push(1),
            Value::Data(kind, compression) => {
                self.words.extend([1, kind as u32, compression.0 as u32]);
            }
            // Not what a reader gives.
            Value::Ints(_) | Value::Floats(_) | Value::Ids(_) => {}
        }
    }
}

/// # Safety
/// `data` must be readable for `size` bytes, `ends` for `formats` elements and `items` for as many
/// as the last of them says; `read` must be callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_message_read(
    data: *const u8,
    size: usize,
    pos: &mut usize,
    no_nul_from: &mut usize,
    items: *const Item,
    ends: *const u32,
    formats: usize,
    read: WriteFn,
    context: *mut c_void,
    problem: ProblemFn,
) {
    // SAFETY: promised by the caller.
    let (data, formats) = unsafe {
        let ends = if formats == 0 { &[] } else { std::slice::from_raw_parts(ends, formats) };
        let count = ends.last().map_or(0, |&end| end as usize);
        let items = if count == 0 { &[] } else { std::slice::from_raw_parts(items, count) };
        (bytes(data, size), Formats { items, ends })
    };
    let mut reader = Reader::resume(data, *pos, *no_nul_from);
    let mut words = Words { words: WORDS.take(), data };
    decode(&mut reader, &formats, &mut words);
    (*pos, *no_nul_from) = (reader.pos(), reader.no_nul_from());
    let mut words = words.words;
    // SAFETY: promised by the caller; the words are not changed meanwhile.
    unsafe { read(context, words.as_ptr().cast(), words.len() * size_of::<u32>()) };
    report(&reader.problems, problem);
    if words.capacity() <= KEPT {
        words.clear();
        WORDS.set(words);
    }
}

/// # Safety
/// `data` must be readable for `size` bytes, and `words` have as many elements as this kind has
/// words.
#[no_mangle]
pub unsafe extern "C" fn prs_message_get(
    data: *const u8,
    size: usize,
    pos: &mut usize,
    no_nul_from: &mut usize,
    kind: u8,
    compression: u8,
    words: *mut u32,
    problem: ProblemFn,
) -> bool {
    // SAFETY: promised by the caller.
    let data = unsafe { bytes(data, size) };
    let mut reader = Reader::resume(data, *pos, *no_nul_from);
    let compression = Compression(compression.into());
    let word = |value: Option<u32>| {
        // SAFETY: the caller has at least one.
        value.map(|value| unsafe { words.write(value) }).is_some()
    };
    let done = match Kind::from_code(kind.into()) {
        Some(Kind::Bool) => word(reader.bool(compression).map(u32::from)),
        Some(Kind::Int) => word(reader.int(compression).map(|value| value as u32)),
        Some(Kind::Float) => word(reader.float(compression).map(f32::to_bits)),
        Some(Kind::Time) => word(reader.time(compression).map(|value| value as u32)),
        // SAFETY: the caller has 3 floats, 9 floats or 2 ints there.
        Some(Kind::Vector) => reader.vector(unsafe { &mut *words.cast::<Vector3>() }, compression),
        // SAFETY: the same.
        Some(Kind::Matrix) => reader.matrix(unsafe { &mut *words.cast::<Matrix3>() }, compression),
        // SAFETY: the same.
        Some(Kind::Id) => reader.id(unsafe { &mut *words.cast::<Id>() }, compression),
        Some(Kind::Text) => {
            let text = reader.text(compression).map(|text| {
                let mut found = Words { words: Vec::new(), data };
                found.add(text);
                // SAFETY: the caller has 2 for text.
                unsafe { ptr::copy_nonoverlapping(found.words.as_ptr(), words, found.words.len()) };
            });
            text.is_some()
        }
        _ => word(reader.byte(compression).map(u32::from)),
    };
    (*pos, *no_nul_from) = (reader.pos(), reader.no_nul_from());
    report(&reader.problems, problem);
    done
}

/// # Safety
/// `fields`, `a` and `b` must have as many elements as said, and the values be as
/// [`MessageValue::value`] wants them.
#[no_mangle]
pub unsafe extern "C" fn prs_message_error(
    fields: *const Field,
    count: usize,
    a: *const MessageValue,
    size_a: usize,
    b: *const MessageValue,
    size_b: usize,
    time: f32,
    mistakes: &mut Mistakes,
) -> f32 {
    if count == 0 {
        return 0.0;
    }
    // SAFETY: promised by the caller.
    let (fields, a, b) = unsafe {
        (std::slice::from_raw_parts(fields, count), values(a, size_a), values(b, size_b))
    };
    // SAFETY: the same.
    let mut a = a.iter().map(|value| unsafe { value.value() });
    // SAFETY: the same.
    let mut b = b.iter().map(|value| unsafe { value.value() });
    fields[0].error(&mut &fields[1..], &mut a, &mut b, time, mistakes)
}

#[no_mangle]
pub extern "C" fn prs_message_name(table: u32, index: usize) -> *const c_char {
    let names = if table == 0 { Names::Generic } else { Names::Moves };
    names.get(index).map_or(ptr::null(), CStr::as_ptr)
}

/// # Safety
/// `data` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_message_crc(data: *const u8, size: usize) -> u32 {
    // SAFETY: promised by the caller.
    crc(unsafe { bytes(data, size) })
}

#[no_mangle]
pub extern "C" fn prs_rotation_encode(
    matrix: &Matrix3,
    rotation: &mut Rotation,
    problem: ProblemFn,
) {
    let mut problems = Vec::new();
    *rotation = Rotation::new(matrix, &mut problems);
    report(&problems, problem);
}

#[no_mangle]
pub extern "C" fn prs_rotation_decode(rotation: &Rotation, matrix: &mut Matrix3) {
    *matrix = rotation.matrix();
}
