//! `SqsRunner`: runs an SQS script to its end without waiting.
//!
//! This is what the evaluator tool and the mock `exec` use. The game has its own runner, which
//! goes on in the next frame: `Script` in `Game/Scripting/Scripts.cpp`.

use poseidon_core::text::{eq_ignore_case, to_lower, truncate_to_buf, until_nul};

use crate::error::Error;
use crate::evaluator::Evaluator;
use crate::host::Host;
use crate::text::{is_space, skip_space};
use crate::value::Value;

/// `SqsLine`. The parts are done in this order, and empty ones are skipped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// `&`: evaluated, but this runner does not wait for that time.
    pub suspend_until: Vec<u8>,
    /// `@`: evaluated once, and the result is ignored.
    pub wait_until: Vec<u8>,
    /// `?`
    pub condition: Vec<u8>,
    pub statement: Vec<u8>,
}

/// `SqsLabel`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub name: Vec<u8>,
    /// Index into the lines of the script. This can be one past the last line.
    pub line: usize,
}

/// A script that was split into lines.
#[derive(Clone, Debug, Default)]
pub struct SqsScript {
    pub lines: Vec<Line>,
    pub labels: Vec<Label>,
}

impl SqsScript {
    /// Never fails. A line that starts with `?` but has no `:` is left out.
    pub fn parse(text: &[u8]) -> Self {
        let mut script = Self::default();
        for line in text.split(|&c| c == b'\n') {
            script.parse_line(until_nul(line.strip_suffix(b"\r").unwrap_or(line)));
        }
        script
    }

    fn parse_line(&mut self, line: &[u8]) {
        let line = skip_space(line);
        let Some((first, rest)) = line.split_first() else { return };
        match first {
            b';' => {}
            b'#' => {
                self.labels.push(Label { name: trim(rest).into(), line: self.lines.len() });
            }
            b'&' => self.lines.push(Line { suspend_until: trim(rest).into(), ..Line::default() }),
            b'~' => {
                let statement = [b"__waituntil = _time+(", trim(rest), b")"].concat();
                self.lines.push(Line {
                    statement: truncate_to_buf(&statement, 256).into(),
                    ..Line::default()
                });
                self.lines.push(Line { suspend_until: b"__waituntil".to_vec(), ..Line::default() });
            }
            b'@' => self.lines.push(Line { wait_until: trim(rest).into(), ..Line::default() }),
            b'?' => {
                let rest = skip_space(rest);
                if let Some(colon) = rest.iter().position(|&c| c == b':') {
                    self.lines.push(Line {
                        condition: rest[..colon].into(),
                        statement: skip_space(&rest[colon + 1..]).into(),
                        ..Line::default()
                    });
                }
            }
            _ => self.lines.push(Line { statement: trim(line).into(), ..Line::default() }),
        }
    }

    /// Run the script with `argument` as `_this`. Ends without an error after 10000 lines.
    ///
    /// Only an error in a statement ends the script, and `exitWith` counts as one. Errors in
    /// conditions and times do not.
    pub fn run<H: Host>(
        &self,
        state: &mut Evaluator<H>,
        host: &mut H,
        argument: &Value,
    ) -> Result<(), Error> {
        const MAX_LINES: usize = 10_000;
        let error = state.nested(|state| {
            state.set_local(b"_this", argument.clone(), true);
            state.set(b"_time", Value::Scalar(0.0), false);
            let mut next = 0;
            for _ in 0..MAX_LINES {
                let line = self.lines.get(next)?;
                next += 1;
                if !line.suspend_until.is_empty() {
                    state.evaluate(host, &line.suspend_until);
                }
                if !line.wait_until.is_empty() {
                    state.run_bool(host, &line.wait_until);
                }
                if !line.condition.is_empty() && !state.run_bool(host, &line.condition) {
                    continue;
                }
                let statement = trim(&line.statement);
                if statement.is_empty() {
                    continue;
                }
                if let Some(label) = goto_target(statement) {
                    // An unknown label ends the script.
                    next = self.labels.iter().find(|l| eq_ignore_case(&l.name, label))?.line;
                } else if eq_ignore_case(statement, b"exit") {
                    return None;
                } else {
                    state.execute(host, statement);
                    if let Some(error) = state.last_error() {
                        return Some(error);
                    }
                }
            }
            None
        });
        error.map_or(Ok(()), Err)
    }
}

/// The label if the statement is `goto "label"`. The quotes are optional.
fn goto_target(statement: &[u8]) -> Option<&[u8]> {
    let rest = statement.get(4..)?;
    if to_lower(&statement[..4]) != b"goto" || !rest.first().map_or(true, |&c| is_space(c)) {
        return None;
    }
    let label = trim(rest);
    Some(label.strip_prefix(b"\"").and_then(|l| l.strip_suffix(b"\"")).unwrap_or(label))
}

/// Removes fewer kinds of white space than `isspace` knows.
fn trim(text: &[u8]) -> &[u8] {
    let blank = |c: &u8| matches!(c, b' ' | b'\t' | b'\r' | b'\n');
    let start = text.iter().take_while(|&c| blank(c)).count();
    let end = text[start..].iter().rev().take_while(|&c| blank(c)).count();
    &text[start..text.len() - end]
}
