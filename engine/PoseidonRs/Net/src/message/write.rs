use poseidon_core::math::{Matrix3, Vector3};

use super::{Compression, Id, Names, Problem, Rotation, Value};

/// `Put` of `NetworkMessageRaw`.
#[derive(Default)]
pub struct Writer {
    pub data: Vec<u8>,
    pub problems: Vec<Problem>,
}

impl Writer {
    /// Nothing is written if a value does not have this compression.
    pub fn put(&mut self, value: &Value, compression: Compression) {
        match *value {
            Value::Nothing | Value::Object => {}
            Value::Bool(value) => self.plain(&[value.into()], compression),
            Value::Byte(value) => self.plain(&[value], compression),
            Value::Int(value) => self.int(value, compression),
            Value::Float(value) => self.float(value, compression),
            Value::Text(value) => self.text(value, compression),
            Value::Name(names, index) => {
                self.text(names.get(index).unwrap_or_default().to_bytes(), compression);
            }
            Value::Time(value) => self.plain(&value.to_le_bytes(), compression),
            Value::Vector(value) => self.plain(&vector(value), compression),
            Value::Matrix(ref value) => self.matrix(value, compression),
            Value::Id(value) => self.plain(&id(value), compression),
            Value::Bytes(bytes) => {
                self.count(bytes.len());
                if compression.is_plain() {
                    self.data.extend_from_slice(bytes);
                } else {
                    bytes.iter().for_each(|_| self.unsupported(compression));
                }
            }
            Value::ZeroBytes(count) => {
                self.count(count);
                (0..count).for_each(|_| self.plain(&[0], compression));
            }
            Value::Ints(values) => {
                self.count(values.len());
                values.iter().for_each(|&value| self.int(value, compression));
            }
            Value::Floats(values) => {
                self.count(values.len());
                values.iter().for_each(|&value| self.float(value, compression));
            }
            Value::Ids(values) => {
                self.count(values.len());
                values.iter().for_each(|&value| self.plain(&id(value), compression));
            }
            Value::Count(count) => self.count(count),
            Value::Data(kind, compression) => {
                self.unsigned(kind as u32);
                self.unsigned(compression.0 as u32);
            }
        }
    }

    fn unsupported(&mut self, compression: Compression) {
        self.problems.push(Problem::Unsupported(compression));
    }

    fn plain(&mut self, bytes: &[u8], compression: Compression) {
        if compression.is_plain() {
            self.data.extend_from_slice(bytes);
        } else {
            self.unsupported(compression);
        }
    }

    fn count(&mut self, count: usize) {
        self.unsigned(count as u32);
    }

    fn unsigned(&mut self, mut value: u32) {
        while value > 0x7f {
            self.data.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.data.push(value as u8);
    }

    fn int(&mut self, value: i32, compression: Compression) {
        match compression {
            Compression::NONE => self.data.extend_from_slice(&value.to_le_bytes()),
            Compression::SMALL_UNSIGNED => self.unsigned(value as u32),
            Compression::SMALL_SIGNED => self.unsigned(sign_last(value)),
            _ => self.unsupported(compression),
        }
    }

    fn float(&mut self, value: f32, compression: Compression) {
        if compression.is_plain_float() {
            self.data.extend_from_slice(&value.to_le_bytes());
        } else {
            self.unsupported(compression);
        }
    }

    fn text(&mut self, value: &[u8], compression: Compression) {
        let names = match compression {
            Compression::NONE => None,
            Compression::NAME => Some(Names::Generic),
            Compression::MOVE => Some(Names::Moves),
            _ => return self.unsupported(compression),
        };
        if let Some(names) = names {
            if let Some(index) = names.find(value) {
                return self.count(index + 1);
            }
            self.data.push(0);
        }
        self.data.extend_from_slice(value);
        self.data.push(0);
    }

    fn matrix(&mut self, value: &Matrix3, compression: Compression) {
        if compression == Compression::ROTATION {
            let rotation = Rotation::new(value, &mut self.problems);
            self.data.extend_from_slice(&rotation.to_bytes());
        } else if compression.is_plain() {
            let Matrix3 { aside, up, direction } = value;
            // Row by row.
            for v in [
                Vector3::new(aside.x, up.x, direction.x),
                Vector3::new(aside.y, up.y, direction.y),
                Vector3::new(aside.z, up.z, direction.z),
            ] {
                self.data.extend_from_slice(&vector(v));
            }
        } else {
            self.unsupported(compression);
        }
    }
}

/// The sign as the lowest bit.
pub(super) fn sign_last(value: i32) -> u32 {
    if value >= 0 {
        (value << 1) as u32
    } else {
        // DIVERGENCE: undefined in C++ for the smallest int, which becomes 1 here, as with the
        // compilers in use.
        (value.wrapping_neg() << 1 | 1) as u32
    }
}

fn vector(value: Vector3) -> [u8; 12] {
    let [a, b, c] = [value.x, value.y, value.z].map(f32::to_le_bytes);
    [a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3], c[0], c[1], c[2], c[3]]
}

fn id(value: Id) -> [u8; 8] {
    (u64::from(value.id as u32) << 32 | u64::from(value.creator as u32)).to_le_bytes()
}
