//! `CalculateError`: how much two states of a value differ. The server sends first what differs
//! most from what a player knows.
//!
//! Numbers are added in the order and with the precision of the C++.

use poseidon_core::math::{Matrix3, Vector3};
use poseidon_core::text::eq_ignore_case;

use super::{Id, Kind, Rotation, Value};

/// `NetworkMessageErrorType` without `ET_NONE`: how a difference becomes a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// 1 if they differ.
    NotEqual = 1,
    Distance,
    SquareDistance,
    /// How many elements differ, for arrays of the same size.
    NotEqualCount,
    /// How many elements of the second array are not in the first one.
    NotContainedCount,
    /// `NetworkUpdEntityPos` as bytes.
    EntityPosition,
    /// `NetworkUpdManPos` as bytes.
    ManPosition,
    Magazines,
    /// The distance multiplied by the time between the states.
    DistanceInTime,
}

impl Measure {
    const ALL: [Self; 9] = [
        Self::NotEqual,
        Self::Distance,
        Self::SquareDistance,
        Self::NotEqualCount,
        Self::NotContainedCount,
        Self::EntityPosition,
        Self::ManPosition,
        Self::Magazines,
        Self::DistanceInTime,
    ];
}

/// An item of a format that is compared.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    /// Code of a [`Kind`].
    pub kind: u8,
    /// Code of a [`Measure`].
    pub measure: u8,
    /// How many of the next fields belong to this one, if it is a nested message.
    pub fields: u16,
    /// How much this item counts in the message.
    pub coef: f32,
}

/// What C++ writes an error into the log about.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mistakes {
    /// "Unexpected error type", which counts as no difference.
    pub unexpected: u32,
    /// "Error calculation not implemented", which is the same for `NDTData`.
    pub not_implemented: u32,
    /// Arrays that should have the same size, and do not.
    pub sizes: u32,
}

/// `ERR_COEF_MODE`
const MODE: f32 = 100.0;
/// `ERR_COEF_VALUE_MINOR`
const MINOR: f64 = 0.1;

impl Field {
    /// The difference of one item, without its `coef`. `fields` has what follows this field, and
    /// `a` and `b` the values from here on. What was used is taken from all three.
    ///
    /// The values are the ones [`Writer`](super::Writer) takes, but arrays of numbers have to be
    /// slices, magazines are given by a `Count` and for each one an `Int` for the ammunition, the
    /// creator and the number, and sentences are left out.
    pub fn error<'v>(
        &self,
        fields: &mut &[Self],
        a: &mut impl Iterator<Item = Value<'v>>,
        b: &mut impl Iterator<Item = Value<'v>>,
        time: f32,
        mistakes: &mut Mistakes,
    ) -> f32 {
        let measure = usize::from(self.measure).checked_sub(1);
        let measure = measure.and_then(|index| Measure::ALL.get(index).copied());
        let error = match Kind::from_code(self.kind.into()) {
            Some(Kind::Object) => {
                let (own, rest) = fields.split_at(fields.len().min(self.fields.into()));
                *fields = rest;
                Some(message(own, a, b, time, mistakes))
            }
            Some(Kind::Texts) => {
                let differ = texts_differ(a, b);
                (measure == Some(Measure::NotEqual)).then_some(differ.into())
            }
            Some(Kind::Objects) if measure == Some(Measure::Magazines) => Some(magazines(a, b)),
            Some(Kind::Objects | Kind::Sentence) => None,
            Some(Kind::Data) | None => {
                mistakes.not_implemented += 1;
                return 0.0;
            }
            Some(_) => match (a.next(), b.next(), measure) {
                (Some(a), Some(b), Some(measure)) => value(&a, &b, measure, time, mistakes),
                _ => None,
            },
        };
        error.unwrap_or_else(|| {
            mistakes.unexpected += 1;
            0.0
        })
    }
}

/// The sum for all fields of a message.
fn message<'v>(
    mut fields: &[Field],
    a: &mut dyn Iterator<Item = Value<'v>>,
    b: &mut dyn Iterator<Item = Value<'v>>,
    time: f32,
    mistakes: &mut Mistakes,
) -> f32 {
    let mut sum = 0.0;
    while let Some((field, rest)) = fields.split_first() {
        fields = rest;
        let (mut a, mut b) = (&mut *a, &mut *b);
        sum += field.coef * field.error(&mut fields, &mut a, &mut b, time, mistakes);
    }
    sum
}

/// `None` for a measure that does not exist for these values.
fn value(
    a: &Value,
    b: &Value,
    measure: Measure,
    time: f32,
    mistakes: &mut Mistakes,
) -> Option<f32> {
    use Measure::*;
    Some(match (a, b) {
        (Value::Bool(a), Value::Bool(b)) => ints((*a).into(), (*b).into(), measure, time)?,
        (Value::Int(a), Value::Int(b)) => ints(*a, *b, measure, time)?,
        (&Value::Float(a), &Value::Float(b)) => floats((a != b).into(), measure, time, || a - b)?,
        (&Value::Time(a), &Value::Time(b)) => {
            // DIVERGENCE: undefined in C++ if the difference overflows; it wraps here. (Builds
            // for debugging use a wider number.)
            floats((a != b).into(), measure, time, || 1e-3 * a.wrapping_sub(b) as f32)?
        }
        (Value::Text(a), Value::Text(b)) if measure == NotEqual => (!eq_ignore_case(a, b)).into(),
        (&Value::Vector(a), &Value::Vector(b)) => match measure {
            NotEqual => (a != b).into(),
            SquareDistance => a.distance2(b),
            Distance => a.distance(b),
            DistanceInTime => time * a.distance(b),
            _ => return None,
        },
        (Value::Matrix(a), Value::Matrix(b)) => match measure {
            SquareDistance => matrices(a, b, Vector3::distance2),
            Distance => matrices(a, b, Vector3::distance),
            DistanceInTime => time * matrices(a, b, Vector3::distance),
            _ => return None,
        },
        (Value::Bytes(a), Value::Bytes(b)) => match measure {
            EntityPosition => entity_position(a, b, time).unwrap_or(0.0),
            ManPosition => man_position(a, b).unwrap_or(0.0),
            _ => return None,
        },
        (Value::Ints(a), Value::Ints(b)) if measure == NotEqual => (a != b).into(),
        (Value::Floats(a), Value::Floats(b)) => match measure {
            NotEqual => (a != b).into(),
            Distance => {
                // One for each that only one of them has.
                let error = a.len().abs_diff(b.len()) as f32;
                a.iter().zip(*b).fold(error, |error, (a, b)| error + (a - b).abs())
            }
            _ => return None,
        },
        (Value::Id(a), Value::Id(b)) if measure == NotEqual => (a != b).into(),
        (Value::Ids(a), Value::Ids(b)) => match measure {
            NotEqualCount => {
                mistakes.sizes += u32::from(a.len() != b.len());
                a.iter().zip(*b).filter(|(a, b)| a != b).count() as f32
            }
            NotContainedCount => {
                let missing = |id: &&Id| id.creator != 0 && !a.contains(id);
                b.iter().filter(missing).count() as f32
            }
            _ => return None,
        },
        _ => return None,
    })
}

fn ints(a: i32, b: i32, measure: Measure, time: f32) -> Option<f32> {
    // DIVERGENCE: undefined in C++ if the difference or its square overflows; they wrap here.
    let difference = a.wrapping_sub(b);
    let distance = f64::from(difference).abs();
    Some(match measure {
        Measure::NotEqual => (a != b).into(),
        Measure::Distance => distance as f32,
        Measure::SquareDistance => difference.wrapping_mul(difference) as f32,
        Measure::DistanceInTime => (f64::from(time) * distance) as f32,
        _ => return None,
    })
}

fn floats(
    not_equal: f32,
    measure: Measure,
    time: f32,
    difference: impl Fn() -> f32,
) -> Option<f32> {
    Some(match measure {
        Measure::NotEqual => not_equal,
        Measure::Distance => difference().abs(),
        Measure::SquareDistance => difference() * difference(),
        Measure::DistanceInTime => time * difference().abs(),
        _ => return None,
    })
}

fn matrices(a: &Matrix3, b: &Matrix3, distance: impl Fn(Vector3, Vector3) -> f32) -> f32 {
    distance(a.aside, b.aside) + distance(a.up, b.up) + distance(a.direction, b.direction)
}

/// `NetworkUpdEntityPos`: rotation, 2 bytes that are not used, position, speed and momentum. `None`
/// if one of them has another size.
fn entity_position(a: &[u8], b: &[u8], time: f32) -> Option<f32> {
    type Entity = (Rotation, [Vector3; 3]);
    fn parse(bytes: &[u8]) -> Option<Entity> {
        let bytes: &[u8; 48] = bytes.try_into().ok()?;
        let (rotation, _) = bytes.split_first_chunk()?;
        let float =
            |at| f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        let vector = |at| Vector3::new(float(at), float(at + 4), float(at + 8));
        Some((Rotation::from_bytes(*rotation), [vector(12), vector(24), vector(36)]))
    }
    let (a_rotation, [a_position, a_speed, a_momentum]) = parse(a)?;
    let (b_rotation, [b_position, b_speed, b_momentum]) = parse(b)?;
    let mut error = a_position.distance(b_position);
    error += a_rotation.direction_up().distance(b_rotation.direction_up());
    error += a_rotation.direction().distance(b_rotation.direction());
    error += time * a_speed.distance(b_speed);
    error += time * a_momentum.distance(b_momentum);
    Some(error)
}

/// `NetworkUpdManPos`: four angles of gun and head, each one byte. `None` if one of them has
/// another size.
fn man_position(a: &[u8], b: &[u8]) -> Option<f32> {
    let (a, b): (&[u8; 4], &[u8; 4]) = (a.try_into().ok()?, b.try_into().ok()?);
    Some(a.iter().zip(b).fold(0.0, |error, (&a, &b)| {
        let steps = i32::from(a as i8) - i32::from(b as i8);
        let angle = steps as f32 * (std::f32::consts::PI / 127.0);
        (f64::from(error) + f64::from(angle.abs()) * MINOR) as f32
    }))
}

fn count<'v>(values: &mut impl Iterator<Item = Value<'v>>) -> usize {
    match values.next() {
        Some(Value::Count(count)) => count,
        _ => 0,
    }
}

/// Takes all of both, so that the next field finds its values.
fn texts_differ<'v>(
    a: &mut impl Iterator<Item = Value<'v>>,
    b: &mut impl Iterator<Item = Value<'v>>,
) -> bool {
    let (count_a, count_b) = (count(a), count(b));
    let common = count_a.min(count_b);
    let mut differ = count_a != count_b;
    a.by_ref().take(common).zip(b.by_ref().take(common)).for_each(|(a, b)| differ |= a != b);
    a.take(count_a - common).for_each(drop);
    b.take(count_b - common).for_each(drop);
    differ
}

fn magazines<'v>(
    a: &mut impl Iterator<Item = Value<'v>>,
    b: &mut impl Iterator<Item = Value<'v>>,
) -> f32 {
    fn next<'v>(values: &mut impl Iterator<Item = Value<'v>>) -> [i32; 3] {
        [(); 3].map(|()| match values.next() {
            Some(Value::Int(value)) => value,
            _ => 0,
        })
    }
    let (count_a, count_b) = (count(a), count(b));
    let common = count_a.min(count_b);
    let mut changed = count_a != count_b;
    let mut ammo = 0_i32;
    for _ in 0..common {
        let ([ammo_a, id_a @ ..], [ammo_b, id_b @ ..]) = (next(a), next(b));
        changed |= id_a != id_b;
        // DIVERGENCE: undefined in C++ if it overflows; it wraps here.
        ammo = ammo.wrapping_add(ammo_a.wrapping_sub(ammo_b).wrapping_abs());
    }
    a.take(3 * (count_a - common)).for_each(drop);
    b.take(3 * (count_b - common)).for_each(drop);
    if changed {
        MODE
    } else {
        (f64::from(ammo) * MINOR) as f32
    }
}
