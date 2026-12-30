//! The parser. It works out the value while it reads, without building a tree.
//!
//! The algorithm is that of the C++ `Vyhod` and `VyhCast`. Its results for malformed text are
//! part of the behaviour, so this follows the original step by step. Operands and operators wait
//! on one stack. Brackets do not go there: each adds [`BRACKET`] to the priority of what is
//! inside.

use poseidon_core::text::to_lower;

use crate::commands::{Commands, Functions, Operators, BRACKET, UNARY};
use crate::error::{Detail, Error};
use crate::evaluator::{operator_detail, Evaluator};
use crate::host::Host;
use crate::text::{in_name, is_space, name_at, parse_number, skip_space, starts_name};
use crate::types::Type;
use crate::value::Value;

/// `SL`
const MAX_ENTRIES: usize = 256;
/// `MAX_EXPR_LEN`
const MAX_NAME: usize = 1023;
/// How much of the text after the error is shown.
const MAX_SHOWN: usize = 256;

struct Entry<'a, H> {
    value: Value,
    kind: Kind<'a, H>,
    priority: i32,
}

enum Kind<'a, H> {
    /// A finished value: `<bin>`
    Value,
    /// An item of an array that is not complete yet: `<lst>`
    Item,
    /// Waits for its operand. The value is 0, which malformed text can put into an array.
    Function(&'a Functions<H>),
    /// Has its left operand and waits for the right one.
    Operator(&'a Operators<H>),
}

// Not derived, because that would need `H: Clone`.
impl<H> Clone for Kind<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Kind<'_, H> {}

/// The evaluation stopped, and the error is set. This is the value to return anyway.
struct Stop(Value);

pub(crate) struct Parser<'a, H> {
    pub state: &'a mut Evaluator<H>,
    host: &'a mut H,
    commands: &'a Commands<H>,
    /// Has no NUL.
    text: &'a [u8],
    pos: usize,
    /// `_subexpBeg`: where the current statement starts, for the error message.
    statement: usize,
    stack: Vec<Entry<'a, H>>,
    /// `_parPrior` and `_listPrior`: [`BRACKET`] for every open `(` and `[`.
    round: i32,
    square: i32,
}

impl<'a, H: Host> Parser<'a, H> {
    pub fn new(
        state: &'a mut Evaluator<H>,
        host: &'a mut H,
        commands: &'a Commands<H>,
        text: &'a [u8],
    ) -> Self {
        state.set_pos(0);
        Self {
            state,
            host,
            commands,
            text,
            pos: 0,
            statement: 0,
            stack: Vec::new(),
            round: 0,
            square: 0,
        }
    }

    /// `GameState::Evaluate`
    pub fn evaluate(&mut self) -> Value {
        self.state.clear_error();
        if self.at_end() {
            return Value::Scalar(0.0);
        }
        let value = self.expression();
        self.show_error();
        value
    }

    /// `EvaluateMultiple` and `Execute`. The second is `strict`: when checking, a value at the
    /// end is an error too.
    pub fn run(&mut self, local_only: bool, strict: bool) -> Value {
        self.state.clear_error();
        let checking = self.state.is_checking();
        let mut result = Value::Null;
        while !self.at_end() {
            if checking && !result.game_type().overlaps(Type::NOTHING) {
                self.sync();
                self.state.type_error(Type::NOTHING, result.game_type());
                break;
            }
            self.skip_space();
            self.statement = self.pos;
            if is_assignment(self.rest()) {
                if !self.assignment(local_only) {
                    break;
                }
                result = Value::Null;
            } else {
                let value = self.expression();
                match self.state.last_error() {
                    None => {
                        result = value;
                        if strict && checking && !result.game_type().overlaps(Type::NOTHING) {
                            self.state.type_error(Type::NOTHING, result.game_type());
                            break;
                        }
                    }
                    Some(error) => {
                        if error == Error::Break {
                            result = value;
                        }
                        break;
                    }
                }
            }
            self.skip_space();
            match self.peek() {
                0 => break,
                b';' => {}
                b',' if !checking => {}
                _ => {
                    self.fail(Error::Semicolon);
                    break;
                }
            }
            self.pos += 1;
        }
        self.show_error();
        result
    }

    /// `PerformAssignment`. False: stop here.
    fn assignment(&mut self, mut local_only: bool) -> bool {
        let declare = is_private(self.rest());
        if declare {
            self.pos += b"private".len();
            self.skip_space();
        }
        let name = if starts_name(self.peek()) { name_at(self.rest()) } else { b"" };
        self.pos += name.len();
        if name.is_empty() {
            self.fail(Error::BadVariable);
            return false;
        }
        let name = to_lower(&name[..name.len().min(MAX_NAME)]);
        self.skip_space();
        if self.peek() != b'=' {
            self.fail(Error::EqualsSign);
            return false;
        }
        self.sync();
        if declare {
            // Without local variables this is an error, but the evaluation below forgets it.
            self.state.declare_local(&name);
            local_only = true;
        }
        if self.state.is_read_only(&name) {
            self.state.set_error(Error::BadVariable);
            return false;
        }
        self.pos += 1;
        self.skip_space();
        let value = self.expression();
        if self.state.last_error().is_some() {
            return false;
        }
        self.sync();
        if self.state.is_checking() {
            let ty = value.game_type();
            if ty == Type::NOTHING || ty.overlaps(Type::CONTROL) {
                self.state.type_error(Type::ANY, ty);
            }
            return ty != Type::NOTHING;
        }
        // Errors of these do not stop the script, and the next statement forgets them.
        if local_only {
            self.state.set_local(&name, value.clone(), false);
        }
        self.state.set(&name, value, false);
        true
    }

    /// `Vyhod` and `CleanStack`: one expression, up to a `;` or the end.
    fn expression(&mut self) -> Value {
        self.round = 0;
        self.square = 0;
        self.state.clear_error();
        let result = if matches!(self.peek(), 0 | b';') {
            Ok(Value::Null)
        } else {
            self.operands_and_operators()
        };
        self.stack.clear();
        self.sync();
        result.unwrap_or_else(|Stop(value)| value)
    }

    fn operands_and_operators(&mut self) -> Result<Value, Stop> {
        loop {
            self.skip_space();
            match self.peek() {
                b'(' => {
                    self.pos += 1;
                    self.round += BRACKET;
                    continue;
                }
                b'[' => {
                    self.pos += 1;
                    self.skip_space();
                    if self.peek() != b']' {
                        self.square += BRACKET;
                        continue;
                    }
                    self.pos += 1;
                    self.push(Value::array([]), Kind::Value, -1)?;
                }
                _ => {
                    if let Some(function) = self.function() {
                        self.pos += function.key.len();
                        let priority = UNARY + self.round + self.square;
                        self.push(Value::Scalar(0.0), Kind::Function(function), priority)?;
                        continue;
                    }
                    if self.stack.len() >= MAX_ENTRIES {
                        return Err(self.stop(Error::LineTooLong));
                    }
                    let value = self.operand();
                    self.push(value, Kind::Value, -1)?;
                    self.check_error()?;
                }
            }
            if let Some(value) = self.after_operand()? {
                return Ok(value);
            }
        }
    }

    /// `CekejBinar`: what can follow a value. Returns the result at the end of the expression.
    fn after_operand(&mut self) -> Result<Option<Value>, Stop> {
        loop {
            self.skip_space();
            match self.peek() {
                b',' if self.square > 0 => {
                    self.pos += 1;
                    self.finish_item()?;
                    return Ok(None);
                }
                b',' if self.state.is_checking() => return Err(self.stop_0(Error::OpeningBracket)),
                b']' => {
                    self.pos += 1;
                    self.finish_item()?;
                    self.square -= BRACKET;
                    if self.square < 0 {
                        return Err(self.stop_0(Error::OpeningBracket));
                    }
                    // With brackets in the wrong order this can also take operators.
                    let inside = self.square + self.round + BRACKET;
                    let others = self.stack.iter().rposition(|entry| entry.priority < inside);
                    let items = self.stack.split_off(others.map_or(0, |last| last + 1));
                    let items: Vec<_> = items.into_iter().map(|entry| entry.value).collect();
                    self.push(Value::array(items), Kind::Value, -1)?;
                }
                b')' => {
                    self.pos += 1;
                    self.round -= BRACKET;
                    if self.round < 0 {
                        return Err(self.stop_0(Error::OpeningBracket));
                    }
                }
                end @ (b',' | b';' | 0) => {
                    // After `;` a missing `]` is no error.
                    if self.round != 0 || (end == 0 && self.square != 0) {
                        return Err(self.stop_0(Error::ClosingBracket));
                    }
                    self.reduce(0)?;
                    return Ok(self.stack.pop().map(|entry| entry.value));
                }
                _ => {
                    let operator = self.operator()?;
                    self.pos += operator.key.len();
                    let priority = operator.priority as i32 + self.round + self.square;
                    self.reduce(priority)?;
                    self.change_top(Kind::Operator(operator), priority);
                    return Ok(None);
                }
            }
        }
    }

    /// Before `,` or `]`: the value on top becomes an item.
    fn finish_item(&mut self) -> Result<(), Stop> {
        let priority = self.round + self.square;
        self.reduce(priority)?;
        self.change_top(Kind::Item, priority);
        Ok(())
    }

    fn change_top(&mut self, kind: Kind<'a, H>, priority: i32) {
        if let Some(top) = self.stack.last_mut() {
            top.kind = kind;
            top.priority = priority;
        }
    }

    fn push(&mut self, value: Value, kind: Kind<'a, H>, priority: i32) -> Result<(), Stop> {
        if self.stack.len() >= MAX_ENTRIES {
            return Err(self.stop(Error::LineTooLong));
        }
        self.stack.push(Entry { value, kind, priority });
        Ok(())
    }

    /// The function that the text starts with. A global variable hides one of the same name.
    fn function(&self) -> Option<&'a Functions<H>> {
        if self.peek().is_ascii_alphabetic() {
            let name = to_lower(name_at(self.rest()));
            return self.commands.find_function(&name).filter(|_| !self.is_hidden(&name));
        }
        let find = |len| self.commands.find_function(self.rest().get(..len)?);
        find(2).or_else(|| find(1))
    }

    fn operator(&mut self) -> Result<&'a Operators<H>, Stop> {
        let mut name = &b""[..];
        let found = if starts_name(self.peek()) {
            name = name_at(self.rest());
            let name = to_lower(name);
            self.commands.find_operator(&name).filter(|_| !self.is_hidden(&name))
        } else {
            let find = |len| self.commands.find_operator(self.rest().get(..len)?);
            find(2).or_else(|| find(1))
        };
        found.ok_or_else(|| {
            let name = name[..name.len().min(255)].to_vec();
            self.sync();
            self.state.set_error_with(Error::Operator, Detail::Name(name));
            Stop(Value::Null)
        })
    }

    fn is_hidden(&self, name: &[u8]) -> bool {
        !self.state.is_checking() && self.state.globals().contains(name)
    }

    /// `VyhCast`: apply the functions and operators that wait on the stack, as long as their
    /// priority is at least `priority`.
    fn reduce(&mut self, priority: i32) -> Result<(), Stop> {
        self.sync();
        while let [.., waiting, top] = self.stack.as_slice() {
            if !matches!(top.kind, Kind::Value) || priority > waiting.priority {
                break;
            }
            let (kind, left, right) = (waiting.kind, waiting.value.clone(), top.value.clone());
            let result = match kind {
                Kind::Value | Kind::Item => break,
                Kind::Function(f) => self.call_function(f, &right),
                Kind::Operator(o) => self.call_operator(o, &left, &right),
            };
            let Some(result) = result else { break };
            self.stack.pop();
            // An error in the command does not end this loop.
            if let Some(top) = self.stack.last_mut() {
                top.value = result;
            }
            self.change_top(Kind::Value, self.round + self.square);
        }
        self.check_error()
    }

    /// `None`: the operand has the wrong type.
    fn call_function(&mut self, f: &Functions<H>, operand: &Value) -> Option<Value> {
        let ty = operand.game_type();
        let mut fitting = f.variants.iter().filter(|variant| variant.operand.overlaps(ty));
        if self.state.is_checking() {
            let results = fitting.fold(Type::NONE, |all, variant| all | variant.result);
            if results != Type::NONE {
                return Some(Value::Nil(results));
            }
        } else if let Some(variant) = fitting.next().filter(|_| !self.is_hidden(&f.key)) {
            return Some(if operand.is_nil() {
                Value::Nil(variant.result)
            } else {
                (variant.run)(self.state, self.host, operand)
            });
        }
        self.mismatch(f.mismatch(ty), &f.key);
        None
    }

    fn call_operator(&mut self, o: &Operators<H>, left: &Value, right: &Value) -> Option<Value> {
        let (left_type, right_type) = (left.game_type(), right.game_type());
        let mut fitting = o.variants.iter().filter(|variant| {
            variant.left.overlaps(left_type) && variant.right.overlaps(right_type)
        });
        if self.state.is_checking() {
            let results = fitting.fold(Type::NONE, |all, variant| all | variant.result);
            if results != Type::NONE {
                return Some(Value::Nil(results));
            }
        } else if let Some(variant) = fitting.next().filter(|_| !self.is_hidden(&o.key)) {
            return Some(if left.is_nil() || right.is_nil() {
                Value::Nil(variant.result)
            } else {
                (variant.run)(self.state, self.host, left, right)
            });
        }
        self.mismatch(o.mismatch(left_type, right_type), &o.key);
        None
    }

    fn mismatch(&mut self, types: Option<(Type, Type)>, name: &[u8]) {
        match types {
            Some((expected, found)) => {
                self.state.set_error_with(Error::Type, operator_detail(expected, found, name));
            }
            None => self.state.set_error(Error::Generic),
        }
    }

    /// `Const`: a variable, a command without operands, a string or a number.
    fn operand(&mut self) -> Value {
        match self.rest() {
            [c, ..] if starts_name(*c) => self.named(),
            [b'"', ..] => self.string(),
            [b'{', ..] => self.block(),
            [b'0', b'x', ..] => self.hexadecimal(2),
            [b'$', ..] => self.hexadecimal(1),
            rest => {
                let (number, len) = parse_number(rest);
                self.pos += len;
                if len == 0 {
                    self.fail(Error::Number);
                }
                Value::Scalar(number as f32)
            }
        }
    }

    fn named(&mut self) -> Value {
        let name = name_at(self.rest());
        self.pos += name.len();
        let name = to_lower(&name[..name.len().min(MAX_NAME)]);
        self.sync();
        let checking = self.state.is_checking();
        if name[0] == b'_' {
            return if self.state.has_locals() {
                self.state.get_local(&name)
            } else {
                self.state.set_error(Error::Namespace);
                Value::Null
            };
        }
        if let Some(nular) = self.commands.find_nular(&name).filter(|_| !self.is_hidden(&name)) {
            return if checking {
                Value::Nil(nular.result)
            } else {
                (nular.run)(self.state, self.host)
            };
        }
        if checking {
            Value::Nil(Type::VOID)
        } else {
            self.state.get(&name)
        }
    }

    /// Text between quotes. Two quotes inside mean one.
    fn string(&mut self) -> Value {
        let mut value = Vec::new();
        loop {
            self.pos += 1;
            let rest = self.rest();
            let Some(end) = rest.iter().position(|&c| c == b'"') else {
                self.pos = self.text.len();
                self.fail(Error::Number);
                return Value::string("");
            };
            value.extend(&rest[..end]);
            self.pos += end + 1;
            if self.peek() != b'"' {
                return Value::string(value);
            }
            value.push(b'"');
        }
    }

    /// Text between `{` and the `}` that belongs to it. Quotes stay as they are, and brackets
    /// between quotes do not count.
    fn block(&mut self) -> Value {
        self.pos += 1;
        let rest = self.rest();
        let mut level = 1;
        let mut quoted = false;
        for (at, c) in rest.iter().enumerate() {
            match c {
                b'"' => quoted = !quoted,
                b'{' if !quoted => level += 1,
                b'}' if !quoted => level -= 1,
                _ => {}
            }
            if level == 0 {
                self.pos += at + 1;
                return Value::string(&rest[..at]);
            }
        }
        self.fail(Error::ClosingBracket);
        Value::string("")
    }

    fn hexadecimal(&mut self, prefix: usize) -> Value {
        self.pos += prefix;
        let digits = self.rest();
        let digits = digits.iter().map_while(|&c| char::from(c).to_digit(16));
        let len = digits.clone().count();
        self.pos += len;
        if len == 0 {
            self.fail(Error::Number);
        }
        let number = digits.fold(0u32, |number, digit| number.wrapping_mul(16) + digit);
        Value::Scalar(number as i32 as f32)
    }

    /// `ShowError`
    fn show_error(&mut self) {
        self.sync();
        if matches!(self.state.last_error(), None | Some(Error::Break)) {
            return;
        }
        let after = self.rest();
        let place =
            [&self.text[self.statement..self.pos], b"|#|", &after[..after.len().min(MAX_SHOWN)]]
                .concat();
        let text = self.state.last_error_text(self.host);
        self.host.show_error(&place, &text);
    }

    /// Tell the evaluator where we are. Needed before a command runs and before an error.
    fn sync(&mut self) {
        self.state.set_pos(self.pos);
    }

    fn fail(&mut self, error: Error) {
        self.sync();
        self.state.set_error(error);
    }

    fn stop(&mut self, error: Error) -> Stop {
        self.fail(error);
        Stop(Value::Null)
    }

    /// Some errors return 0 in C++, and not nothing.
    fn stop_0(&mut self, error: Error) -> Stop {
        self.fail(error);
        Stop(Value::Scalar(0.0))
    }

    fn check_error(&self) -> Result<(), Stop> {
        match self.state.last_error() {
            None => Ok(()),
            Some(_) => Err(Stop(Value::Null)),
        }
    }

    fn rest(&self) -> &'a [u8] {
        &self.text[self.pos..]
    }

    /// The next byte, 0 at the end.
    fn peek(&self) -> u8 {
        self.text.get(self.pos).copied().unwrap_or(0)
    }

    pub fn at_end(&self) -> bool {
        self.pos >= self.text.len()
    }

    fn skip_space(&mut self) {
        self.pos += self.rest().iter().take_while(|&&c| is_space(c)).count();
    }
}

/// Whether the text starts with the word `private`. Only here case matters.
fn is_private(text: &[u8]) -> bool {
    text.strip_prefix(b"private").is_some_and(|rest| !rest.first().is_some_and(|&c| in_name(c)))
}

/// `CheckAssignment`: whether the text starts like `name =` or `private _name =`. The name can
/// be missing or a number, which is an error later.
fn is_assignment(text: &[u8]) -> bool {
    let has_equals_sign = |text: &[u8]| {
        let rest = skip_space(&text[name_at(text).len()..]);
        rest.first() == Some(&b'=') && rest.get(1) != Some(&b'=')
    };
    if is_private(text) {
        let rest = skip_space(&text[b"private".len()..]);
        if rest.first() == Some(&b'_') && has_equals_sign(rest) {
            return true;
        }
    }
    has_equals_sign(text)
}
