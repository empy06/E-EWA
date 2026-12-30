//! [`Archive`]: one class of an archive, and the entries in it that take one value.

use poseidon_core::text::{eq_ignore_case, until_nul};

use crate::paramfile::{Class, ClassId, ParamFile};

use super::value::{save_array, Color, EnumNames, Matrix4, Time, Value};
use super::{Error, Result, Serialize};

/// Loading happens twice: values and objects first, then the references between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    First,
    Second,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Save,
    Load(Pass),
}

/// What all classes of an archive share.
#[derive(Debug)]
pub(super) struct State {
    pub(super) file: ParamFile,
    pub(super) version: i32,
    pub(super) now: Time,
    pub(super) error_context: Vec<u8>,
    /// Items that were created although the file does not have them.
    pub(super) missing_items: usize,
    pub(super) max_missing_items: usize,
}

/// How many items a file may say it has without having them.
///
/// DIVERGENCE: C++ creates as many as the number in the file says, however much memory that
/// takes. Beyond this limit, loading ends with [`Error::Structure`]. Leaving items out is normal
/// in [`Archive::items_or_default`], where the visibility between 8000 by 8000 units stays below
/// this.
pub const MAX_MISSING_ITEMS: usize = 1 << 26;

impl State {
    pub(super) fn new(file: ParamFile, version: i32) -> Self {
        Self {
            file,
            version,
            now: Time::default(),
            error_context: Vec::new(),
            missing_items: 0,
            max_missing_items: MAX_MISSING_ITEMS,
        }
    }

    pub(super) const fn has_too_many_items(&self) -> bool {
        self.missing_items > self.max_missing_items
    }

    /// `OnError`
    pub(super) fn fail(&mut self, class: ClassId, error: Error, name: &[u8]) -> Error {
        // C++ means to leave the member out if `name` is empty, but does not: the path ends in ".".
        self.error_context = self.file.class(class).context(Some(until_nul(name)));
        error
    }
}

/// One class of an archive that is being loaded or saved: `ParamArchive`. The
/// [module documentation](super) has an overview.
pub struct Archive<'a, C = ()> {
    pub(super) state: &'a mut State,
    pub(super) class: ClassId,
    pub(super) mode: Mode,
    context: &'a mut C,
}

impl<'a, C> Archive<'a, C> {
    pub(super) fn new(state: &'a mut State, mode: Mode, context: &'a mut C) -> Self {
        Self { state, class: ClassId::ROOT, mode, context }
    }

    pub const fn mode(&self) -> Mode {
        self.mode
    }

    pub const fn is_saving(&self) -> bool {
        matches!(self.mode, Mode::Save)
    }

    pub const fn is_loading(&self) -> bool {
        !self.is_saving()
    }

    /// Whether this is loading in the first pass, the one that reads values.
    pub const fn is_first_pass(&self) -> bool {
        matches!(self.mode, Mode::Load(Pass::First))
    }

    /// Whether this is loading in the second pass, the one that reads references.
    pub const fn is_second_pass(&self) -> bool {
        matches!(self.mode, Mode::Load(Pass::Second))
    }

    /// `FirstPass`, `SecondPass`: for this class and those that are opened from it later. Lets
    /// a type read a value in the second pass, for instance. Nothing happens when saving.
    pub fn set_pass(&mut self, pass: Pass) {
        if self.is_loading() {
            self.mode = Mode::Load(pass);
        }
    }

    /// `GetArVersion`: when saving, the version to write.
    pub const fn version(&self) -> i32 {
        self.state.version
    }

    /// The game time that stored [`Time`]s are relative to (C++: `Glob.time`).
    pub const fn now(&self) -> Time {
        self.state.now
    }

    /// Change the game time, for the whole archive. A saved game contains the time at which it
    /// was saved. Only what is loaded afterwards is relative to it.
    pub fn set_now(&mut self, now: Time) {
        self.state.now = now;
    }

    /// `GetParams`
    pub fn context(&mut self) -> &mut C {
        self.context
    }

    /// `SetParams`: this class with another context.
    pub fn with_context<'b, D>(&'b mut self, context: &'b mut D) -> Archive<'b, D> {
        Archive { state: self.state, class: self.class, mode: self.mode, context }
    }

    /// Like [`Self::with_context`], for a context that is part of the current one.
    pub fn map_context<'b, D>(
        &'b mut self,
        part: impl FnOnce(&'b mut C) -> &'b mut D,
    ) -> Archive<'b, D> {
        Archive {
            state: self.state,
            class: self.class,
            mode: self.mode,
            context: part(self.context),
        }
    }

    /// The class itself, for what the other functions do not cover.
    pub fn class_view(&self) -> Class<'_> {
        self.state.file.class(self.class)
    }

    /// `GetErrorContext`: the path of the last entry that caused an error. Empty after an entry
    /// was replaced by its default. An error that did not come from an archive function, but
    /// was made up by the caller, does not change it.
    ///
    /// Unlike in C++, where it is global, it does not outlive the archive.
    pub fn error_context(&self) -> &[u8] {
        &self.state.error_context
    }

    /// `OnError`: make `name` in this class the error context, and return `error`.
    pub fn fail(&mut self, error: Error, name: impl AsRef<[u8]>) -> Error {
        self.state.fail(self.class, error, name.as_ref())
    }

    pub(super) fn is_newer(&self, min_version: i32) -> bool {
        self.version() < min_version
    }

    pub(super) fn at(&mut self, class: ClassId) -> Archive<'_, C> {
        Archive { state: self.state, class, mode: self.mode, context: self.context }
    }

    pub(super) fn open(&mut self, name: &[u8]) -> Option<ClassId> {
        if self.is_saving() {
            self.state.file.class_mut(self.class).add_class(name)
        } else {
            self.class_view().class(name).map(Class::id)
        }
    }

    pub(super) fn require(&mut self, name: &[u8]) -> Result<ClassId> {
        self.open(name).ok_or_else(|| self.fail(Error::NoEntry, name))
    }

    /// `IsSubclass`: whether there is an entry with this name, not necessarily a class. Always
    /// true when saving.
    pub fn has(&self, name: impl AsRef<[u8]>) -> bool {
        self.is_saving() || self.class_view().find(name).is_some()
    }

    /// `OpenSubclass`: a class inside this one, created when saving. `None` if there is none,
    /// or if the entry is not a class.
    ///
    /// This does not set the error context. Most callers want [`Self::class`].
    pub fn subclass(&mut self, name: impl AsRef<[u8]>) -> Option<Archive<'_, C>> {
        let class = self.open(name.as_ref())?;
        Some(self.at(class))
    }

    /// `Serialize` of a `SerializeClass`: something that is part of the current type but stored
    /// as a class of its own. It must be there when loading.
    pub fn class<T>(&mut self, name: impl AsRef<[u8]>, value: &mut T, min_version: i32) -> Result
    where
        T: Serialize<C> + ?Sized,
    {
        if self.is_newer(min_version) {
            return Ok(());
        }
        let class = self.require(name.as_ref())?;
        value.serialize(&mut self.at(class))
    }

    /// The macro `PARS_4_TO_3`.
    fn or_default<T: PartialEq>(
        &mut self,
        value: &mut T,
        min_version: i32,
        default: T,
        serialize: impl FnOnce(&mut Self, &mut T) -> Result,
    ) -> Result {
        if self.is_newer(min_version) {
            if self.is_loading() {
                *value = default;
            }
            return Ok(());
        }
        if self.is_saving() && *value == default {
            return Ok(());
        }
        match serialize(self, value) {
            Err(Error::NoEntry) => {
                *value = default;
                self.state.error_context.clear();
                Ok(())
            }
            result => result,
        }
    }

    /// The macro `PARS_4_TO_3_NODEFAULTS`: unlike with [`Self::or_default`], a field that equals
    /// its default is written too.
    fn or_default_saved<T>(
        &mut self,
        value: &mut T,
        min_version: i32,
        default: T,
        serialize: impl FnOnce(&mut Self, &mut T) -> Result,
    ) -> Result {
        if self.is_newer(min_version) {
            if self.is_loading() {
                *value = default;
            }
            return Ok(());
        }
        match serialize(self, value) {
            Err(Error::NoEntry) => {
                *value = default;
                self.state.error_context.clear();
                Ok(())
            }
            result => result,
        }
    }

    /// `Serialize(name, value, minVersion)`: a number, text, vector or time. It must be there
    /// when loading, unless the archive is older than `min_version`; then `value` stays as it
    /// is.
    pub fn value<T: Value>(
        &mut self,
        name: impl AsRef<[u8]>,
        value: &mut T,
        min_version: i32,
    ) -> Result {
        if self.is_newer(min_version) {
            return Ok(());
        }
        let (name, now) = (name.as_ref(), self.now());
        match self.mode {
            Mode::Save => value.save(&mut self.state.file.class_mut(self.class), name, now),
            Mode::Load(Pass::First) => {
                let entry = self.class_view().find(name);
                let loaded = entry.ok_or(Error::NoEntry).and_then(|entry| T::load(entry, now));
                *value = loaded.map_err(|e| self.fail(e, name))?;
            }
            Mode::Load(Pass::Second) => {}
        }
        Ok(())
    }

    /// `Serialize(name, value, minVersion, defValue)`: like [`Self::value`], but a value that is
    /// equal to `default` is not written, and one that is missing or newer than the archive
    /// becomes `default`.
    ///
    /// If [`SaveArchive::parse`](super::SaveArchive::parse) was used, a value that is equal to
    /// the default leaves the old one in the file, as in C++.
    pub fn value_or<T: Value>(
        &mut self,
        name: impl AsRef<[u8]>,
        value: &mut T,
        min_version: i32,
        default: T,
    ) -> Result {
        self.or_default(value, min_version, default, |ar, value| ar.value(name, value, min_version))
    }

    /// `SerializeEnum` without a default: an enum, stored by name. Case does not matter when
    /// loading. A name that is not known is [`Error::Structure`].
    pub fn enum_value<T: EnumNames>(
        &mut self,
        name: impl AsRef<[u8]>,
        value: &mut T,
        min_version: i32,
    ) -> Result {
        self.enum_by_names(name, value, min_version, T::NAMES)
    }

    /// `SerializeEnum` with a default. As with [`Self::value_or`], it replaces an entry that is
    /// missing, but not one with an unknown name.
    pub fn enum_value_or<T: EnumNames>(
        &mut self,
        name: impl AsRef<[u8]>,
        value: &mut T,
        min_version: i32,
        default: T,
    ) -> Result {
        self.or_default(value, min_version, default, |ar, value| {
            ar.enum_value(name, value, min_version)
        })
    }

    /// `SerializeEnumValue`: like [`Self::enum_value`], for names that are not constant.
    pub fn enum_by_names<T: Copy + PartialEq, N: AsRef<[u8]>>(
        &mut self,
        name: impl AsRef<[u8]>,
        value: &mut T,
        min_version: i32,
        names: &[(N, T)],
    ) -> Result {
        if self.is_newer(min_version) || self.is_second_pass() {
            return Ok(());
        }
        let name = name.as_ref();
        let mut text = Vec::new();
        if self.is_saving() {
            let known = names.iter().find(|(_, other)| other == value);
            text = known.map_or(&b"ERROR"[..], |(text, _)| text.as_ref()).to_vec();
        }
        self.value(name, &mut text, min_version)?;
        if self.is_loading() {
            let known = names.iter().find(|(other, _)| eq_ignore_case(other.as_ref(), &text));
            *value = known.ok_or_else(|| self.fail(Error::Structure, name))?.1;
        }
        Ok(())
    }

    /// `Serialize` of a `Matrix4`: a class with four vectors.
    ///
    /// DIVERGENCE: the vectors have a minimum version of 1. With an older archive and a
    /// `min_version` that allows it, C++ sets the matrix from uninitialised memory. Here it
    /// stays as it is.
    pub fn matrix(
        &mut self,
        name: impl AsRef<[u8]>,
        value: &mut Matrix4,
        min_version: i32,
    ) -> Result {
        if self.is_newer(min_version) {
            return Ok(());
        }
        // It must be there even in the second pass.
        let class = self.require(name.as_ref())?;
        let mut ar = self.at(class);
        let mut new = *value;
        ar.value("pos", &mut new.position, 1)?;
        ar.value("dir", &mut new.dir, 1)?;
        ar.value("up", &mut new.up, 1)?;
        ar.value("aside", &mut new.aside, 1)?;
        *value = new;
        Ok(())
    }

    /// Like [`Self::value_or`], but the matrix is always written.
    pub fn matrix_or(
        &mut self,
        name: impl AsRef<[u8]>,
        value: &mut Matrix4,
        min_version: i32,
        default: Matrix4,
    ) -> Result {
        self.or_default_saved(value, min_version, default, |ar, value| {
            ar.matrix(name, value, min_version)
        })
    }

    /// `Serialize` of a `Color`: an array of four numbers. Further ones are ignored.
    pub fn color(&mut self, name: impl AsRef<[u8]>, value: &mut Color, min_version: i32) -> Result {
        // The array inside has a minimum version of its own.
        let has_array = !self.is_newer(1);
        if self.is_newer(min_version) || self.is_saving() && !has_array {
            return Ok(());
        }
        let name = name.as_ref();
        match self.mode {
            Mode::Save => save_array(&mut self.state.file.class_mut(self.class), name, value),
            Mode::Load(Pass::First) => {
                let entry = self.class_view().find(name);
                let loaded = match entry {
                    None => Err(Error::NoEntry),
                    Some(entry) if !has_array || entry.len() < 4 => Err(Error::Structure),
                    Some(entry) => Ok(std::array::from_fn(|i| entry.at(i).float())),
                };
                *value = loaded.map_err(|e| self.fail(e, name))?;
            }
            Mode::Load(Pass::Second) => {}
        }
        Ok(())
    }

    /// Like [`Self::value_or`], but the colour is always written.
    pub fn color_or(
        &mut self,
        name: impl AsRef<[u8]>,
        value: &mut Color,
        min_version: i32,
        default: Color,
    ) -> Result {
        self.or_default_saved(value, min_version, default, |ar, value| {
            ar.color(name, value, min_version)
        })
    }
}
