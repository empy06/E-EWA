//! Hiding classes that belong to addons which are not active (`IParamVisibleTest`,
//! `ParamOwnerList`, `ParamFile/ParamFileCtx.{hpp,cpp}`).

use poseidon_core::text::{to_lower, until_nul};

use super::tree::{Class, Entry};

/// `IParamVisibleTest`
pub trait Visibility {
    /// Whether the outermost class is visible.
    fn root(&self, root: Class<'_>) -> bool;

    /// Whether `entry` is visible, given that `parent` is.
    fn member(&self, parent: Class<'_>, entry: Entry<'_>) -> bool;
}

/// Classes are visible if their owner is in the list, or if they have none.
#[derive(Clone, Debug, Default)]
pub struct OwnerList(Vec<Vec<u8>>);

impl OwnerList {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    pub fn add(&mut self, addon: impl AsRef<[u8]>) {
        let addon = to_lower(until_nul(addon.as_ref()));
        if !self.0.contains(&addon) {
            self.0.push(addon);
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// In the order they were added, in lower case.
    pub fn addons(&self) -> &[Vec<u8>] {
        &self.0
    }

    fn knows(&self, owner: &[u8]) -> bool {
        owner.is_empty() || self.0.iter().any(|addon| addon == owner)
    }
}

impl Visibility for OwnerList {
    fn root(&self, root: Class<'_>) -> bool {
        self.knows(root.owner())
    }

    fn member(&self, parent: Class<'_>, entry: Entry<'_>) -> bool {
        parent.owner() == entry.owner() || self.knows(entry.owner())
    }
}

/// `ParamEntryWithContext`: a class as seen by one [`Visibility`].
#[derive(Clone, Copy)]
pub struct FilteredClass<'a> {
    pub class: Class<'a>,
    visible: &'a dyn Visibility,
}

impl<'a> FilteredClass<'a> {
    pub const fn new(class: Class<'a>, visible: &'a dyn Visibility) -> Self {
        Self { class, visible }
    }

    /// `GetEntryCount`: values, and visible classes.
    pub fn len(self) -> usize {
        let hidden = |e: &Entry<'_>| e.as_class().is_some() && !self.visible.member(self.class, *e);
        self.class.entries().filter(|entry| !hidden(entry)).count()
    }

    pub fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// `GetEntry`. In C++ this skips hidden *values* and returns hidden classes, the opposite of
    /// what [`Self::len`] counts, so with hidden classes the last entries are out of reach. To
    /// go through the visible entries, filter `class.entries()` instead.
    pub fn entry(self, index: usize) -> Option<Entry<'a>> {
        let mut entries = self
            .class
            .entries()
            .filter(|entry| entry.as_class().is_some() || self.visible.member(self.class, *entry));
        entries.nth(index)
    }

    pub fn find(self, name: impl AsRef<[u8]>) -> Option<Entry<'a>> {
        self.class.find_with(name.as_ref(), true, Some(self.visible))
    }

    pub fn find_own(self, name: impl AsRef<[u8]>) -> Option<Entry<'a>> {
        self.class.find_with(name.as_ref(), false, Some(self.visible))
    }

    /// `>>` for a member class, to go on with the same visibility.
    pub fn class(self, name: impl AsRef<[u8]>) -> Option<Self> {
        Some(Self { class: self.find(name)?.as_class()?, ..self })
    }
}
