//! Values of messages as bytes, their size, and how much two states differ: `NetworkMsg.cpp`,
//! `NetworkMsgContext.cpp`, `NetworkMsgFormat.hpp` and `WireBounds.hpp`.
//!
//! A message consists of the values that its format lists. Here it is a flat sequence of
//! [`Value`]s, where nested messages and arrays are spelled out: [`Writer`] turns it into bytes,
//! [`decode`] gets it back out of them, [`size`] counts the bytes, and [`Field::error`] compares
//! two of them. Nothing is allocated for a single value.
//!
//! C++ keeps `NetworkMessage` with its values, the formats, and `TransferMsg`, which connects both
//! with the objects of the game, and sends the bytes.
//!
//! What a value is, is up to the sender, so a message that was read can hold anything. Reading
//! goes on after something failed, and gives the values that C++ gives.

mod bounds;
mod crc;
mod error;
mod names;
mod read;
mod rotation;
mod size;
mod write;

pub use bounds::*;
pub use crc::crc;
pub use error::{Field, Measure, Mistakes};
pub use names::Names;
pub use read::{decode, Formats, Item, Reader, Sink};
pub use rotation::Rotation;
pub use size::{fixed_size, size};
pub use write::Writer;

use poseidon_core::math::{Matrix3, Vector3};

/// `NetworkDataType`: what an item of a format holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Int,
    Float,
    Text,
    Bytes,
    Time,
    Vector,
    Matrix,
    Ints,
    Floats,
    Texts,
    Sentence,
    Object,
    Objects,
    Id,
    Ids,
    Data,
}

impl Kind {
    const ALL: [Self; 17] = [
        Self::Bool,
        Self::Int,
        Self::Float,
        Self::Text,
        Self::Bytes,
        Self::Time,
        Self::Vector,
        Self::Matrix,
        Self::Ints,
        Self::Floats,
        Self::Texts,
        Self::Sentence,
        Self::Object,
        Self::Objects,
        Self::Id,
        Self::Ids,
        Self::Data,
    ];

    pub fn from_code(code: i32) -> Option<Self> {
        Self::ALL.get(usize::try_from(code).ok()?).copied()
    }
}

/// `NetworkCompressionType`. The default is another one for each kind of value: it is
/// [`Self::SMALL_SIGNED`] for numbers, a name of [`Names::Generic`] for text, and none for the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compression(pub i32);

impl Compression {
    pub const NONE: Self = Self(0);
    /// 7 bits to a byte, as many bytes as needed.
    pub const SMALL_UNSIGNED: Self = Self(1);
    /// The same with the sign in the lowest bit.
    pub const SMALL_SIGNED: Self = Self(2);
    pub const DEFAULT: Self = Self::SMALL_SIGNED;
    pub const NAME: Self = Self::DEFAULT;
    /// A name of [`Names::Moves`].
    pub const MOVE: Self = Self(3);
    /// Floats of a range. See [`Self::is_plain_float`].
    pub const FLOAT_0_TO_1: Self = Self(4);
    pub const FLOAT_0_TO_2: Self = Self(5);
    pub const FLOAT_M1_TO_P1: Self = Self(6);
    /// Floats that are mostly in a range.
    pub const FLOAT_MOSTLY_0_TO_1: Self = Self(7);
    pub const FLOAT_ANGLE: Self = Self(8);
    // The two for positions, 9 and 10, are never used and never work.
    pub const ROTATION: Self = Self(11);

    const COUNT: i32 = 12;

    /// Whether everything that has no compression of its own is sent as it is.
    fn is_plain(self) -> bool {
        matches!(self, Self::NONE | Self::DEFAULT)
    }

    /// Floats are always sent as they are, also with one of the compressions for them. C++ has code
    /// for those, but it is switched off except in [`size`].
    fn is_plain_float(self) -> bool {
        self.is_plain() || (Self::FLOAT_0_TO_1.0..=Self::FLOAT_ANGLE.0).contains(&self.0)
    }
}

/// `NetworkId`: an object by the player who made it, and its number there.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Id {
    pub creator: i32,
    pub id: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    /// Where a value could not be read at all: text, data of a kind that does not exist, or a
    /// nested message without a format.
    Nothing,
    Bool(bool),
    /// A `char` outside of [`Self::Bytes`].
    Byte(u8),
    Int(i32),
    Float(f32),
    Text(&'a [u8]),
    /// Text that was sent as its number in a table. A number that is too large stands for no text.
    Name(Names, usize),
    /// In milliseconds.
    Time(i32),
    Vector(Vector3),
    Matrix(Matrix3),
    Id(Id),
    Bytes(&'a [u8]),
    /// `Bytes` that could not be read. C++ has an array of zeros.
    ZeroBytes(usize),
    Ints(&'a [i32]),
    Floats(&'a [f32]),
    Ids(&'a [Id]),
    /// An array whose elements follow one by one. `decode` gives all arrays but `Bytes` like
    /// this. The elements are two values for sentences (`Text`, `Float`) and all values of a
    /// message for nested messages. Received texts and sentences end early at a `Nothing`.
    Count(usize),
    /// A nested message, whose values follow. Only `decode` gives this one.
    Object,
    /// Kind and compression of the value that follows, `NetworkDataWithFormat`. Nested messages
    /// are given as the number of their format.
    Data(Kind, Compression),
}

/// What C++ writes an error into the log about, and carries on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// "Unsupported compression method"
    Unsupported(Compression),
    /// A number of a rotation is infinite.
    NotFinite,
    /// It is below -1 by more than a rounding error.
    TooSmall,
    /// It is above 1 by more than a rounding error.
    TooLarge,
}

#[cfg(test)]
mod tests;
