//! `ParamFile`: the engine's class-based config format, as text and as binary (`raP`).
//!
//! Replaces `engine/Poseidon/IO/ParamFile/` and `engine/Poseidon/IO/ParamFileExt.{hpp,cpp}`.
//!
//! ```
//! use poseidon_formats::paramfile::ParamFile;
//!
//! let mut config = ParamFile::new();
//! config.parse(b"class Car { speed = 90; }; class Van: Car { seats[] = {1, 2}; };")?;
//! let van = config.root().class("Van").expect("just parsed");
//! assert_eq!(van.int("speed"), 90); // C++: van >> "speed"
//! assert_eq!(van.find("SEATS").expect("ignores case").at(1).int(), 2);
//! # Ok::<(), poseidon_formats::paramfile::ParamError>(())
//! ```
//!
//! # Ownership
//!
//! C++ classes own their entries and point back to their parent and base class. Here a
//! [`ParamFile`] owns all of its classes in one array, and parent, base and child links are
//! [`ClassId`]s, which are indexes into it. To read, use [`Class`], [`Entry`] and [`ValueRef`]:
//! small `Copy` views that borrow the file. To write, go through [`ParamFile::class_mut`].
//! Keep a `ClassId`, not a view, where C++ keeps a `ParamClass*`. An id is valid until the file
//! is cleared or loaded again.
//!
//! This makes links safe and cheap to change while the file is edited, which reference counted
//! nodes would not. It has two consequences:
//!
//! * A deleted class stays in the array while the file lives, so classes that inherit from it
//!   keep working. In C++ their base pointer dangles.
//! * A base class must be in the same file. C++ allows any pointer, and uses that in one place
//!   (`OptionsUIApp.cpp`, the injected Mods button).
//!
//! # Missing entries
//!
//! C++ `>>` never fails: it returns an error object that reads as 0 or "" and also claims to be
//! an empty class. Here [`Class::find`] returns an `Option`, and [`Class::int`],
//! [`Class::float`], [`Class::bool`] and [`Class::text`] read an entry the way
//! `int x = cls >> "name"` does.
//!
//! # What other parts of the engine supply
//!
//! * [`Files`]: opening files, and the preprocessor (`IO/PreprocC`). The default is the built-in
//!   one of `ParamFileUsePreprocDefault.cpp`, which copies the file.
//! * [`Evaluator`]: expressions (`ParamFileEval.cpp`). The default gives 0.
//! * [`Localizer`]: the stringtable (`ParamFileStringtable.cpp`). The default gives the key.
//!
//! # Left out
//!
//! * `SoundPars::Serialize`: belongs to the port of `ParamArchive`.
//! * The versions of `Save`, `SaveBin` and `ParseBin` that open a file or a `QFBank` themselves:
//!   write [`ParamFile::to_text`] or [`ParamFile::to_binary`], load with
//!   [`ParamFile::load_binary`].
//! * The log lines that `AccessDenied` writes. [`ClassMut`] just does nothing.
//! * `Compact` and the `Reserve` functions, which only manage memory, and the empty
//!   `Diagnostics`.
//! * `ParamClass::GetValue(name)`, which C++ declares but never defines.
//! * `InitLibraryElement.hpp` and the `SetDefault...` functions: they register globals. Pass
//!   the traits to [`ParamFile::with`].

mod binary;
mod crc;
mod ext;
mod hooks;
mod localized;
mod number;
mod parse;
mod save;
#[cfg(test)]
mod tests;
mod tree;
mod update;
mod value;
mod visible;

pub use crc::Crc32;
pub use ext::*;
pub use hooks::{Evaluator, Files, Localizer, NoEvaluator, NoStringtable};
pub use localized::LocalizedString;
pub use tree::{AccessMode, Class, ClassId, ClassMut, Entry, ParamFile};
pub use value::{Text, Value, ValueMut, ValueRef};
pub use visible::{FilteredClass, OwnerList, Visibility};

use poseidon_core::serialize::SerializeError;

/// How deeply classes and arrays, counted together, may be nested in a file.
///
/// DIVERGENCE: C++ recurses until the stack overflows. With the usual 8 MiB on Linux that takes
/// about 1800 classes or 4000 arrays, and less on Windows. This limit is lower, so that a debug
/// build stays within the 2 MiB of a Rust thread.
pub const MAX_DEPTH: usize = 512;

/// What C++ passes to `ErrorMessage` while it carries on: a log line normally, the end of the
/// program under `--strict`.
pub type Messages = Vec<String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamError {
    NotFound,
    /// The preprocessor refused the file (`LSStructure`).
    Preprocess,
    Binary(SerializeError),
    /// Nested deeper than [`MAX_DEPTH`].
    TooDeep,
    /// A damaged binary file claims far more entries than it has data for.
    TooManyEntries,
}

impl std::fmt::Display for ParamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => f.write_str("file not found"),
            Self::Preprocess => f.write_str("preprocessing failed"),
            Self::Binary(e) => e.fmt(f),
            Self::TooDeep => write!(f, "nested deeper than {MAX_DEPTH} levels"),
            Self::TooManyEntries => f.write_str("too many entries for the size of the file"),
        }
    }
}

impl std::error::Error for ParamError {}
