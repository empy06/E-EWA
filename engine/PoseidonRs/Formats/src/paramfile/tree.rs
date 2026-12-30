//! The tree of classes and entries: lookup, reading and editing (`ParamClass`, `ParamEntry`).

use std::borrow::Cow;
use std::sync::Arc;

use poseidon_core::text::{to_lower, until_nul};

use super::hooks::{Evaluator, Localizer, NoEvaluator, NoStringtable};
use super::value::{Value, ValueMut, ValueRef};
use super::visible::Visibility;
use super::Crc32;

/// `ParamAccessMode`: what merging another config may change. Higher is stricter. The `access`
/// entry of a class can hold any number, so this is not an enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AccessMode(pub i32);

impl AccessMode {
    /// Not given: anything goes, and an inherited mode replaces it.
    pub const DEFAULT: Self = Self(-1);
    pub const READ_WRITE: Self = Self(0);
    pub const ADD_ONLY: Self = Self(1);
    pub const READ_ONLY: Self = Self(2);
    /// Read only, and part of the config checksum.
    pub const VERIFIED: Self = Self(3);
}

/// Refers to a class of one [`ParamFile`], until that file is cleared or loaded again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClassId(u32);

impl ClassId {
    /// The file itself.
    pub const ROOT: Self = Self(0);

    const fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug)]
pub(super) struct ClassNode {
    pub(super) name: Vec<u8>,
    pub(super) parent: Option<ClassId>,
    pub(super) base: Option<ClassId>,
    pub(super) access: AccessMode,
    pub(super) owner: Vec<u8>,
    pub(super) entries: Vec<Node>,
}

#[derive(Debug)]
pub(super) enum Node {
    Class(ClassId),
    /// `access` is only used by arrays.
    Value {
        name: Vec<u8>,
        access: AccessMode,
        value: Value,
    },
}

impl Node {
    pub(super) const fn value(name: Vec<u8>, value: Value) -> Self {
        Self::Value { name, access: AccessMode::DEFAULT, value }
    }
}

/// A config file. The module documentation explains its structure.
pub struct ParamFile {
    /// The root comes first and is always there.
    pub(super) classes: Vec<ClassNode>,
    pub(super) evaluator: Box<dyn Evaluator>,
    pub(super) localizer: Arc<dyn Localizer>,
}

impl Default for ParamFile {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ParamFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParamFile").field("classes", &self.classes).finish_non_exhaustive()
    }
}

impl ParamFile {
    /// Without expressions and without a stringtable.
    pub fn new() -> Self {
        Self::with(Box::new(NoEvaluator), Arc::new(NoStringtable))
    }

    pub fn with(evaluator: Box<dyn Evaluator>, localizer: Arc<dyn Localizer>) -> Self {
        let mut file = Self { classes: Vec::new(), evaluator, localizer };
        file.new_class(&[], None);
        file
    }

    pub fn root(&self) -> Class<'_> {
        self.class(ClassId::ROOT)
    }

    /// # Panics
    /// May panic if `id` is from another file or no longer valid.
    pub fn class(&self, id: ClassId) -> Class<'_> {
        assert!(id.index() < self.classes.len(), "class id does not belong to this config");
        Class { file: self, id }
    }

    pub fn root_mut(&mut self) -> ClassMut<'_> {
        self.class_mut(ClassId::ROOT)
    }

    /// # Panics
    /// May panic if `id` is from another file or no longer valid.
    pub fn class_mut(&mut self, id: ClassId) -> ClassMut<'_> {
        assert!(id.index() < self.classes.len(), "class id does not belong to this config");
        ClassMut { file: self, id }
    }

    /// The name of the file, stored in binary configs as the name of the root class.
    pub fn name(&self) -> &[u8] {
        &self.node(ClassId::ROOT).name
    }

    pub fn set_name(&mut self, name: impl AsRef<[u8]>) {
        self.node_mut(ClassId::ROOT).name = until_nul(name.as_ref()).to_vec();
    }

    /// Remove all entries and the name. As in C++, the access mode and the owner of the root
    /// stay, and so do the variables.
    pub fn clear(&mut self) {
        self.clear_entries();
        self.set_name("");
    }

    pub(super) fn clear_entries(&mut self) {
        self.classes.truncate(1);
        self.classes[0].entries.clear();
    }

    /// `SetFile(this)`: let texts that were added or merged in be evaluated as expressions.
    /// Until then they count as 0. Loading a file does this by itself.
    pub fn bind(&mut self) {
        let entries = self.classes.iter_mut().flat_map(|class| &mut class.entries);
        entries.for_each(|node| {
            if let Node::Value { value, .. } = node {
                value.bind();
            }
        });
    }

    pub(super) fn node(&self, id: ClassId) -> &ClassNode {
        &self.classes[id.index()]
    }

    pub(super) fn node_mut(&mut self, id: ClassId) -> &mut ClassNode {
        &mut self.classes[id.index()]
    }

    /// Create a class. The caller adds it to the entries of `parent`.
    pub(super) fn new_class(&mut self, name: &[u8], parent: Option<ClassId>) -> ClassId {
        let id = ClassId(u32::try_from(self.classes.len()).expect("fewer than 2^32 classes"));
        self.classes.push(ClassNode {
            name: name.to_vec(),
            parent,
            base: None,
            access: AccessMode::DEFAULT,
            owner: Vec::new(),
            entries: Vec::new(),
        });
        id
    }

    /// Forget `id` and everything created after it. Nothing may refer to them.
    pub(super) fn discard_from(&mut self, id: ClassId) {
        self.classes.truncate(id.index());
    }

    pub(super) fn node_name<'a>(&'a self, node: &'a Node) -> &'a [u8] {
        match node {
            Node::Class(id) => &self.node(*id).name,
            Node::Value { name, .. } => name,
        }
    }

    /// `FindIndex`: a linear search at any size. The first of several equal names wins.
    pub(super) fn index_of(&self, class: ClassId, name: &[u8]) -> Option<usize> {
        let name = until_nul(name);
        let entries = &self.node(class).entries;
        entries.iter().position(|node| self.node_name(node).eq_ignore_ascii_case(name))
    }

    /// `ParamClass::Find`: where the entry is. A class with a base continues in the base and
    /// never looks at its own parent, only at the parents of the last base.
    ///
    /// DIVERGENCE: merging can make a class its own base (see [`ClassMut::update`]). Searching it
    /// for a name that is not there then overflows the stack in C++; this finds nothing.
    pub(super) fn find(
        &self,
        class: ClassId,
        name: &[u8],
        parents: bool,
        bases: bool,
        visible: Option<&dyn Visibility>,
    ) -> Option<(ClassId, usize)> {
        let mut next = Some(class);
        // The way through the classes is fixed, so a longer one is a circle.
        for _ in 0..self.classes.len() {
            let id = next?;
            let node = self.node(id);
            if let Some(index) = self.index_of(id, name) {
                let class = Class { file: self, id };
                if visible.map_or(true, |v| v.member(class, class.entry_at(&node.entries[index]))) {
                    return Some((id, index));
                }
            }
            next = node.base.filter(|_| bases).or(node.parent.filter(|_| parents));
        }
        None
    }

    /// The class an entry is, if it is one.
    pub(super) fn class_at(&self, (class, index): (ClassId, usize)) -> Option<ClassId> {
        match self.node(class).entries[index] {
            Node::Class(id) => Some(id),
            Node::Value { .. } => None,
        }
    }
}

/// A class, for reading. Names ignore case everywhere.
#[derive(Clone, Copy)]
pub struct Class<'a> {
    file: &'a ParamFile,
    id: ClassId,
}

impl std::fmt::Debug for Class<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Class({})", String::from_utf8_lossy(&self.context(None)))
    }
}

impl<'a> Class<'a> {
    fn node(self) -> &'a ClassNode {
        self.file.node(self.id)
    }

    fn at(self, id: ClassId) -> Self {
        Self { id, ..self }
    }

    fn entry_at(self, node: &'a Node) -> Entry<'a> {
        let kind = match node {
            Node::Class(id) => Kind::Class(*id),
            Node::Value { name, access, value } => Kind::Value { name, access: *access, value },
        };
        Entry { file: self.file, kind }
    }

    pub const fn id(self) -> ClassId {
        self.id
    }

    pub fn name(self) -> &'a [u8] {
        &self.node().name
    }

    pub fn parent(self) -> Option<Self> {
        self.node().parent.map(|id| self.at(id))
    }

    pub fn base(self) -> Option<Self> {
        self.node().base.map(|id| self.at(id))
    }

    pub fn access(self) -> AccessMode {
        self.node().access
    }

    /// The addon that the class came from, in lower case. Empty if unknown.
    pub fn owner(self) -> &'a [u8] {
        &self.node().owner
    }

    /// Number of entries of its own.
    pub fn len(self) -> usize {
        self.node().entries.len()
    }

    pub fn is_empty(self) -> bool {
        self.node().entries.is_empty()
    }

    /// Its own entries in file order, without inherited ones.
    pub fn entries(self) -> impl ExactSizeIterator<Item = Entry<'a>> {
        self.node().entries.iter().map(move |node| self.entry_at(node))
    }

    /// `GetEntry`
    pub fn entry(self, index: usize) -> Option<Entry<'a>> {
        self.node().entries.get(index).map(|node| self.entry_at(node))
    }

    pub(super) fn find_with(
        self,
        name: &[u8],
        bases: bool,
        visible: Option<&dyn Visibility>,
    ) -> Option<Entry<'a>> {
        let (class, index) = self.file.find(self.id, name, false, bases, visible)?;
        self.at(class).entry(index)
    }

    /// `FindEntry`, `>>`: an entry of this class or of the classes it inherits from.
    pub fn find(self, name: impl AsRef<[u8]>) -> Option<Entry<'a>> {
        self.find_with(name.as_ref(), true, None)
    }

    /// `FindEntryNoInheritance`
    pub fn find_own(self, name: impl AsRef<[u8]>) -> Option<Entry<'a>> {
        self.find_with(name.as_ref(), false, None)
    }

    /// `GetClass`: a member class, inherited or not.
    ///
    /// DIVERGENCE: if there is none, C++ returns an error object that all failed lookups share.
    /// Scripts can add entries to it, which then turn up in every other missing class.
    pub fn class(self, name: impl AsRef<[u8]>) -> Option<Self> {
        self.find(name)?.as_class()
    }

    /// `float x = cls >> "name"`: 0 if the entry is missing or not a value.
    pub fn float(self, name: impl AsRef<[u8]>) -> f32 {
        self.find(name).map_or(0.0, Entry::float)
    }

    /// `int x = cls >> "name"`: 0 if the entry is missing or not a value.
    pub fn int(self, name: impl AsRef<[u8]>) -> i32 {
        self.find(name).map_or(0, Entry::int)
    }

    /// `bool x = cls >> "name"`: false if the entry is missing or not a value.
    pub fn bool(self, name: impl AsRef<[u8]>) -> bool {
        self.int(name) != 0
    }

    /// `RString x = cls >> "name"`: empty if the entry is missing or not a value.
    pub fn text(self, name: impl AsRef<[u8]>) -> Cow<'a, [u8]> {
        self.find(name).map_or(Cow::default(), Entry::text)
    }

    /// Whether this is `ancestor` or inherits from it.
    ///
    /// DIVERGENCE: ends when a class is its own base, where C++ does not.
    pub fn is_derived_from(self, ancestor: Class<'_>) -> bool {
        let bases = std::iter::successors(Some(self), |class| class.base());
        std::ptr::eq(self.file, ancestor.file)
            && bases.take(self.file.classes.len()).any(|class| class.id == ancestor.id)
    }

    /// `GetContext`: `file/Outer/Class/`, or `file/Outer/Class.member`. At most 511 bytes.
    ///
    /// DIVERGENCE: longer names overflow a buffer in C++. Here the end of the path is cut off.
    pub fn context(self, member: Option<&[u8]>) -> Vec<u8> {
        let classes = std::iter::successors(Some(self), |class| class.parent());
        context(classes.map(Class::name), member)
    }

    /// `CheckVisible`: whether this class and all classes around it are visible.
    pub fn is_visible(self, visible: &dyn Visibility) -> bool {
        std::iter::successors(Some(self), |class| class.parent()).all(|class| {
            match class.parent() {
                Some(parent) => visible.member(parent, class.into()),
                None => visible.root(class),
            }
        })
    }

    /// `CalculateCheckValue`: the content of this class if it is [`AccessMode::VERIFIED`], and
    /// of all such classes inside it.
    pub fn add_to_crc(self, crc: &mut Crc32) {
        let verified = self.access() >= AccessMode::VERIFIED;
        for entry in self.entries() {
            match entry.kind {
                Kind::Class(id) => self.at(id).add_to_crc(crc),
                Kind::Value { value, .. } if verified => value.add_to_crc(crc),
                Kind::Value { .. } => {}
            }
        }
        if verified {
            crc.add(self.name());
            if let Some(base) = self.base() {
                crc.add(base.name());
            }
        }
    }

    /// `HasChecksum`: whether [`Self::add_to_crc`] finds anything to add.
    pub fn has_checksum(self) -> bool {
        self.access() >= AccessMode::VERIFIED || self.classes().any(Self::has_checksum)
    }

    fn classes(self) -> impl Iterator<Item = Self> {
        self.entries().filter_map(Entry::as_class)
    }

    /// `GetNumberOfClassesForChecking`: verified classes, and the classes around them.
    pub fn checked_classes(self) -> usize {
        let inner: usize = self.classes().map(Self::checked_classes).sum();
        inner + usize::from(inner > 0 || self.access() >= AccessMode::VERIFIED)
    }

    /// `SelectClassForChecking`: inner classes come before the class around them. From
    /// `index == checked_classes()` on there is none, except that index 0 always exists.
    pub fn select_checked_class(self, mut index: usize) -> Option<Self> {
        for class in self.classes() {
            let count = class.checked_classes();
            if index < count {
                return class.select_checked_class(index);
            }
            index -= count;
        }
        (index == 0).then_some(self)
    }
}

/// `names`: from the innermost to the root.
fn context<'a>(names: impl Iterator<Item = &'a [u8]>, member: Option<&[u8]>) -> Vec<u8> {
    const MAX: usize = 511;
    let mut path = member.unwrap_or_default().to_vec();
    let mut separator = if member.is_some() { b'.' } else { b'/' };
    for name in names {
        let mut longer = name.to_vec();
        longer.push(separator);
        longer.extend(path);
        longer.truncate(MAX);
        path = longer;
        separator = b'/';
    }
    path
}

/// A member of a class, for reading: a class, an array or a value.
///
/// As in C++, reading it as the wrong kind of entry gives 0, "" or an empty array.
#[derive(Clone, Copy)]
pub struct Entry<'a> {
    file: &'a ParamFile,
    kind: Kind<'a>,
}

#[derive(Clone, Copy)]
enum Kind<'a> {
    Class(ClassId),
    Value { name: &'a [u8], access: AccessMode, value: &'a Value },
}

impl std::fmt::Debug for Entry<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let value = self.as_value().map(ValueRef::value);
        write!(f, "Entry({} {value:?})", String::from_utf8_lossy(self.name()))
    }
}

impl<'a> From<Class<'a>> for Entry<'a> {
    fn from(class: Class<'a>) -> Self {
        Self { file: class.file, kind: Kind::Class(class.id) }
    }
}

impl<'a> From<Entry<'a>> for ValueRef<'a> {
    /// An empty text if the entry is a class.
    fn from(entry: Entry<'a>) -> Self {
        entry.value_or_empty()
    }
}

impl<'a> Entry<'a> {
    pub fn name(self) -> &'a [u8] {
        match self.kind {
            Kind::Class(id) => &self.file.node(id).name,
            Kind::Value { name, .. } => name,
        }
    }

    /// `GetClassInterface`
    pub const fn as_class(self) -> Option<Class<'a>> {
        match self.kind {
            Kind::Class(id) => Some(Class { file: self.file, id }),
            Kind::Value { .. } => None,
        }
    }

    /// The value or array; `None` for a class.
    pub const fn as_value(self) -> Option<ValueRef<'a>> {
        match self.kind {
            Kind::Value { value, .. } => Some(ValueRef { file: self.file, value }),
            Kind::Class(_) => None,
        }
    }

    const fn value_or_empty(self) -> ValueRef<'a> {
        match self.as_value() {
            Some(value) => value,
            None => ValueRef::empty(self.file),
        }
    }

    pub const fn is_array(self) -> bool {
        matches!(self.kind, Kind::Value { value: Value::Array(_), .. })
    }

    /// Always the default for values, which cannot be protected on their own.
    pub fn access(self) -> AccessMode {
        match self.kind {
            Kind::Class(id) => self.file.node(id).access,
            Kind::Value { access, .. } => access,
        }
    }

    /// Empty for everything but classes.
    pub fn owner(self) -> &'a [u8] {
        self.as_class().map_or(&[], Class::owner)
    }

    /// See [`ValueRef::float`].
    pub fn float(self) -> f32 {
        self.value_or_empty().float()
    }

    /// See [`ValueRef::int`].
    pub fn int(self) -> i32 {
        self.value_or_empty().int()
    }

    /// See [`ValueRef::bool`].
    pub fn bool(self) -> bool {
        self.value_or_empty().bool()
    }

    /// See [`ValueRef::text`].
    pub fn text(self) -> Cow<'a, [u8]> {
        self.value_or_empty().text()
    }

    /// See [`ValueRef::raw_text`].
    pub fn raw_text(self) -> Cow<'a, [u8]> {
        self.value_or_empty().raw_text()
    }

    /// `GetSize`: length of an array.
    pub fn len(self) -> usize {
        self.value_or_empty().len()
    }

    /// Whether this is an empty array, or no array.
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// `operator[]`; see [`ValueRef::at`] about indexes that are too large.
    pub fn at(self, index: usize) -> ValueRef<'a> {
        self.value_or_empty().at(index)
    }

    pub fn items(self) -> impl ExactSizeIterator<Item = ValueRef<'a>> {
        self.value_or_empty().items()
    }

    /// `GetContext`: the full path of a class, but only the own name of anything else.
    pub fn context(self) -> Vec<u8> {
        match self.as_class() {
            Some(class) => class.context(None),
            None => context(std::iter::once(self.name()), None),
        }
    }
}

/// A class, for editing.
pub struct ClassMut<'a> {
    pub(super) file: &'a mut ParamFile,
    pub(super) id: ClassId,
}

impl ClassMut<'_> {
    fn node(&mut self) -> &mut ClassNode {
        self.file.node_mut(self.id)
    }

    pub const fn id(&self) -> ClassId {
        self.id
    }

    pub fn as_ref(&self) -> Class<'_> {
        self.file.class(self.id)
    }

    /// Edit another class of the same file.
    pub fn class_mut(&mut self, id: ClassId) -> ClassMut<'_> {
        self.file.class_mut(id)
    }

    /// `FindEntry(name)` for writing. **An inherited entry is changed where it is defined**, and
    /// so for all classes that inherit it. `None` for classes and missing entries.
    pub fn value_mut(&mut self, name: impl AsRef<[u8]>) -> Option<ValueMut<'_>> {
        let (class, index) = self.file.find(self.id, name.as_ref(), false, true, None)?;
        match &mut self.file.node_mut(class).entries[index] {
            Node::Value { value, access, .. } => Some(ValueMut { value, access: *access }),
            Node::Class(_) => None,
        }
    }

    /// Whether `name` exists, with the change applied if it is a value.
    fn change(&mut self, name: &[u8], change: impl FnOnce(&mut ValueMut<'_>)) -> bool {
        if let Some(mut value) = self.value_mut(name) {
            change(&mut value);
            return true;
        }
        self.as_ref().find(name).is_some()
    }

    pub(super) fn push(&mut self, name: &[u8], value: Value) {
        let name = until_nul(name).to_vec();
        self.node().entries.push(Node::value(name, value));
    }

    /// `Add(name, text)`: set the entry, or create it if neither this class nor its bases have
    /// it. **An inherited entry is changed where it is defined**, and keeps its type (see
    /// [`ValueMut::set_text`]). Does nothing in a read-only class, or to an existing entry in an
    /// add-only class.
    pub fn add_text(&mut self, name: impl AsRef<[u8]>, value: impl AsRef<[u8]>) {
        let (name, value) = (name.as_ref(), value.as_ref());
        let access = self.node().access;
        if access >= AccessMode::READ_ONLY {
            return;
        }
        let writable = access < AccessMode::ADD_ONLY;
        if !self.change(name, |entry| {
            if writable {
                entry.set_text(value)
            }
        }) {
            self.push(name, Value::text(value));
        }
    }

    /// Like [`Self::add_text`], but as in C++ without any regard for the access mode.
    pub fn add_float(&mut self, name: impl AsRef<[u8]>, value: f32) {
        if !self.change(name.as_ref(), |entry| entry.set_float(value)) {
            self.push(name.as_ref(), Value::Float(value));
        }
    }

    /// Like [`Self::add_text`], but as in C++ without any regard for the access mode.
    pub fn add_int(&mut self, name: impl AsRef<[u8]>, value: i32) {
        if !self.change(name.as_ref(), |entry| entry.set_int(value)) {
            self.push(name.as_ref(), Value::Int(value));
        }
    }

    /// The class called `name`, created if neither this class nor its bases have such an entry.
    /// `None` if the entry is not a class, or if this class is read-only.
    pub fn add_class(&mut self, name: impl AsRef<[u8]>) -> Option<ClassId> {
        let name = until_nul(name.as_ref());
        if self.node().access >= AccessMode::READ_ONLY {
            return None;
        }
        if let Some(at) = self.file.find(self.id, name, false, true, None) {
            return self.file.class_at(at);
        }
        let id = self.file.new_class(name, Some(self.id));
        self.node().entries.push(Node::Class(id));
        Some(id)
    }

    /// The array called `name`, emptied, or created if neither this class nor its bases have
    /// such an entry. `None` if the entry is not an array, or if this class is read-only.
    pub fn add_array(&mut self, name: impl AsRef<[u8]>) -> Option<ValueMut<'_>> {
        let name = name.as_ref();
        if self.node().access >= AccessMode::READ_ONLY {
            return None;
        }
        if !self.change(name, |entry| entry.clear()) {
            self.push(name, Value::Array(Vec::new()));
        }
        self.value_mut(name).filter(|entry| matches!(entry.value, Value::Array(_)))
    }

    /// `Delete`: remove an entry of this class itself, whatever the access mode.
    pub fn delete(&mut self, name: impl AsRef<[u8]>) {
        if let Some(index) = self.file.index_of(self.id, name.as_ref()) {
            self.node().entries.remove(index);
        }
    }

    /// `SetBase`. Unlike in C++, `base` must be a class of the same file. Add entries before
    /// setting the base, because afterwards the `add` functions change inherited ones.
    pub fn set_base(&mut self, base: Option<ClassId>) {
        assert!(
            base.map_or(true, |id| id.index() < self.file.classes.len()),
            "class id does not belong to this config"
        );
        self.node().base = base;
    }

    /// Does not add or change an `access` entry.
    pub fn set_access(&mut self, mode: AccessMode) {
        self.node().access = mode;
    }

    /// `SetAccessModeForAll`: this class and all classes in it, but not their arrays.
    pub fn set_access_for_all(&mut self, mode: AccessMode) {
        self.for_all(&mut |node| node.access = mode);
    }

    /// Change the access mode of an array itself. Classes and other values ignore it.
    pub fn set_array_access(&mut self, name: impl AsRef<[u8]>, mode: AccessMode) {
        let found = self.file.find(self.id, name.as_ref(), false, true, None);
        if let Some((class, index)) = found {
            if let Node::Value { access, value: Value::Array(_), .. } =
                &mut self.file.node_mut(class).entries[index]
            {
                *access = mode;
            }
        }
    }

    pub fn set_owner(&mut self, owner: impl AsRef<[u8]>, inner_classes: bool) {
        let owner = to_lower(until_nul(owner.as_ref()));
        if inner_classes {
            self.for_all(&mut |node| node.owner.clone_from(&owner));
        } else {
            self.node().owner = owner;
        }
    }

    fn for_all(&mut self, change: &mut dyn FnMut(&mut ClassNode)) {
        change(self.node());
        for index in 0..self.node().entries.len() {
            if let Some(id) = self.file.class_at((self.id, index)) {
                self.file.class_mut(id).for_all(change);
            }
        }
    }

    /// `CheckInheritedAccess`: without an access mode of its own, a class takes that of its base,
    /// or else that of the nearest class around it (or of that class's base) that has one.
    pub fn check_inherited_access(&mut self) {
        if self.node().access != AccessMode::DEFAULT {
            return;
        }
        let class = self.as_ref();
        let around = std::iter::successors(class.parent(), |class| class.parent());
        let candidates =
            class.base().into_iter().chain(around.flat_map(|c| [Some(c), c.base()]).flatten());
        let inherited = candidates.map(Class::access).find(|&access| access > AccessMode::DEFAULT);
        if let Some(access) = inherited {
            self.node().access = access;
        }
    }
}
