//! Values and variables in saved games: `Serialize` of `GameValue`, `GameVariable` and
//! `GameVarSpace`.
//!
//! C++ writes them with `ParamArchive`, which is not ported yet. [`SaveClass`] and
//! [`LoadClass`] are what this module needs of it. Loading takes one pass: the C++ second pass
//! only looks up units and groups, so call this when they exist.

use std::fmt;

use crate::host::Host;
use crate::text::Text;
use crate::types::Type;
use crate::value::{Array, Value, MAX_LENGTH};
use crate::vars::{VarSpace, Variable};

/// A class of a `ParamArchive` that is being saved.
pub trait SaveClass {
    /// Also for bool, as 0 or 1.
    fn add_int(&mut self, name: &str, value: i32);
    fn add_float(&mut self, name: &str, value: f32);
    fn add_text(&mut self, name: &str, value: &[u8]);
    /// Add an inner class and call `fill` once with it.
    fn add_class(&mut self, name: &str, fill: &mut dyn FnMut(&mut dyn SaveClass));
}

/// A class of a `ParamArchive` that is being loaded. `None`: there is no such entry.
pub trait LoadClass {
    fn int(&self, name: &str) -> Option<i32>;
    fn float(&self, name: &str) -> Option<f32>;
    fn text(&self, name: &str) -> Option<Vec<u8>>;
    /// `None` also if the entry is not a class.
    fn class(&self, name: &str) -> Option<Box<dyn LoadClass + '_>>;
}

/// `LSNoEntry`: a saved game lacks this entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingEntry(pub String);

impl fmt::Display for MissingEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "no entry {}", self.0)
    }
}

impl std::error::Error for MissingEntry {}

fn found<T>(entry: Option<T>, name: &str) -> Result<T, MissingEntry> {
    entry.ok_or_else(|| MissingEntry(name.into()))
}

/// For arrays inside arrays.
fn with_stack<R>(run: impl FnOnce() -> R) -> R {
    stacker::maybe_grow(64 << 10, 1 << 20, run)
}

impl Value {
    /// Add the value to `class`, as an inner class `data`.
    ///
    /// The parts of `for` loops lose their contents, as in C++.
    pub fn save<H: Host + ?Sized>(&self, host: &H, class: &mut dyn SaveClass) {
        class.add_class("data", &mut |data| with_stack(|| self.save_data(host, data)));
    }

    fn save_data<H: Host + ?Sized>(&self, host: &H, data: &mut dyn SaveClass) {
        if let Self::Nil(ty) = self {
            data.add_int("nil", 1);
            data.add_int("type", ty.bits() as i32);
            return;
        }
        // Null is saved as Nothing, which loads as Null.
        let ty = if matches!(self, Self::Null) { Type::NOTHING } else { self.game_type() };
        data.add_int("type", ty.bits() as i32);
        match self {
            Self::Null | Self::Nil(_) | Self::Nothing | Self::ForFrom(_) | Self::ForTo(_) => {}
            Self::Scalar(value) => data.add_float("value", *value),
            Self::Bool(value) | Self::If(value) => data.add_int("value", i32::from(*value)),
            Self::String(text) | Self::While(text) | Self::For(text) => {
                data.add_text("value", text);
            }
            Self::Array(array) => {
                let items = array.to_vec();
                if !items.is_empty() {
                    data.add_class("value", &mut |class| {
                        class.add_int("items", items.len() as i32);
                        for (index, item) in items.iter().enumerate() {
                            class.add_class(&format!("Item{index}"), &mut |class| {
                                item.save(host, class);
                            });
                        }
                    });
                }
            }
            Self::Object(object) => host.save_object(object, data),
        }
    }

    /// Read what [`Value::save`] added to `class`. Arrays that were shared are now separate.
    pub fn load<H: Host + ?Sized>(host: &H, class: &dyn LoadClass) -> Result<Self, MissingEntry> {
        let (value, result) = Loader { host, items: MAX_LENGTH }.value(class);
        result.map(|()| value)
    }
}

struct Loader<'a, H: ?Sized> {
    host: &'a H,
    /// How many more array items to accept.
    ///
    /// DIVERGENCE: C++ has no limit, and makes room for as many as the file says.
    items: usize,
}

impl<H: Host + ?Sized> Loader<'_, H> {
    /// In arrays, C++ ignores errors and uses the value as far as it is known.
    fn value(&mut self, class: &dyn LoadClass) -> (Value, Result<(), MissingEntry>) {
        let (value, result) = match class.class("data") {
            Some(data) => with_stack(|| self.data(&*data)),
            None => (Value::Null, Ok(())),
        };
        let value = if value.game_type() == Type::NOTHING { Value::Null } else { value };
        (value, result)
    }

    fn data(&mut self, data: &dyn LoadClass) -> (Value, Result<(), MissingEntry>) {
        let nil = data.int("nil");
        let Some(ty) = data.int("type") else { return (Value::Null, Ok(())) };
        let ty = Type::new(ty as u32);
        if nil.is_some_and(|nil| nil != 0) {
            return (Value::Nil(ty), Ok(()));
        }
        let Some(empty) = Value::default_of(ty) else {
            return (self.host.load_object(ty, data).unwrap_or_default(), Ok(()));
        };
        let value = match empty {
            Value::Nil(_) => found(nil, "nil").map(|_| empty.clone()),
            Value::Scalar(_) => found(data.float("value"), "value").map(Value::Scalar),
            Value::Bool(_) => found(data.int("value"), "value").map(|v| Value::Bool(v != 0)),
            Value::If(_) => found(data.int("value"), "value").map(|v| Value::If(v != 0)),
            Value::String(_) => found(data.text("value"), "value").map(Value::string),
            Value::While(_) => found(data.text("value"), "value").map(|v| Value::While(v.into())),
            Value::For(_) => found(data.text("value"), "value").map(|v| Value::For(v.into())),
            Value::Array(_) => self.array(data).map(Value::Array),
            _ => Ok(empty.clone()),
        };
        match value {
            Ok(value) => (value, Ok(())),
            Err(error) => (empty, Err(error)),
        }
    }

    fn array(&mut self, data: &dyn LoadClass) -> Result<Array, MissingEntry> {
        let Some(class) = data.class("value") else { return Ok(Array::default()) };
        let len = found(class.int("items"), "items")?;
        let len = usize::try_from(len).unwrap_or(0).min(self.items);
        self.items -= len;
        let item = |index| match class.class(&format!("Item{index}")) {
            Some(item) => self.value(&*item).0,
            None => Value::Null,
        };
        Ok(Array::new((0..len).map(item).collect()))
    }
}

impl VarSpace {
    /// Add all variables to `class`. For the variables of a mission, C++ calls the class
    /// `Variables`.
    pub fn save<H: Host + ?Sized>(&self, host: &H, class: &mut dyn SaveClass) {
        class.add_int("items", self.len() as i32);
        for (index, variable) in self.iter().enumerate() {
            class.add_class(&format!("Item{index}"), &mut |class| {
                class.add_text("name", &variable.name);
                variable.value.save(host, class);
                class.add_int("readOnly", i32::from(variable.read_only));
            });
        }
    }

    /// Add the variables of `class` to those that exist. After an error, the variables before it
    /// are there.
    pub fn load<H: Host + ?Sized>(
        &mut self,
        host: &H,
        class: &dyn LoadClass,
    ) -> Result<(), MissingEntry> {
        for index in 0..found(class.int("items"), "items")? {
            let name = format!("Item{index}");
            let item = found(class.class(&name), &name)?;
            let name: Text = found(item.text("name"), "name")?.into();
            let value = Value::load(host, &*item)?;
            let read_only = found(item.int("readOnly"), "readOnly")? != 0;
            self.insert(Variable { name, value, read_only });
        }
        Ok(())
    }
}
