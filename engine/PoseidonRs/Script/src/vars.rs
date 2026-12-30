//! Variables: `GameVariable`, `GameVarSpace` and the global variables of `GameState`.

use std::sync::{Arc, Mutex, PoisonError};

use poseidon_core::{Keyed, StringMap};

use crate::text::Text;
use crate::value::Value;

#[derive(Clone, Debug, Default)]
pub struct Variable {
    pub name: Text,
    pub value: Value,
    /// Scripts cannot assign to it. For arrays see also [`Array::is_read_only`].
    ///
    /// [`Array::is_read_only`]: crate::Array::is_read_only
    pub read_only: bool,
}

impl Variable {
    pub fn new(name: impl Into<Text>, value: Value, read_only: bool) -> Self {
        Self { name: name.into(), value, read_only }
    }
}

impl Keyed for Variable {
    fn key(&self) -> &[u8] {
        &self.name
    }
}

/// The variables of one scope. Case matters: scripts use lower case.
///
/// Keep one where C++ keeps a `GameVarSpace`, for a script that goes on in the next frame, and
/// give it to [`Evaluator::with_vars`](crate::Evaluator::with_vars).
#[derive(Clone, Debug, Default)]
pub struct VarSpace(StringMap<Variable>);

impl VarSpace {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, name: &[u8]) -> Option<&Variable> {
        self.0.get(name)
    }

    pub(crate) fn get_mut(&mut self, name: &[u8]) -> Option<&mut Variable> {
        self.0.get_mut(name)
    }

    /// Add a variable or replace the one of that name.
    pub fn insert(&mut self, variable: Variable) {
        self.0.insert(variable);
    }

    pub fn remove(&mut self, name: &[u8]) -> Option<Variable> {
        self.0.remove(name)
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub const fn len(&self) -> usize {
        self.0.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// In the order in which C++ saves them.
    pub fn iter(&self) -> impl Iterator<Item = &Variable> {
        self.0.iter()
    }

    /// `VarLocal`: make sure that the variable exists.
    pub(crate) fn declare(&mut self, name: &[u8]) {
        if self.get(name).is_none() {
            self.insert(Variable::new(name, Value::Nil(crate::Type::VOID), false));
        }
    }
}

/// The variables of a mission. A clone is a handle to the same variables, so several
/// [`Evaluator`](crate::Evaluator)s can work on them, for scripts and for each config file.
#[derive(Clone, Debug)]
pub struct Globals(Arc<Mutex<VarSpace>>);

impl Default for Globals {
    fn default() -> Self {
        let globals = Self(Arc::default());
        globals.reset();
        globals
    }
}

impl Globals {
    pub fn new() -> Self {
        Self::default()
    }

    /// Look at or change all variables. `run` must not use this `Globals` again or run scripts:
    /// it would wait for itself.
    pub fn with<R>(&self, run: impl FnOnce(&mut VarSpace) -> R) -> R {
        run(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn get(&self, name: &[u8]) -> Option<Variable> {
        self.with(|vars| vars.get(name).cloned())
    }

    pub fn contains(&self, name: &[u8]) -> bool {
        self.with(|vars| vars.get(name).is_some())
    }

    /// Replace the variables with those of a new mission: only `this`, which is false.
    pub fn reset(&self) {
        let mut new = VarSpace::new();
        new.insert(Variable::new("this", false.into(), true));
        let old = self.with(|vars| std::mem::replace(vars, new));
        drop(old); // without the lock
    }
}
