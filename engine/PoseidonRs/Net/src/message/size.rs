use std::f32::consts::PI;

use poseidon_core::math::{round, Matrix3, Vector3};

use super::write::sign_last;
use super::{Compression, Id, Kind, Names, Problem, Value};

/// `CalculateSize`: how many bytes [`Writer::put`](super::Writer::put) would write. For floats of a
/// range it is what they would take if they were compressed, which they are not. Of what has no such
/// compression, C++ only writes some into the log.
pub fn size(value: &Value, compression: Compression, problems: &mut Vec<Problem>) -> i32 {
    let mut plain = |size: usize| {
        if compression.is_plain() {
            size as i32
        } else {
            problems.push(Problem::Unsupported(compression));
            0
        }
    };
    let quiet = |size: i32| if compression.is_plain() { size } else { 0 };
    match *value {
        Value::Nothing | Value::Object => 0,
        Value::Bool(_) | Value::Byte(_) => plain(1),
        Value::Time(_) => plain(4),
        Value::Int(value) => int(value, compression),
        Value::Float(value) => float(value, compression, &mut plain),
        Value::Text(value) => text(value, compression),
        Value::Name(names, index) => {
            text(names.get(index).unwrap_or_default().to_bytes(), compression)
        }
        Value::Vector(_) => quiet(12),
        Value::Matrix(_) if compression == Compression::ROTATION => 10,
        Value::Matrix(_) => quiet(36),
        Value::Id(_) => quiet(8),
        Value::Bytes(bytes) if compression.is_plain() => {
            count(bytes.len()).wrapping_add(bytes.len() as i32)
        }
        Value::Bytes(bytes) => sum(bytes, |_| plain(1)),
        Value::ZeroBytes(n) => (0..n).map(|_| plain(1)).fold(count(n), i32::wrapping_add),
        Value::Ints(values) => sum(values, |&value| int(value, compression)),
        Value::Floats(values) => sum(values, |&value| float(value, compression, &mut plain)),
        Value::Ids(values) => sum(values, |_| quiet(8)),
        Value::Count(n) => count(n),
        Value::Data(kind, compression) => unsigned(kind as u32) + unsigned(compression.0 as u32),
    }
}

/// The size that all values of this kind have, unless it depends on the value or there is something
/// to report.
pub fn fixed_size(kind: Kind, compression: Compression) -> Option<i32> {
    let value = match (kind, compression) {
        (Kind::Bool, _) => Value::Bool(false),
        (Kind::Int, Compression::NONE) => Value::Int(0),
        (Kind::Float, Compression::FLOAT_MOSTLY_0_TO_1 | Compression::FLOAT_ANGLE) => return None,
        (Kind::Float, _) => Value::Float(0.0),
        (Kind::Time, _) => Value::Time(0),
        (Kind::Vector, _) => Value::Vector(Vector3::default()),
        (Kind::Matrix, _) => Value::Matrix(Matrix3::default()),
        (Kind::Id, _) => Value::Id(Id::default()),
        _ => return None,
    };
    let mut problems = Vec::new();
    let size = size(&value, compression, &mut problems);
    problems.is_empty().then_some(size)
}

fn sum<T>(values: &[T], size: impl FnMut(&T) -> i32) -> i32 {
    values.iter().map(size).fold(count(values.len()), i32::wrapping_add)
}

fn count(count: usize) -> i32 {
    unsigned(count as u32)
}

fn unsigned(value: u32) -> i32 {
    (value | 1).ilog2() as i32 / 7 + 1
}

fn int(value: i32, compression: Compression) -> i32 {
    match compression {
        Compression::NONE => 4,
        Compression::SMALL_UNSIGNED => unsigned(value as u32),
        Compression::SMALL_SIGNED => unsigned(sign_last(value)),
        _ => 0,
    }
}

fn float(value: f32, compression: Compression, plain: &mut impl FnMut(usize) -> i32) -> i32 {
    // In 254 steps from the least to the largest number.
    let steps = |min: f32, max: f32| {
        let position = (value - min) * (1.0 / (max - min));
        unsigned(sign_last(round(position * 254.0 + 127.0)))
    };
    match compression {
        Compression::FLOAT_0_TO_1 | Compression::FLOAT_0_TO_2 | Compression::FLOAT_M1_TO_P1 => 1,
        Compression::FLOAT_MOSTLY_0_TO_1 => steps(0.0, 1.0),
        Compression::FLOAT_ANGLE => steps(-PI, PI),
        _ => plain(4),
    }
}

fn text(value: &[u8], compression: Compression) -> i32 {
    let names = match compression {
        Compression::NONE => return (value.len() as i32).wrapping_add(1),
        Compression::NAME => Names::Generic,
        Compression::MOVE => Names::Moves,
        _ => return 0,
    };
    match names.find(value) {
        Some(index) => count(index + 1),
        None => (value.len() as i32).wrapping_add(2),
    }
}
