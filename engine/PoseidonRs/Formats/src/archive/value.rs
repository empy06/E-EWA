//! Types of values, and how each is stored.

use crate::paramfile::{ClassMut, Entry, ValueMut, ValueRef};

use super::{Error, Result};

/// `Vector3`. Stored as an array of three numbers.
pub type Vector3 = [f32; 3];

/// `Color`: red, green, blue and alpha.
pub type Color = [f32; 4];

/// `Matrix4`: a rotation and a position, as the columns that C++ stores.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Matrix4 {
    pub aside: Vector3,
    pub up: Vector3,
    pub dir: Vector3,
    pub position: Vector3,
}

impl Matrix4 {
    /// `MIdentity`
    pub const IDENTITY: Self = Self {
        aside: [1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        dir: [0.0, 0.0, 1.0],
        position: [0.0; 3],
    };
}

/// Game time in milliseconds. In the file it is the number of seconds from the time at which
/// the game was saved ([`Archive::now`](super::Archive::now)), as a float. So a time that is far
/// from it loses precision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(pub i32);

impl Time {
    /// `TIME_MAX`
    pub const MAX: Self = Self(i32::MAX);
    /// `TIME_MIN`
    pub const MIN: Self = Self(-i32::MAX);

    fn to_seconds_from(self, now: Self) -> f32 {
        (1e-3 * (i64::from(self.0) - i64::from(now.0)) as f64) as f32
    }

    /// DIVERGENCE: undefined in C++ if the milliseconds do not fit into 64 bits, or are not a
    /// number. This gives what C++ gives on x86 for all but a negative `now`: [`Time::MIN`].
    fn from_seconds(seconds: f32, now: Self) -> Self {
        const LIMIT: f64 = 9_223_372_036_854_775_808.0; // 2^63
        let ms = 1e3 * f64::from(seconds);
        if !(-LIMIT..LIMIT).contains(&ms) {
            return Self::MIN;
        }
        let time = (ms as i64).saturating_add(i64::from(now.0));
        Self(time.clamp(i64::from(Self::MIN.0), i64::from(Self::MAX.0)) as i32)
    }
}

/// Game time in whole seconds, for large tables. Stored like [`Time`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct TimeSec(pub i16);

impl TimeSec {
    /// `TIMESEC_MAX`
    pub const MAX: Self = Self(i16::MAX);
    /// `TIMESEC_MIN`
    pub const MIN: Self = Self(-i16::MAX);
}

impl From<TimeSec> for Time {
    fn from(time: TimeSec) -> Self {
        Self(i32::from(time.0) * 1000)
    }
}

impl From<Time> for TimeSec {
    fn from(time: Time) -> Self {
        let max = i32::from(i16::MAX);
        Self((time.0 / 1000).clamp(-max, max) as i16)
    }
}

/// A value that takes one entry, for [`Archive::value`](super::Archive::value).
///
/// An entry of another type is converted as [`Entry`] does it, so that a number where a text
/// belongs is no error. An entry that is no value at all reads as 0 or "".
pub trait Value: PartialEq + Sized {
    /// `now` is the current game time.
    fn load(entry: Entry<'_>, now: Time) -> Result<Self>;

    /// An entry that exists already keeps its type; see
    /// [`ClassMut::add_text`](crate::paramfile::ClassMut::add_text).
    fn save(&self, class: &mut ClassMut<'_>, name: &[u8], now: Time);
}

impl Value for bool {
    fn load(entry: Entry<'_>, _: Time) -> Result<Self> {
        Ok(entry.int() != 0)
    }

    fn save(&self, class: &mut ClassMut<'_>, name: &[u8], _: Time) {
        class.add_int(name, (*self).into());
    }
}

impl Value for i32 {
    fn load(entry: Entry<'_>, _: Time) -> Result<Self> {
        Ok(entry.int())
    }

    fn save(&self, class: &mut ClassMut<'_>, name: &[u8], _: Time) {
        class.add_int(name, *self);
    }
}

/// Larger numbers keep their lowest eight bits.
impl Value for u8 {
    fn load(entry: Entry<'_>, _: Time) -> Result<Self> {
        Ok(entry.int() as Self)
    }

    fn save(&self, class: &mut ClassMut<'_>, name: &[u8], _: Time) {
        class.add_int(name, (*self).into());
    }
}

impl Value for f32 {
    fn load(entry: Entry<'_>, _: Time) -> Result<Self> {
        Ok(entry.float())
    }

    fn save(&self, class: &mut ClassMut<'_>, name: &[u8], _: Time) {
        class.add_float(name, *self);
    }
}

impl Value for Vec<u8> {
    fn load(entry: Entry<'_>, _: Time) -> Result<Self> {
        Ok(entry.text().into_owned())
    }

    fn save(&self, class: &mut ClassMut<'_>, name: &[u8], _: Time) {
        class.add_text(name, self);
    }
}

impl Value for Time {
    fn load(entry: Entry<'_>, now: Time) -> Result<Self> {
        Ok(Self::from_seconds(entry.float(), now))
    }

    fn save(&self, class: &mut ClassMut<'_>, name: &[u8], now: Time) {
        class.add_float(name, self.to_seconds_from(now));
    }
}

impl Value for TimeSec {
    fn load(entry: Entry<'_>, now: Time) -> Result<Self> {
        Ok(Time::load(entry, now)?.into())
    }

    fn save(&self, class: &mut ClassMut<'_>, name: &[u8], now: Time) {
        Time::from(*self).save(class, name, now);
    }
}

impl Value for Vector3 {
    fn load(entry: Entry<'_>, _: Time) -> Result<Self> {
        if entry.len() != 3 {
            return Err(Error::Structure);
        }
        Ok(std::array::from_fn(|i| entry.at(i).float()))
    }

    fn save(&self, class: &mut ClassMut<'_>, name: &[u8], _: Time) {
        save_array(class, name, self);
    }
}

/// An element of [`Archive::array`](super::Archive::array).
pub trait Element: Sized {
    fn load(value: ValueRef<'_>) -> Self;
    fn save(&self, array: &mut ValueMut<'_>);
}

impl Element for bool {
    fn load(value: ValueRef<'_>) -> Self {
        value.bool()
    }

    fn save(&self, array: &mut ValueMut<'_>) {
        array.push_int((*self).into());
    }
}

impl Element for i32 {
    fn load(value: ValueRef<'_>) -> Self {
        value.int()
    }

    fn save(&self, array: &mut ValueMut<'_>) {
        array.push_int(*self);
    }
}

impl Element for f32 {
    fn load(value: ValueRef<'_>) -> Self {
        value.float()
    }

    fn save(&self, array: &mut ValueMut<'_>) {
        array.push_float(*self);
    }
}

impl Element for Vec<u8> {
    fn load(value: ValueRef<'_>) -> Self {
        value.text().into_owned()
    }

    fn save(&self, array: &mut ValueMut<'_>) {
        array.push_text(self);
    }
}

/// Nothing is stored if there is another kind of entry with this name.
///
/// DIVERGENCE: the same goes for a read-only class, where C++ uses a null pointer. That needs an
/// `access` entry in a file that is parsed before saving.
pub(super) fn save_array<T: Element>(class: &mut ClassMut<'_>, name: &[u8], values: &[T]) {
    if let Some(mut array) = class.add_array(name) {
        values.iter().for_each(|value| value.save(&mut array));
    }
}

/// An enum that is stored by name (`GetEnumNames`).
pub trait EnumNames: Copy + PartialEq + 'static {
    /// A value may have several names: the first is saved, all are understood. One without a
    /// name is saved as `ERROR`, which cannot be loaded.
    const NAMES: &'static [(&'static str, Self)];
}
