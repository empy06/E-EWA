//! Values and their conversions (`ParamRawValue`, `ParamRawValueFloat`, `ParamRawValueInt`,
//! `ParamRawArray`).

use std::borrow::Cow;

use poseidon_core::text::until_nul;

use super::hooks::Localizer;
use super::number::{format_f, format_g, scan_float, scan_int, to_int};
use super::tree::{AccessMode, ParamFile};
use super::Crc32;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(Text),
    Float(f32),
    Int(i32),
    Array(Vec<Value>),
}

/// Text as it is in the file. Read as a number, it may be an expression.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    pub(super) bytes: Vec<u8>,
    /// C++: `_file` is set. Text without a file cannot be evaluated and counts as 0.
    pub(super) bound: bool,
}

impl Text {
    pub(super) fn new(text: &[u8]) -> Self {
        Self { bytes: until_nul(text).to_vec(), bound: false }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn evaluate(&self, file: &ParamFile) -> f32 {
        if self.bound {
            file.evaluator.evaluate_float(&self.bytes)
        } else {
            0.0
        }
    }
}

static EMPTY: Value = Value::Text(Text { bytes: Vec::new(), bound: false });

/// `ParamRawValue::GetValue`
pub(super) fn localize<'a>(text: &'a [u8], localizer: &dyn Localizer) -> Cow<'a, [u8]> {
    if text.starts_with(b"$STR") {
        localizer.localize(&text[1..]).into()
    } else {
        text.into()
    }
}

impl Value {
    pub(super) fn text(text: &[u8]) -> Self {
        Self::Text(Text::new(text))
    }

    /// What an array element becomes: numbers in text turn into numbers, even when quoted.
    pub(super) fn detect(word: &[u8]) -> Self {
        Self::number(word).unwrap_or_else(|| Self::text(word))
    }

    pub(super) fn number(word: &[u8]) -> Option<Self> {
        scan_int(word).map(Self::Int).or_else(|| scan_float(word).map(Self::Float))
    }

    /// `GetValueRaw`: no localization. Empty for arrays.
    pub(super) fn raw_text(&self) -> Cow<'_, [u8]> {
        match self {
            Self::Text(text) => text.as_bytes().into(),
            Self::Float(value) => format_g(*value, 6).into_bytes().into(),
            Self::Int(value) => value.to_string().into_bytes().into(),
            Self::Array(_) => Cow::default(),
        }
    }

    pub(super) fn float(&self, file: &ParamFile) -> f32 {
        match self {
            Self::Text(text) => scan_float(&text.bytes)
                .or_else(|| scan_int(&text.bytes).map(|value| value as f32))
                .unwrap_or_else(|| text.evaluate(file)),
            Self::Float(value) => *value,
            Self::Int(value) => *value as f32,
            Self::Array(_) => 0.0,
        }
    }

    pub(super) fn int(&self, file: &ParamFile) -> i32 {
        match self {
            Self::Text(text) => scan_int(&text.bytes)
                .or_else(|| scan_float(&text.bytes).map(to_int))
                .unwrap_or_else(|| to_int(text.evaluate(file))),
            Self::Float(value) => to_int(*value),
            Self::Int(value) => *value,
            Self::Array(_) => 0,
        }
    }

    /// `SetFile`
    pub(super) fn bind(&mut self) {
        match self {
            Self::Text(text) => text.bound = true,
            Self::Array(items) => items.iter_mut().for_each(Self::bind),
            Self::Float(_) | Self::Int(_) => {}
        }
    }

    /// `CalculateCheckValue`
    pub(super) fn add_to_crc(&self, crc: &mut Crc32) {
        match self {
            Self::Text(text) => crc.add(&text.bytes),
            Self::Float(value) => crc.add(&value.to_le_bytes()),
            Self::Int(value) => crc.add(&value.to_le_bytes()),
            Self::Array(items) => items.iter().for_each(|item| item.add_to_crc(crc)),
        }
    }

    /// Setting never changes the type: numbers become text in a text value, and text does
    /// nothing to a number. Arrays stay as they are.
    pub(super) fn set_text(&mut self, value: &[u8]) {
        if let Self::Text(text) = self {
            text.bytes = until_nul(value).to_vec();
        }
    }

    pub(super) fn set_float(&mut self, new: f32) {
        match self {
            Self::Text(text) => text.bytes = format_f(new).into_bytes(),
            Self::Float(value) => *value = new,
            Self::Int(value) => *value = to_int(new),
            Self::Array(_) => {}
        }
    }

    pub(super) fn set_int(&mut self, new: i32) {
        match self {
            Self::Text(text) => text.bytes = new.to_string().into_bytes(),
            Self::Float(value) => *value = new as f32,
            Self::Int(value) => *value = new,
            Self::Array(_) => {}
        }
    }
}

/// A value or an array element, for reading (`IParamArrayValue`).
#[derive(Clone, Copy)]
pub struct ValueRef<'a> {
    pub(super) file: &'a ParamFile,
    pub(super) value: &'a Value,
}

impl<'a> ValueRef<'a> {
    pub(super) const fn empty(file: &'a ParamFile) -> Self {
        Self { file, value: &EMPTY }
    }

    /// The value as it is stored, for matching on its type.
    pub const fn value(self) -> &'a Value {
        self.value
    }

    /// `GetFloat`. Text is parsed and, if it is no number, evaluated.
    pub fn float(self) -> f32 {
        self.value.float(self.file)
    }

    /// `GetInt`. Floats are rounded to the nearest int, halves to the even one.
    pub fn int(self) -> i32 {
        self.value.int(self.file)
    }

    /// 0.4 is false: C++ converts to int first.
    pub fn bool(self) -> bool {
        self.int() != 0
    }

    /// `GetValue`: the text, localized if it starts with `$STR`. Floats have six digits.
    pub fn text(self) -> Cow<'a, [u8]> {
        match self.value {
            Value::Text(text) => localize(text.as_bytes(), &*self.file.localizer),
            _ => self.raw_text(),
        }
    }

    /// `GetValueRaw`: the text without localization.
    pub fn raw_text(self) -> Cow<'a, [u8]> {
        self.value.raw_text()
    }

    /// `GetSize`, `GetItemCount`: 0 if this is not an array.
    pub fn len(self) -> usize {
        self.array().len()
    }

    pub fn is_empty(self) -> bool {
        self.array().is_empty()
    }

    fn array(self) -> &'a [Value] {
        match self.value {
            Value::Array(items) => items,
            _ => &[],
        }
    }

    pub fn items(self) -> impl ExactSizeIterator<Item = ValueRef<'a>> {
        self.array().iter().map(move |value| Self { value, ..self })
    }

    /// `operator[]`: past the end it gives the *first* element.
    ///
    /// DIVERGENCE: C++ reads a null pointer if the array is empty, or if a nested value is not
    /// an array. This gives an empty text, as C++ does for entries that are not arrays.
    pub fn at(self, index: usize) -> Self {
        let items = self.array();
        items
            .get(index)
            .or(items.first())
            .map_or(Self::empty(self.file), |value| Self { value, ..self })
    }
}

/// A value entry or an array element, for writing.
pub struct ValueMut<'a> {
    pub(super) value: &'a mut Value,
    /// Array entries can be locked against new elements, but not against anything else.
    pub(super) access: AccessMode,
}

impl ValueMut<'_> {
    /// Setting never changes the type: a number becomes text in a text value, but text does
    /// nothing to a number. Arrays ignore all three.
    pub fn set_text(&mut self, value: impl AsRef<[u8]>) {
        self.value.set_text(value.as_ref());
    }

    pub fn set_float(&mut self, value: f32) {
        self.value.set_float(value);
    }

    pub fn set_int(&mut self, value: i32) {
        self.value.set_int(value);
    }

    fn array(&mut self) -> Option<&mut Vec<Value>> {
        match self.value {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    /// `AddValue`: nothing happens if this is not an array, or not writable.
    fn push(&mut self, value: Value) {
        if self.access < AccessMode::ADD_ONLY {
            if let Some(items) = self.array() {
                items.push(value);
            }
        }
    }

    pub fn push_text(&mut self, value: impl AsRef<[u8]>) {
        self.push(Value::text(value.as_ref()));
    }

    pub fn push_float(&mut self, value: f32) {
        self.push(Value::Float(value));
    }

    pub fn push_int(&mut self, value: i32) {
        self.push(Value::Int(value));
    }

    /// `AddArrayValue`: the new inner array.
    pub fn push_array(&mut self) -> Option<ValueMut<'_>> {
        if self.access >= AccessMode::ADD_ONLY {
            return None;
        }
        let items = self.array()?;
        items.push(Value::Array(Vec::new()));
        let value = items.last_mut()?;
        Some(ValueMut { value, access: AccessMode::DEFAULT })
    }

    /// Empty an array, even a read-only one.
    pub fn clear(&mut self) {
        if let Some(items) = self.array() {
            items.clear();
        }
    }

    /// Set an element, even in a read-only array. Elements before it that do not exist yet
    /// become empty texts. C++ has no such function for ints: it only reports an error.
    pub fn set_item_text(&mut self, index: usize, value: impl AsRef<[u8]>) {
        self.set_item(index, Value::text(value.as_ref()), |item| item.set_text(value.as_ref()));
    }

    pub fn set_item_float(&mut self, index: usize, value: f32) {
        self.set_item(index, Value::Float(value), |item| item.set_float(value));
    }

    fn set_item(&mut self, index: usize, new: Value, change: impl FnOnce(&mut Value)) {
        let Some(items) = self.array() else { return };
        if let Some(item) = items.get_mut(index) {
            change(item);
        } else {
            items.resize_with(index, || EMPTY.clone());
            items.push(new);
        }
    }
}
