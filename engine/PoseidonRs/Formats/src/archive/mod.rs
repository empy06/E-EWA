//! `ParamArchive`: the layer that saved games, missions (`mission.sqm`), campaign progress and
//! user profiles go through. It stores objects in a [`ParamFile`](crate::paramfile::ParamFile).
//!
//! Replaces `engine/Poseidon/IO/Serialization/ParamArchive.{hpp,cpp}`, `SerializeClass.hpp` and
//! `SerializeBinExt.{hpp,cpp}`, and `SoundPars::Serialize` of `IO/ParamFileExt.cpp`.
//!
//! ```
//! use poseidon_formats::archive::{Archive, LoadArchive, Result, SaveArchive, Serialize};
//!
//! #[derive(Debug, Default, PartialEq)]
//! struct Marker {
//!     name: Vec<u8>,
//!     position: [f32; 3],
//!     size: f32,
//! }
//!
//! impl<C> Serialize<C> for Marker {
//!     fn serialize(&mut self, ar: &mut Archive<'_, C>) -> Result {
//!         ar.value("name", &mut self.name, 1)?;
//!         ar.value("position", &mut self.position, 1)?;
//!         ar.value_or("a", &mut self.size, 1, 1.0)
//!     }
//! }
//!
//! let mut marker = Marker { name: b"base".to_vec(), position: [1.0, 2.0, 3.0], size: 1.0 };
//! let mut save = SaveArchive::new(11);
//! save.archive(&mut ()).class("Marker", &mut marker, 1)?;
//! let bytes = save.to_binary();
//!
//! let mut load = LoadArchive::new();
//! load.parse_binary(&bytes)?;
//! let mut loaded = Marker::default();
//! load.both_passes(&mut (), |ar| ar.class("Marker", &mut loaded, 1))?;
//! assert_eq!(loaded, marker);
//! # Ok::<(), poseidon_formats::archive::Error>(())
//! ```
//!
//! # One description for loading and saving
//!
//! As in C++, a type has one [`Serialize::serialize`] that works in both directions, so the two
//! cannot drift apart. An [`Archive`] stands for one class of the file. Its methods either store
//! a field or replace it, and what they do depends on the direction, the pass and the version:
//!
//! | C++ | here |
//! |---|---|
//! | `Serialize(name, value, version)` | [`value`](Archive::value) |
//! | ... with a default | [`value_or`](Archive::value_or) |
//! | `SerializeEnum` | [`enum_value`](Archive::enum_value), [`enum_value_or`](Archive::enum_value_or), [`enum_by_names`](Archive::enum_by_names) |
//! | `Matrix4`, `Color` | [`matrix`](Archive::matrix), [`color`](Archive::color) |
//! | `SerializeArray` | [`array`](Archive::array), [`vectors`](Archive::vectors) |
//! | a `SerializeClass` | [`class`](Archive::class) |
//! | `Ref`, `SRef`, and arrays of them | [`object`](Archive::object), [`objects`](Archive::objects) |
//! | `AutoArray`, `SerializeDef`, `MapStringToClass` | [`items`](Archive::items), [`items_or_default`](Archive::items_or_default), [`map`](Archive::map) |
//! | `SerializeRef`, `SerializeRefs` | [`reference`](Archive::reference), [`references`](Archive::references) |
//! | `OpenSubclass`, `CloseSubclass` | [`subclass`](Archive::subclass) |
//! | `SetParams`, `GetParams` | [`context`](Archive::context), [`with_context`](Archive::with_context) |
//!
//! The rules are those of C++:
//!
//! * A field that is newer than the archive (`min_version`) is skipped, or gets its default.
//! * A field that equals its default is not written, and one that is missing gets the default.
//! * Without a default, a missing entry is [`Error::NoEntry`]. Arrays, objects and references
//!   are the exception: they become empty.
//! * Everything is loaded twice. Plain values are read in the first pass, references in the
//!   second, when all objects exist. Classes and objects are entered in both.
//! * Bit fields need a copy: `let mut dead = self.dead(); ar.value_or("dead", &mut dead, 1,
//!   false)?; self.set_dead(dead);`
//!
//! # References
//!
//! The objects of the game are not part of this module. [`Object`] says how to create one from
//! its saved form (C++: `CreateObject`), and [`Reference`] how to save something that finds it
//! again (`SaveRef`, `LoadRef`). Both can use the context `C` of the archive, which takes the
//! place of `GWorld`, `GLandscape` and the untyped `void*` of `SetParams`. A `Reference` is
//! meant to be a small handle, such as an id, rather than a Rust reference or an `Rc`.
//!
//! # Left out
//!
//! * `Save(const char*)` and `SaveBin(const char*)`, as far as they write the file: write the
//!   result of [`SaveArchive::to_text`] or [`SaveArchive::to_binary`]. Neither C++ function
//!   packs, encrypts or signs, and there is no other form of an archive. The binary one is
//!   smaller only because [`ParamFile::to_binary`](crate::paramfile::ParamFile::to_binary)
//!   stores each text once.
//! * `QStreamExt.cpp`: it connects `QOFStream` to the clipboard of SDL, which has nothing to do
//!   with files.
//! * `StringIds.hpp` and `ThreadSync`: not serialization.
//! * The free function template `Serialize(ar, name, value, minVersion, defValue)`: nothing
//!   uses it. Write a function that takes an [`Archive`] instead, as `VehicleAI.cpp` does.
//! * Log lines, and `CloseSubclass`, which only frees memory.

mod binary;
mod cursor;
mod file;
mod lists;
#[cfg(test)]
mod tests;
mod value;

pub use binary::{load_matrix3, load_matrix4, load_vector, save_vectors};
pub use cursor::{Archive, Mode, Pass, MAX_MISSING_ITEMS};
pub use file::{LoadArchive, SaveArchive};
pub use value::{Color, Element, EnumNames, Matrix4, Time, TimeSec, Value, Vector3};

use crate::paramfile::Sound;

/// `LSError` without `LSOK`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    FileNotFound,
    BadFile,
    /// An entry of the wrong kind, or an unknown name of an enum.
    Structure,
    UnsupportedFormat,
    VersionTooNew,
    VersionTooOld,
    DiskFull,
    AccessDenied,
    DiskError,
    /// A required entry is missing.
    NoEntry,
    /// A mission needs an addon that is not there.
    NoAddOn,
    Unknown,
}

impl std::fmt::Display for Error {
    /// `GetErrorName`. The text for a full disk is wrong and `LSNoAddOn` has none, as in C++.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::FileNotFound | Self::DiskFull => "No such file",
            Self::BadFile => "Bad file (CRC, ...)",
            Self::Structure => "Bad file structure",
            Self::UnsupportedFormat => "Unsupported format",
            Self::VersionTooNew => "Version is too new",
            Self::VersionTooOld => "Version is too old",
            Self::AccessDenied => "Access denied",
            Self::DiskError => "Disk error",
            Self::NoEntry => "No entry",
            Self::NoAddOn | Self::Unknown => "Unknown error",
        })
    }
}

impl std::error::Error for Error {}

/// [`Archive::error_context`] says where in the file an error happened.
pub type Result<T = ()> = std::result::Result<T, Error>;

/// `SerializeClass`: something that is stored as a class of its own.
///
/// `C` is the context that the type needs. Leave it generic if there is no such need.
pub trait Serialize<C> {
    /// Load or save all fields; see the [module documentation](self).
    fn serialize(&mut self, ar: &mut Archive<'_, C>) -> Result;

    /// `IsDefaultValue`: whether [`Archive::items_or_default`] can leave this out. `list` is the
    /// class around the items.
    fn is_default(&self, _list: &Archive<'_, C>) -> bool {
        false
    }

    /// `LoadDefaultValues`: called instead of [`Self::serialize`], **in both passes**, for an
    /// item that was left out.
    fn load_default(&mut self, _list: &mut Archive<'_, C>) {}
}

impl<C, T: Serialize<C> + ?Sized> Serialize<C> for Box<T> {
    fn serialize(&mut self, ar: &mut Archive<'_, C>) -> Result {
        (**self).serialize(ar)
    }

    fn is_default(&self, list: &Archive<'_, C>) -> bool {
        (**self).is_default(list)
    }

    fn load_default(&mut self, list: &mut Archive<'_, C>) {
        (**self).load_default(list);
    }
}

/// An object that is created while loading: what C++ holds in a `Ref` or `SRef`. For a class
/// hierarchy, implement it for `Box<dyn Base>`.
pub trait Object<C>: Serialize<C> + Sized {
    /// `CreateObject`: read what is needed to make the right kind of object, or to find an
    /// existing one. Its [`Serialize::serialize`] is called next, on the same class. `None`
    /// leaves the place empty, which is no error.
    fn create(ar: &mut Archive<'_, C>) -> Option<Self>;
}

/// A handle to an object that is stored elsewhere: what C++ holds in a `Ref`, `Link` or `LLink`
/// and passes to `SerializeRef`.
pub trait Reference<C>: Sized {
    /// `SaveRef`: store what [`Self::load`] needs.
    fn save(&self, ar: &mut Archive<'_, C>) -> Result;

    /// `LoadRef`: find the object. Called in the second pass, when all objects exist, but with
    /// an archive that says it is the first, so that values can be read. `None` if there is no
    /// such object or, as with the `dynamic_cast` in C++, if it is of another type.
    fn load(ar: &mut Archive<'_, C>) -> Option<Self>;

    /// Whether the object still exists. A `Link` or `LLink` to a deleted object is null and is
    /// not saved.
    fn exists(&self, _context: &C) -> bool {
        true
    }
}

/// `SoundPars::Serialize`
impl<C> Serialize<C> for Sound {
    fn serialize(&mut self, ar: &mut Archive<'_, C>) -> Result {
        ar.value("name", &mut self.name, 1)?;
        ar.value("vol", &mut self.volume, 1)?;
        ar.value("freq", &mut self.frequency, 1)?;
        ar.value("volRnd", &mut self.volume_random, 1)?;
        ar.value("freqRnd", &mut self.frequency_random, 1)
    }
}
