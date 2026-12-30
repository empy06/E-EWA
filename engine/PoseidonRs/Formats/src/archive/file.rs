//! Whole archives: `ParamArchiveLoad` and `ParamArchiveSave`.

use crate::paramfile::{ClassId, Files, Messages, ParamError, ParamFile};

use super::cursor::{Archive, Mode, Pass, State};
use super::value::Time;
use super::{Error, Result};

const VERSION: &str = "version";

/// An archive to load from: `ParamArchiveLoad`.
///
/// Until something is loaded, the version is -1. Then every field is too new for the archive:
/// those with a default get it, and all others stay as they are. Some of the C++ relies on this
/// where it ignores that a user profile does not exist.
#[derive(Debug)]
pub struct LoadArchive {
    state: State,
    /// C++ never resets this, not even in `Close`.
    open: bool,
}

impl Default for LoadArchive {
    fn default() -> Self {
        Self::new()
    }
}

impl LoadArchive {
    pub fn new() -> Self {
        Self::with(ParamFile::new())
    }

    /// Use `file`, which should be empty, to supply an evaluator and a stringtable. C++ uses the
    /// global ones. Texts in saved games can be keys of the stringtable.
    pub fn with(file: ParamFile) -> Self {
        Self { state: State::new(file, -1), open: false }
    }

    /// `Load`: a text file. If it does not exist, the error is [`Error::NoEntry`], because it
    /// has no version.
    pub fn load(&mut self, name: &[u8], files: &dyn Files) -> Result<Messages> {
        self.close();
        // C++ ignores errors here. They show, if at all, as a missing version.
        let messages = self.state.file.parse_file(name, files).unwrap_or_default();
        self.read_version(VERSION.as_bytes())?;
        Ok(messages)
    }

    /// `LoadBin`: a binary file.
    ///
    /// After [`Error::BadFile`], what could be read is there, version included, as after `false`
    /// in C++. Many files that are damaged or cut off are no error.
    pub fn load_binary(&mut self, name: &[u8], files: &dyn Files) -> Result {
        self.close();
        let result = self.state.file.load_binary_file(name, files);
        self.finish_binary(name, result)
    }

    /// Like [`Self::load`], but from memory.
    pub fn parse(&mut self, text: &[u8]) -> Result<Messages> {
        self.close();
        let messages = self.state.file.parse(text).unwrap_or_default();
        self.read_version(VERSION.as_bytes())?;
        Ok(messages)
    }

    /// Like [`Self::load_binary`], but from memory.
    pub fn parse_binary(&mut self, data: &[u8]) -> Result {
        self.close();
        let result = self.state.file.load_binary(data);
        self.finish_binary(b"", result)
    }

    fn finish_binary(
        &mut self,
        name: &[u8],
        result: std::result::Result<(), ParamError>,
    ) -> Result {
        let version = self.read_version(name);
        match result {
            Ok(()) => version,
            Err(ParamError::NotFound) => Err(Error::FileNotFound),
            Err(_) => Err(Error::BadFile),
        }
    }

    /// `name`: what C++ gives as the context of the error.
    fn read_version(&mut self, name: &[u8]) -> Result {
        let Some(version) = self.state.file.root().find(VERSION).map(|entry| entry.int()) else {
            return Err(self.state.fail(ClassId::ROOT, Error::NoEntry, name));
        };
        self.state.version = version;
        self.open = true;
        Ok(())
    }

    /// `Close`: forget the entries, but not the version. Loading does this by itself.
    pub fn close(&mut self) {
        if self.open {
            self.state.file.clear();
        }
    }

    /// The whole file, as it is in the given pass. C++ code that has no references often makes
    /// do with the first pass.
    pub fn archive<'a, C>(&'a mut self, pass: Pass, context: &'a mut C) -> Archive<'a, C> {
        if pass == Pass::First {
            self.state.missing_items = 0;
        }
        Archive::new(&mut self.state, Mode::Load(pass), context)
    }

    /// Call `serialize` for the first pass and, if that succeeds, for the second.
    pub fn both_passes<C>(
        &mut self,
        context: &mut C,
        mut serialize: impl FnMut(&mut Archive<'_, C>) -> Result,
    ) -> Result {
        serialize(&mut self.archive(Pass::First, context))?;
        serialize(&mut self.archive(Pass::Second, context))
    }

    /// Change the limit of [`MAX_MISSING_ITEMS`](super::MAX_MISSING_ITEMS).
    pub fn set_max_missing_items(&mut self, max: usize) {
        self.state.max_missing_items = max;
    }

    /// Whether loading ended because of that limit.
    pub const fn has_too_many_items(&self) -> bool {
        self.state.has_too_many_items()
    }

    /// `GetArVersion`
    pub const fn version(&self) -> i32 {
        self.state.version
    }

    /// See [`Archive::set_now`].
    pub fn set_now(&mut self, now: Time) {
        self.state.now = now;
    }

    /// See [`Archive::now`].
    pub const fn now(&self) -> Time {
        self.state.now
    }

    /// See [`Archive::error_context`].
    pub fn error_context(&self) -> &[u8] {
        &self.state.error_context
    }

    /// `GetParamFile`
    pub const fn file(&self) -> &ParamFile {
        &self.state.file
    }
}

/// An archive to save to: `ParamArchiveSave`.
#[derive(Debug)]
pub struct SaveArchive {
    state: State,
}

impl SaveArchive {
    pub fn new(version: i32) -> Self {
        Self::with(ParamFile::new(), version)
    }

    /// Use `file`, which should be empty, to supply an evaluator and a stringtable.
    pub fn with(file: ParamFile, version: i32) -> Self {
        let mut archive = Self { state: State::new(file, version) };
        archive.write_version();
        archive
    }

    fn write_version(&mut self) {
        let version = self.state.version;
        self.state.file.root_mut().add_int(VERSION, version);
    }

    /// `Parse`: start from an existing text file, so that entries which are not saved now are
    /// kept. That is how user profiles are changed. It is no error if the file does not exist.
    pub fn parse(
        &mut self,
        name: &[u8],
        files: &dyn Files,
    ) -> std::result::Result<Messages, ParamError> {
        let result = self.state.file.parse_file(name, files);
        self.write_version();
        result
    }

    /// `ParseBin`: like [`Self::parse`], but for a binary file, and it is an error if it does
    /// not exist.
    pub fn parse_binary(
        &mut self,
        name: &[u8],
        files: &dyn Files,
    ) -> std::result::Result<(), ParamError> {
        let result = self.state.file.load_binary_file(name, files);
        self.write_version();
        result
    }

    /// The whole file.
    pub fn archive<'a, C>(&'a mut self, context: &'a mut C) -> Archive<'a, C> {
        Archive::new(&mut self.state, Mode::Save, context)
    }

    /// `Save`: the content of the file, as text.
    pub fn to_text(&self) -> Vec<u8> {
        self.state.file.to_text()
    }

    /// `SaveBin`: the content of the file, in the binary form.
    pub fn to_binary(&self) -> Vec<u8> {
        self.state.file.to_binary()
    }

    /// See [`Archive::set_now`].
    pub fn set_now(&mut self, now: Time) {
        self.state.now = now;
    }

    /// See [`Archive::now`].
    pub const fn now(&self) -> Time {
        self.state.now
    }

    /// See [`Archive::error_context`].
    pub fn error_context(&self) -> &[u8] {
        &self.state.error_context
    }

    /// `GetParamFile`
    pub const fn file(&self) -> &ParamFile {
        &self.state.file
    }
}
