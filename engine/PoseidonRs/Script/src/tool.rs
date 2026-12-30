//! `EvaluatorHost`: what the evaluator tool does with a script, and what it prints.

use std::sync::Arc;

use poseidon_core::text::until_nul;

use crate::evaluator::Evaluator;
use crate::mock::{self, MockWorld};
use crate::sqs::SqsScript;
use crate::value::Value;

/// `EvaluatorRunResult`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunResult {
    /// Exit code 0 if set, else 1.
    pub ok: bool,
    pub output: Vec<u8>,
    pub errors: Vec<u8>,
}

/// Runs scripts one after the other in the same [`MockWorld`], with the same global variables.
pub struct Tool {
    pub state: Evaluator<MockWorld>,
    pub world: MockWorld,
}

impl Default for Tool {
    fn default() -> Self {
        Self::new()
    }
}

impl Tool {
    pub fn new() -> Self {
        Self { state: Evaluator::new(Arc::new(mock::commands())), world: MockWorld::new() }
    }

    /// `EvaluateExpression`: run SQF statements. Prints what they wrote or, if that is nothing,
    /// the value of the last one.
    pub fn run_sqf(&mut self, text: &[u8]) -> RunResult {
        self.run(text, None, true)
    }

    /// `EvaluateSqfFile` for the contents of a file, with `args` as `_this`. `test_mode` leaves
    /// out the place of an error.
    pub fn run_sqf_file(&mut self, text: &[u8], args: &[&[u8]], test_mode: bool) -> RunResult {
        if text.is_empty() {
            return RunResult { ok: true, ..RunResult::default() };
        }
        self.run(text, Some(texts(args)), !test_mode)
    }

    fn run(&mut self, text: &[u8], this: Option<Value>, show_place: bool) -> RunResult {
        let Self { state, world } = self;
        world.output.clear();
        let (value, error) = state.nested(|state| {
            if let Some(this) = this {
                state.set_local(b"_this", this, true);
            }
            (state.run(world, text), state.last_error())
        });
        let mut result =
            RunResult { ok: error.is_none(), output: world.output.clone(), errors: Vec::new() };
        if let Some(error) = error {
            // As in C++, this asks for the message outside the scope of the script, where there
            // is none. So the place is never shown either.
            let message = state.last_error_text(world);
            if message.is_empty() {
                let text = format!("Error: {error} (code {})\n", error.code());
                result.errors.extend(text.as_bytes());
            } else {
                result.errors.extend([b"Error: ", &*message, b"\n"].concat());
            }
            let pos = state.last_error_pos();
            if show_place && (1..=text.len()).contains(&pos) {
                let indent = vec![b' '; pos + 1];
                result.errors.extend([b"  ", text, b"\n", &*indent, b"^\n"].concat());
            }
        } else if result.output.is_empty() && !value.is_nil() && !matches!(value, Value::Nothing) {
            result.output = value.to_text(world);
            result.output.push(b'\n');
        }
        result
    }

    /// `EvaluateInlineSqs`
    pub fn run_sqs(&mut self, text: &[u8]) -> RunResult {
        self.run_sqs_with(text, &Value::Null)
    }

    /// `EvaluateSqsFile` for the contents of a file. Without `args`, `_this` is nil.
    pub fn run_sqs_file(&mut self, text: &[u8], args: &[&[u8]]) -> RunResult {
        self.run_sqs_with(text, &if args.is_empty() { Value::Null } else { texts(args) })
    }

    fn run_sqs_with(&mut self, text: &[u8], this: &Value) -> RunResult {
        self.world.output.clear();
        let ok = SqsScript::parse(text).run(&mut self.state, &mut self.world, this).is_ok();
        let mut errors = Vec::new();
        if !ok {
            // See `run`: normally empty.
            let message = self.state.last_error_text(&self.world);
            if !message.is_empty() {
                errors = [b"Error: ", &*message, b"\n"].concat();
            }
        }
        RunResult { ok, output: self.world.output.clone(), errors }
    }
}

fn texts(args: &[&[u8]]) -> Value {
    Value::array(args.iter().map(|arg| Value::string(until_nul(arg))).collect::<Vec<_>>())
}
