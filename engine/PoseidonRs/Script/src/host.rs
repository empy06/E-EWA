//! What the language needs from the program around it.

use std::borrow::Cow;

use crate::error::Error;
use crate::save::{LoadClass, SaveClass};
use crate::types::Type;
use crate::value::{Object, Value};

/// Replaces `GameStateInfoFunctions`, the global random generator and the virtual functions of
/// the game's own `GameData` classes.
///
/// Commands get the host as `&mut H`, so for the game this is the world.
pub trait Host {
    /// `GRandGen.RandomValue()`: at least 0 and below 1.
    fn random(&mut self) -> f32;

    /// `GetErrorString`: the message in the language of the player. `%s` and `%d` are filled in
    /// for [`Error::Operator`] (name), [`Error::Type`] (found, expected) and
    /// [`Error::Dimension`] (found, expected).
    fn error_text(&self, _error: Error) -> Cow<'_, [u8]> {
        Cow::default()
    }

    /// `GetTypeName`: the name of a built-in type in the language of the player.
    fn type_text(&self, _ty: Type) -> Cow<'_, [u8]> {
        Cow::default()
    }

    /// `DisplayErrorMessage`. `place` is the statement with `|#|` where the error is.
    fn show_error(&mut self, _place: &[u8], _text: &[u8]) {}

    /// `GetText` of a game type.
    fn object_text(&self, _object: &Object) -> Vec<u8> {
        Vec::new()
    }

    /// `IsEqualTo` of a game type. Both have the same type.
    fn is_same_object(&self, _a: &Object, _b: &Object) -> bool {
        false
    }

    /// `Serialize` of a game type while saving. The type is already written.
    fn save_object(&self, _object: &Object, _class: &mut dyn SaveClass) {}

    /// The counterpart of [`Host::save_object`]. `None`: the type is unknown.
    fn load_object(&self, _ty: Type, _class: &dyn LoadClass) -> Option<Value> {
        None
    }
}
