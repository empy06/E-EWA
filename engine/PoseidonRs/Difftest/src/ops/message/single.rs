use std::path::Path;

use poseidon_core::math::{Matrix3, Vector3};
use poseidon_net::message::*;

use super::{hex, hex_float, hex_matrix, hex_vector, note_problems, Script};
use crate::dump::Dump;

/// Writes `value`, damages the bytes, and reads twice.
fn put_and_get(
    script: &mut Script,
    value: Value,
    out: &mut Dump,
    mut get: impl FnMut(&mut Reader, Compression) -> (bool, String),
) {
    let compression = Compression(script.below(14).into());
    let mut writer = Writer::default();
    writer.put(&value, compression);
    let Writer { data: mut bytes, mut problems } = writer;
    out.text("bytes", hex(&bytes).as_bytes());
    script.damage_and_cut(&mut bytes);
    let other =
        if script.below(4) == 0 { Compression(script.below(14).into()) } else { compression };
    let mut reader = Reader::new(&bytes, 0);
    for _ in 0..2 {
        let (got, text) = get(&mut reader, other);
        out.int("got", got);
        out.text("value", text.as_bytes());
        out.int("pos", reader.pos() as i64);
    }
    problems.append(&mut reader.problems);
    note_problems(&mut problems, out);
}

pub fn values(_: &Path, data: &[u8], out: &mut Dump) {
    let s = &mut Script::new(data.to_vec());
    while !s.done() {
        let kind = s.below(9);
        out.int("kind", kind);
        match kind {
            0 => {
                let value = Value::Bool(s.below(2) != 0);
                put_and_get(s, value, out, |reader, compression| {
                    let got = reader.bool(compression);
                    (got.is_some(), i32::from(got.unwrap_or(true)).to_string())
                });
            }
            1 => {
                let value = Value::Byte(s.byte());
                put_and_get(s, value, out, |reader, compression| {
                    let got = reader.byte(compression);
                    (got.is_some(), (got.unwrap_or(b'x') as i8).to_string())
                });
            }
            2 => {
                let value = Value::Int(s.int());
                put_and_get(s, value, out, |reader, compression| {
                    let got = reader.int(compression);
                    (got.is_some(), got.unwrap_or(1234).to_string())
                });
            }
            3 => {
                let value = Value::Float(s.float());
                put_and_get(s, value, out, |reader, compression| {
                    let got = reader.float(compression);
                    (got.is_some(), hex_float(got.unwrap_or(3.5)))
                });
            }
            4 => {
                let text = s.text();
                put_and_get(s, Value::Text(&text), out, |reader, compression| {
                    let got = reader.text(compression);
                    (got.is_some(), hex(&got.map_or(b"before".to_vec(), |text| text_of(&text))))
                });
            }
            5 => {
                let value = Value::Time(s.int());
                put_and_get(s, value, out, |reader, compression| {
                    let got = reader.time(compression);
                    (got.is_some(), got.unwrap_or(99).to_string())
                });
            }
            6 => {
                let value = Value::Vector(s.vector());
                put_and_get(s, value, out, |reader, compression| {
                    let mut value = Vector3::new(1.0, 2.0, 3.0);
                    (reader.vector(&mut value, compression), hex_vector(value))
                });
            }
            7 => {
                let value = Value::Matrix(s.matrix());
                put_and_get(s, value, out, |reader, compression| {
                    let mut value = Matrix3 {
                        aside: Vector3::new(1.0, 0.0, 0.0),
                        up: Vector3::new(0.0, 1.0, 0.0),
                        direction: Vector3::new(0.0, 0.0, 1.0),
                    };
                    (reader.matrix(&mut value, compression), hex_matrix(&value))
                });
            }
            _ => {
                let value = Value::Id(s.id());
                put_and_get(s, value, out, |reader, compression| {
                    let mut value = Id { creator: 7, id: 8 };
                    let got = reader.id(&mut value, compression);
                    (got, format!("{}:{}", value.creator, value.id))
                });
            }
        }
    }
}

/// Text as a `RString` has it.
pub fn text_of(text: &Value) -> Vec<u8> {
    match text {
        Value::Text(text) => text.to_vec(),
        Value::Name(names, index) => names.get(*index).unwrap_or_default().to_bytes().to_vec(),
        _ => Vec::new(),
    }
}

pub fn names(_: &Path, _: &[u8], out: &mut Dump) {
    for table in [Compression::NAME, Compression::MOVE] {
        for id in 1..130 {
            let mut writer = Writer::default();
            writer.put(&Value::Int(id), Compression::SMALL_UNSIGNED);
            let got = Reader::new(&writer.data, 0).text(table);
            out.int("got", got.is_some());
            let name = text_of(&got.unwrap_or(Value::Nothing));
            out.text("name", &name);
            let mut again = Writer::default();
            again.put(&Value::Text(&name), table);
            out.text("bytes", hex(&again.data).as_bytes());
        }
    }
}

pub fn rotation(_: &Path, data: &[u8], out: &mut Dump) {
    let script = &mut Script::new(data.to_vec());
    let mut problems = Vec::new();
    while !script.done() {
        let first = Rotation::new(&script.matrix(), &mut problems);
        describe(first, out);
        let mut bytes = first.to_bytes();
        script.damage(&mut bytes);
        describe(Rotation::from_bytes(bytes), out);
        note_problems(&mut problems, out);
    }
}

fn describe(rotation: Rotation, out: &mut Dump) {
    out.text("rotation", hex(&rotation.to_bytes()).as_bytes());
    let matrix = hex_matrix(&rotation.matrix());
    out.text("matrix", matrix.as_bytes());
    let position = hex_vector(Vector3::new(4.0, 5.0, 6.0));
    out.text("frame", format!("{matrix} {position}").as_bytes());
    out.text("up", hex_vector(rotation.direction_up()).as_bytes());
    out.text("direction", hex_vector(rotation.direction()).as_bytes());
}

pub fn checksum(_: &Path, data: &[u8], out: &mut Dump) {
    for size in 0..=data.len().min(40) {
        out.int("crc", crc(&data[..size]));
    }
    out.int("crc", crc(data));
}

pub fn bounds(_: &Path, data: &[u8], out: &mut Dump) {
    let script = &mut Script::new(data.to_vec());
    while !script.done() {
        let [a, b, c, d, e] = [(); 5].map(|()| script.int());
        let valid = valid_count(a, b);
        out.int("same", usize::try_from(b).map_or(true, |b| valid == decode_count_fits(a, b)));
        out.int("valid", valid);
        out.int("product", mul_fits_int(a, b));
        out.int("range", range_in_bounds(a, b, c));
        out.int("elements", trailing_element_count(a, b & i32::MAX, c));
        out.int("serial", serial_within_span(a as u32, b as u32, c as u32, d.into()));
        out.int("segment", segment_in_bounds(a, b, c, d, e));
        let text = script.text();
        let length = script.byte() % 16;
        out.int("identifier", valid_identifier(&text, length.into()));
        out.int("long", valid_identifier(&text, 1000));
    }
}
