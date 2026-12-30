//! `GameValue` and the `GameData` classes.

use std::any::Any;
use std::collections::HashSet;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::host::Host;
use crate::text::{format_number, Text};
use crate::types::Type;

/// Longest string and array that a script can make: above 2^24 not every index is a float.
///
/// DIVERGENCE: C++ has no limit. It runs out of memory, or its `int` sizes overflow.
pub const MAX_LENGTH: usize = 1 << 24;

/// A value a script works with. Cloning is cheap; a cloned [`Array`] is the same array.
#[derive(Clone, Debug, Default)]
pub enum Value {
    /// `GameValue()`: what commands return when they have no result. Its type is
    /// [`Type::ANY`], and it is also nil.
    #[default]
    Null,
    /// `GameDataNil`: no value, but one of these types was expected.
    Nil(Type),
    /// `GameDataNothing`. No script makes one.
    Nothing,
    Scalar(f32),
    Bool(bool),
    String(Text),
    Array(Array),
    /// `if a`
    If(bool),
    /// `while {a}`
    While(Text),
    /// `for "a"`
    For(Text),
    /// `for "a" from b`
    ForFrom(Arc<ForFrom>),
    /// `for "a" from b to c step d`
    ForTo(Arc<ForTo>),
    /// A type that the language does not know.
    Object(Object),
}

#[derive(Clone, Debug, Default)]
pub struct ForFrom {
    pub variable: Text,
    pub from: f32,
}

#[derive(Clone, Debug)]
pub struct ForTo {
    pub variable: Text,
    pub from: f32,
    pub to: f32,
    pub step: f32,
}

impl Default for ForTo {
    fn default() -> Self {
        Self { variable: Text::default(), from: 0.0, to: 0.0, step: 1.0 }
    }
}

impl Value {
    pub fn string(text: impl Into<Text>) -> Self {
        Self::String(text.into())
    }

    pub fn array(items: impl Into<Vec<Self>>) -> Self {
        Self::Array(Array::new(items.into()))
    }

    /// `CreateGameData`: 0, false, an empty string or an empty array. Nil for [`Type::VOID`] and
    /// [`Type::ANY`]. `None` for combinations and for the types of the game.
    pub fn default_of(ty: Type) -> Option<Self> {
        Some(match ty {
            Type::VOID | Type::ANY => Self::Nil(ty),
            Type::SCALAR => Self::Scalar(0.0),
            Type::BOOL => Self::Bool(false),
            Type::ARRAY => Self::array([]),
            Type::STRING => Self::string(""),
            Type::NOTHING => Self::Nothing,
            Type::IF => Self::If(false),
            Type::WHILE => Self::While(Text::default()),
            Type::FOR => Self::For(Text::default()),
            Type::FOR_FROM => Self::ForFrom(Arc::default()),
            Type::FOR_TO => Self::ForTo(Arc::default()),
            _ => return None,
        })
    }

    pub fn game_type(&self) -> Type {
        match self {
            Self::Null => Type::ANY,
            Self::Nil(ty) => *ty,
            Self::Nothing => Type::NOTHING,
            Self::Scalar(_) => Type::SCALAR,
            Self::Bool(_) => Type::BOOL,
            Self::String(_) => Type::STRING,
            Self::Array(_) => Type::ARRAY,
            Self::If(_) => Type::IF,
            Self::While(_) => Type::WHILE,
            Self::For(_) => Type::FOR,
            Self::ForFrom(_) => Type::FOR_FROM,
            Self::ForTo(_) => Type::FOR_TO,
            Self::Object(object) => object.ty,
        }
    }

    /// `GetNil`
    pub const fn is_nil(&self) -> bool {
        matches!(self, Self::Null | Self::Nil(_))
    }

    /// `(bool)value`: false for other types.
    pub const fn as_bool(&self) -> bool {
        matches!(self, Self::Bool(true) | Self::If(true))
    }

    /// `(float)value`: 0 or 1 for a bool, 0 for other types.
    pub fn as_scalar(&self) -> f32 {
        match self {
            Self::Scalar(value) => *value,
            Self::Bool(value) | Self::If(value) => f32::from(u8::from(*value)),
            _ => 0.0,
        }
    }

    /// `(RString)value`: empty for other types. See [`Value::to_text`].
    pub fn as_text(&self) -> Text {
        match self {
            Self::String(text) | Self::While(text) | Self::For(text) => text.clone(),
            _ => Text::default(),
        }
    }

    /// `(const GameArrayType&)value`: this very array, or a new empty one for other types.
    pub fn as_array(&self) -> Array {
        match self {
            Self::Array(array) => array.clone(),
            _ => Array::default(),
        }
    }

    /// `(GameDataObject*)value.GetData()`, if it is a [`Object`] that holds a `T`.
    pub fn object<T: Any>(&self) -> Option<&T> {
        match self {
            Self::Object(object) => object.get(),
            _ => None,
        }
    }

    /// `GetTypeName`. Strings say "float" too, as in C++.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "<null>",
            Self::Nil(_) => "void",
            Self::Nothing => "nothing",
            Self::Scalar(_) | Self::String(_) => "float",
            Self::Bool(_) => "bool",
            Self::Array(_) => "array",
            Self::If(_) => "if",
            Self::While(_) => "while",
            Self::For(_) => "for",
            Self::ForFrom(_) => "for-from",
            Self::ForTo(_) => "for-to",
            Self::Object(object) => object.type_name,
        }
    }

    /// `GetText`. Strings get quotes around them, but quotes inside are not doubled.
    ///
    /// DIVERGENCE: ends at [`MAX_LENGTH`], where C++ would run out of memory or time.
    pub fn to_text<H: Host + ?Sized>(&self, host: &H) -> Vec<u8> {
        let mut out = Vec::new();
        // The arrays around the next item. C++ calls itself, and runs out of stack.
        let mut open: Vec<(Array, usize)> = Vec::new();
        self.start_text(host, &mut out, &mut open);
        while let Some((array, next)) = open.last_mut() {
            if out.len() > MAX_LENGTH {
                out.truncate(MAX_LENGTH);
                break;
            }
            let Some(item) = array.get(*next) else {
                out.push(b']');
                open.pop();
                continue;
            };
            if *next > 0 {
                out.push(b',');
            }
            *next += 1;
            if matches!(&item, Self::Array(inner) if inner.is_same(array)) {
                out.extend(b"...");
            } else {
                item.start_text(host, &mut out, &mut open);
            }
        }
        out
    }

    /// Everything but the items of an array and the bracket after them.
    fn start_text<H: Host + ?Sized>(
        &self,
        host: &H,
        out: &mut Vec<u8>,
        open: &mut Vec<(Array, usize)>,
    ) {
        match self {
            Self::Null => out.extend(b"<null>"),
            Self::Nil(ty) => out.extend(nil_text(*ty).as_bytes()),
            Self::Nothing => out.extend(b"nothing"),
            Self::Scalar(value) => out.extend(format_number(*value).as_bytes()),
            Self::Bool(value) | Self::If(value) => out.extend(value.to_string().as_bytes()),
            Self::String(text) | Self::While(text) | Self::For(text) => {
                out.push(b'"');
                out.extend(&**text);
                out.push(b'"');
            }
            Self::Array(array) => {
                out.push(b'[');
                open.push((array.clone(), 0));
            }
            Self::ForFrom(_) => out.extend(b"for-from"),
            Self::ForTo(_) => out.extend(b"for-to"),
            Self::Object(object) => out.extend(host.object_text(object)),
        }
    }

    /// `GetDebugText`: type and value.
    pub fn to_debug_text<H: Host + ?Sized>(&self, host: &H) -> Vec<u8> {
        if matches!(self, Self::Null) {
            return b"<null>".to_vec();
        }
        [self.type_name().as_bytes(), b" ", &self.to_text(host)].concat()
    }

    /// `IsEqualTo`. Case matters here, unlike for the operator `==`. Nil is not equal to nil,
    /// and an array is not even equal to itself.
    pub fn is_equal<H: Host + ?Sized>(&self, other: &Self, host: &H) -> bool {
        match (self, other) {
            (Self::Scalar(a), Self::Scalar(b)) => a == b,
            (Self::Bool(a), Self::Bool(b)) | (Self::If(a), Self::If(b)) => a == b,
            (Self::String(a), Self::String(b))
            | (Self::While(a), Self::While(b))
            | (Self::For(a), Self::For(b)) => a == b,
            (Self::Object(a), Self::Object(b)) => a.ty == b.ty && host.is_same_object(a, b),
            _ => false,
        }
    }

    /// `Duplicate`: an array that can be changed without changing this one. Arrays inside it
    /// are still shared.
    #[must_use]
    pub fn duplicate(&self) -> Self {
        match self {
            Self::Array(array) => Self::array(array.to_vec()),
            _ => self.clone(),
        }
    }
}

impl From<f32> for Value {
    fn from(value: f32) -> Self {
        Self::Scalar(value)
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

fn nil_text(ty: Type) -> String {
    if ty == Type::VOID {
        // An old value of GameVoid, which missions compare against.
        return "scalar bool array string 0xfcffffef".into();
    }
    if ty.bits() == u32::MAX {
        return "all".into();
    }
    let mut words = Vec::new();
    let mut rest = ty;
    for (ty, name) in [
        (Type::SCALAR, "scalar"),
        (Type::BOOL, "bool"),
        (Type::ARRAY, "array"),
        (Type::STRING, "string"),
        (Type::NOTHING, "nothing"),
    ] {
        if rest.overlaps(ty) {
            words.push(name.to_owned());
            rest = rest.without(ty);
        }
    }
    if rest != Type::NONE {
        words.push(format!("0x{:x}", ty.bits()));
    }
    words.join(" ")
}

/// An array that several variables and arrays can share. A change is seen by all of them.
///
/// The methods never hold the lock while other code runs, so it is safe to change an array
/// while going through it by index. Do not put an array into itself: it would never be freed.
#[derive(Clone, Default)]
pub struct Array(Arc<ArrayData>);

#[derive(Default)]
struct ArrayData {
    items: Mutex<Vec<Value>>,
    read_only: AtomicBool,
}

impl Array {
    pub fn new(items: Vec<Value>) -> Self {
        Self(Arc::new(ArrayData { items: Mutex::new(items), read_only: AtomicBool::new(false) }))
    }

    fn items(&self) -> MutexGuard<'_, Vec<Value>> {
        self.0.items.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn len(&self) -> usize {
        self.items().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, index: usize) -> Option<Value> {
        self.items().get(index).cloned()
    }

    /// The items as they are now.
    pub fn to_vec(&self) -> Vec<Value> {
        self.items().clone()
    }

    /// Replace an item. Does nothing if there is no such item.
    pub fn set(&self, index: usize, value: Value) {
        let old = self.items().get_mut(index).map(|item| std::mem::replace(item, value));
        drop(old); // without the lock
    }

    pub fn push(&self, value: Value) {
        self.items().push(value);
    }

    /// New items are [`Value::Null`]. False, without a change, if `len` is above [`MAX_LENGTH`].
    #[must_use]
    pub fn resize(&self, len: usize) -> bool {
        if len > MAX_LENGTH {
            return false;
        }
        let mut items = self.items();
        let cut = if len < items.len() { items.split_off(len) } else { Vec::new() };
        items.resize(len, Value::Null);
        drop(items);
        drop(cut); // without the lock
        true
    }

    /// `set` and `resize` refuse to change it. Other commands may still do so.
    pub fn is_read_only(&self) -> bool {
        self.0.read_only.load(Ordering::Relaxed)
    }

    pub fn set_read_only(&self, read_only: bool) {
        self.0.read_only.store(read_only, Ordering::Relaxed);
    }

    /// Whether a change to one is a change to the other.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// `CheckArrayInValue`: whether `value` is this array or has it somewhere inside.
    pub fn is_inside(&self, value: &Value) -> bool {
        let mut waiting = vec![value.clone()];
        // Without this, arrays that hold the same array twice take exponential time, as in C++.
        let mut seen = HashSet::new();
        while let Some(value) = waiting.pop() {
            let Value::Array(array) = value else { continue };
            if self.is_same(&array) {
                return true;
            }
            if seen.insert(Arc::as_ptr(&array.0)) {
                let items = array.items();
                waiting.extend(items.iter().filter(|v| matches!(v, Value::Array(_))).cloned());
            }
        }
        false
    }
}

impl fmt::Debug for Array {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Array({} items)", self.len())
    }
}

/// Frees deeply nested arrays without recursion.
impl Drop for ArrayData {
    fn drop(&mut self) {
        fn take(data: &mut ArrayData) -> Vec<Value> {
            std::mem::take(data.items.get_mut().unwrap_or_else(PoisonError::into_inner))
        }
        let mut waiting = take(self);
        while let Some(value) = waiting.pop() {
            if let Value::Array(array) = value {
                if let Some(mut data) = Arc::into_inner(array.0) {
                    waiting.append(&mut take(&mut data));
                }
            }
        }
    }
}

/// A value of a type that belongs to the game: a unit, a group, a side.
///
/// `data` is whatever the game needs to find it again. [`Host`] turns it into text and
/// compares it, because that can depend on the state of the world: a unit that was deleted
/// equals `objNull`.
#[derive(Clone)]
pub struct Object {
    ty: Type,
    type_name: &'static str,
    data: Arc<dyn Any + Send + Sync>,
}

impl Object {
    /// `type_name`: for debug output.
    pub fn new(ty: Type, type_name: &'static str, data: impl Any + Send + Sync) -> Self {
        Self { ty, type_name, data: Arc::new(data) }
    }

    pub const fn game_type(&self) -> Type {
        self.ty
    }

    pub fn get<T: Any>(&self) -> Option<&T> {
        self.data.downcast_ref()
    }
}

impl fmt::Debug for Object {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Object({})", self.type_name)
    }
}
