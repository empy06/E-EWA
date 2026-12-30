//! What a config needs from other parts of the engine. C++ keeps these as global function
//! tables (`ParamFile::SetDefault...Functions`); here they are passed in.

use poseidon_core::serialize::BinLoader;
use poseidon_core::OutStream;

/// Expression evaluation: `EvaluatorFunctions` together with the local variables of one file.
///
/// Every [`ParamFile`](super::ParamFile) owns one evaluator, so that a `GameVarSpace*` is not
/// needed. The provided methods do what the C++ base class does. Where C++ has a plain and an
/// `Internal` version of a function, which differ only in how the variables get into scope,
/// there is one method here.
///
/// Only enum constants and names that start with `_` are local to the file. All others live in
/// the game state that every file and script shares: after `__EXEC(foo=5)` in one config,
/// `__EVAL(foo)` gives 5 in the next. An implementation has to share those between evaluators.
pub trait Evaluator: Send + Sync {
    /// Forget the local variables, but not the shared ones. Called before a text file is parsed.
    fn reset(&mut self) {}

    fn evaluate_float(&self, _expression: &[u8]) -> f32 {
        0.0
    }

    /// The result as text. It is parsed again as if it had been in the file, so "3" makes an
    /// int.
    fn evaluate_string(&self, expression: &[u8]) -> Vec<u8> {
        expression.to_vec()
    }

    /// `__EXEC(...)`
    fn execute(&mut self, _statement: &[u8]) {}

    /// Define an enum constant. C++ passes `readOnly` and `forceLocal`, which are always true.
    fn set_constant(&mut self, _name: &[u8], _value: f32) {}

    /// Replace the local variables with those stored after the classes of a binary file. The data may
    /// be damaged: check counts against what is left of the stream.
    fn load(&mut self, f: &mut BinLoader<'_>) {
        f.int();
    }

    fn save(&self, out: &mut OutStream) {
        out.write_i32(0);
    }
}

/// The C++ base class `EvaluatorFunctions`.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoEvaluator;

impl Evaluator for NoEvaluator {}

/// Texts that start with `$STR` are looked up in the stringtable when they are read.
pub trait Localizer: Send + Sync {
    /// `key` comes without the `$`.
    fn localize(&self, key: &[u8]) -> Vec<u8> {
        key.to_vec()
    }

    /// `GetLanguageGeneration`: changes with the language, never 0. For
    /// [`LocalizedString`](super::LocalizedString).
    fn generation(&self) -> u32 {
        1
    }

    /// `DecodeLegacyTextToRString` with the current language. For
    /// [`LocalizedString`](super::LocalizedString).
    fn decode(&self, text: Vec<u8>) -> Vec<u8> {
        text
    }
}

/// The C++ base class `LocalizeStringFunctions`: a key is its own translation.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoStringtable;

impl Localizer for NoStringtable {}

/// Access to files by name, as `QIFStreamB` gives, and the preprocessor for text files.
pub trait Files {
    fn read(&self, name: &[u8]) -> Option<Vec<u8>>;

    fn exists(&self, name: &[u8]) -> bool {
        self.read(name).is_some()
    }

    /// `PreprocessorFunctions::Preprocess`. `None` on failure.
    fn preprocess(&self, name: &[u8]) -> Option<Vec<u8>> {
        self.read(name)
    }
}
