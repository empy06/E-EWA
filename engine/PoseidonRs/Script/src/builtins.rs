//! The commands of the language itself, which need no game.

use std::sync::Arc;

use poseidon_core::text::eq_ignore_case;

use crate::commands::{Commands, Priority};
use crate::error::Error;
use crate::evaluator::Evaluator;
use crate::host::Host;
use crate::text::{to_int, Text};
use crate::types::Type;
use crate::value::{Array, ForFrom, ForTo, Value, MAX_LENGTH};

pub(crate) fn register<H: Host>(commands: &mut Commands<H>) {
    use Priority::*;
    const SCALAR: Type = Type::SCALAR;
    const ARRAY: Type = Type::ARRAY;
    const BOOL: Type = Type::BOOL;
    const STRING: Type = Type::STRING;
    const NOTHING: Type = Type::NOTHING;
    const VOID: Type = Type::VOID;
    const ANY: Type = Type::ANY;

    let c = commands;
    c.operator(
        SCALAR,
        "^",
        Power,
        |_, _, a, b| scalar(a.as_scalar().powf(b.as_scalar())),
        SCALAR,
        SCALAR,
    );
    c.operator(
        SCALAR,
        "*",
        Multiply,
        |_, _, a, b| scalar(a.as_scalar() * b.as_scalar()),
        SCALAR,
        SCALAR,
    );
    c.operator(SCALAR, "/", Multiply, divide, SCALAR, SCALAR);
    c.operator(SCALAR, "%", Multiply, modulo, SCALAR, SCALAR);
    c.operator(SCALAR, "mod", Multiply, modulo, SCALAR, SCALAR);
    c.operator(SCALAR, "atan2", Multiply, atan2, SCALAR, SCALAR);
    c.operator(
        SCALAR,
        "+",
        Add,
        |_, _, a, b| scalar(a.as_scalar() + b.as_scalar()),
        SCALAR,
        SCALAR,
    );
    c.operator(
        SCALAR,
        "-",
        Add,
        |_, _, a, b| scalar(a.as_scalar() - b.as_scalar()),
        SCALAR,
        SCALAR,
    );
    c.operator(
        BOOL,
        ">=",
        Comparison,
        |_, _, a, b| (a.as_scalar() >= b.as_scalar()).into(),
        SCALAR,
        SCALAR,
    );
    c.operator(
        BOOL,
        "<=",
        Comparison,
        |_, _, a, b| (a.as_scalar() <= b.as_scalar()).into(),
        SCALAR,
        SCALAR,
    );
    c.operator(
        BOOL,
        ">",
        Comparison,
        |_, _, a, b| (a.as_scalar() > b.as_scalar()).into(),
        SCALAR,
        SCALAR,
    );
    c.operator(
        BOOL,
        "<",
        Comparison,
        |_, _, a, b| (a.as_scalar() < b.as_scalar()).into(),
        SCALAR,
        SCALAR,
    );
    c.operator(
        BOOL,
        "==",
        Comparison,
        |_, _, a, b| (a.as_scalar() == b.as_scalar()).into(),
        SCALAR,
        SCALAR,
    );
    c.operator(
        BOOL,
        "!=",
        Comparison,
        |_, _, a, b| (a.as_scalar() != b.as_scalar()).into(),
        SCALAR,
        SCALAR,
    );
    c.operator(BOOL, "==", Comparison, |_, _, a, b| same_text(a, b).into(), STRING, STRING);
    c.operator(BOOL, "!=", Comparison, |_, _, a, b| (!same_text(a, b)).into(), STRING, STRING);
    c.operator(STRING, "+", Add, join_text, STRING, STRING);
    c.operator(ARRAY, "+", Add, join_arrays, ARRAY, ARRAY);
    c.operator(ARRAY, "-", Add, subtract_arrays, ARRAY, ARRAY);
    for name in ["&&", "and"] {
        c.operator(BOOL, name, And, |_, _, a, b| (a.as_bool() && b.as_bool()).into(), BOOL, BOOL);
    }
    for name in ["||", "or"] {
        c.operator(BOOL, name, Or, |_, _, a, b| (a.as_bool() || b.as_bool()).into(), BOOL, BOOL);
    }
    c.operator(VOID, "select", Function, select, ARRAY, SCALAR);
    c.operator(VOID, "select", Function, select, ARRAY, BOOL);
    c.operator(NOTHING, "set", Function, set, ARRAY, ARRAY);
    c.operator(NOTHING, "resize", Function, resize, ARRAY, SCALAR);
    c.operator(SCALAR, "count", Function, count_if, STRING, ARRAY);
    c.operator(NOTHING, "forEach", Function, for_each, STRING, ARRAY);
    c.operator(
        BOOL,
        "in",
        Function,
        |_, host, a, b| position(host, b, a).is_some().into(),
        VOID,
        ARRAY,
    );
    c.operator(SCALAR, "find", Function, find, ARRAY, VOID);
    c.operator(ANY, "then", Function, then, Type::IF, STRING);
    c.operator(ANY, "then", Function, then_else, Type::IF, ARRAY);
    c.operator(ANY, "exitWith", Function, exit_with, Type::IF, STRING);
    c.operator(
        ARRAY,
        "else",
        FunctionFirst,
        |_, _, a, b| Value::array([a.clone(), b.clone()]),
        STRING,
        STRING,
    );
    c.operator(NOTHING, "do", Function, while_do, Type::WHILE, STRING);
    c.operator(Type::FOR_FROM, "from", Function, for_from, Type::FOR, SCALAR);
    c.operator(Type::FOR_TO, "to", Function, for_to, Type::FOR_FROM, SCALAR);
    c.operator(Type::FOR_TO, "step", Function, for_step, Type::FOR_TO, SCALAR);
    c.operator(ANY, "do", Function, for_do, Type::FOR_TO, STRING);
    c.operator(ANY, "call", Function, call_with, VOID, STRING);

    c.function(
        SCALAR,
        "sin",
        |_, _, a| scalar(f64::from(radians(a.as_scalar())).sin() as f32),
        SCALAR,
    );
    c.function(SCALAR, "random", |_, host, a| scalar(host.random() * a.as_scalar()), SCALAR);
    c.function(
        SCALAR,
        "cos",
        |_, _, a| scalar(f64::from(radians(a.as_scalar())).cos() as f32),
        SCALAR,
    );
    for name in ["tg", "tan"] {
        // 90 degrees is no error, although there is an error code for it.
        c.function(
            SCALAR,
            name,
            |_, _, a| scalar(f64::from(radians(a.as_scalar())).tan() as f32),
            SCALAR,
        );
    }
    c.function(SCALAR, "asin", |_, _, a| scalar(degrees(a.as_scalar().asin())), SCALAR);
    c.function(SCALAR, "acos", |_, _, a| scalar(degrees(a.as_scalar().acos())), SCALAR);
    for name in ["atg", "atan"] {
        c.function(SCALAR, name, |_, _, a| scalar(degrees(a.as_scalar().atan())), SCALAR);
    }
    c.function(SCALAR, "deg", |_, _, a| scalar(degrees(a.as_scalar())), SCALAR);
    c.function(SCALAR, "rad", |_, _, a| scalar(radians(a.as_scalar())), SCALAR);
    c.function(SCALAR, "log", |_, _, a| scalar(a.as_scalar().log10()), SCALAR);
    c.function(SCALAR, "ln", |_, _, a| scalar(a.as_scalar().ln()), SCALAR);
    c.function(SCALAR, "exp", |_, _, a| scalar(a.as_scalar().exp()), SCALAR);
    c.function(SCALAR, "sqrt", |_, _, a| scalar(a.as_scalar().sqrt()), SCALAR);
    c.function(SCALAR, "abs", |_, _, a| scalar(a.as_scalar().abs()), SCALAR);
    c.function(SCALAR, "+", |_, _, a| a.clone(), SCALAR);
    c.function(ARRAY, "+", |_, _, a| a.duplicate(), ARRAY);
    c.function(SCALAR, "-", |_, _, a| scalar(-a.as_scalar()), SCALAR);
    for name in ["!", "not"] {
        c.function(BOOL, name, |_, _, a| (!a.as_bool()).into(), BOOL);
    }
    c.function(SCALAR, "count", |_, _, a| scalar(a.as_array().len() as f32), ARRAY);
    c.function(ANY, "call", call, STRING);
    c.function(NOTHING, "comment", |_, _, _| Value::Null, STRING);
    c.function(NOTHING, "private", private, STRING | ARRAY);
    // The text runs in this scope, so despite the name it can be any expression.
    c.function(
        ANY,
        "parseSimpleArray",
        |state, host, a| state.evaluate(host, &a.as_text()),
        STRING,
    );
    c.function(Type::IF, "if", |_, _, a| Value::If(a.as_bool()), BOOL);
    c.function(Type::WHILE, "while", |_, _, a| Value::While(a.as_text()), STRING);
    c.function(Type::FOR, "for", |_, _, a| Value::For(a.as_text()), STRING);

    c.nular(VOID, "nil", |_, _| Value::Nil(Type::VOID));
    c.nular(BOOL, "true", |_, _| true.into());
    c.nular(BOOL, "false", |_, _| false.into());
    c.nular(SCALAR, "pi", |_, _| scalar(PI as f32));
}

const fn scalar(value: f32) -> Value {
    Value::Scalar(value)
}

fn fail<H: Host>(state: &mut Evaluator<H>, error: Error) -> Value {
    state.set_error(error);
    Value::Null
}

/// `M_PI`. The C++ has a rounded one of its own on Windows.
#[allow(clippy::approx_constant)]
const PI: f64 = if cfg!(windows) { 3.141_592_653_6 } else { std::f64::consts::PI };

/// `Stupne`
fn radians(degrees: f32) -> f32 {
    (2.0 * PI * f64::from(degrees) / 360.0) as f32
}

/// `Radian`
fn degrees(radians: f32) -> f32 {
    (f64::from(radians * 360.0) / (2.0 * PI)) as f32
}

fn divide<H: Host>(state: &mut Evaluator<H>, _: &mut H, a: &Value, b: &Value) -> Value {
    if b.as_scalar() == 0.0 {
        state.set_error(Error::DivisionByZero);
        return scalar(0.0);
    }
    scalar(a.as_scalar() / b.as_scalar())
}

fn modulo<H: Host>(state: &mut Evaluator<H>, _: &mut H, a: &Value, b: &Value) -> Value {
    if b.as_scalar() == 0.0 {
        state.set_error(Error::DivisionByZero);
        return scalar(0.0);
    }
    scalar(a.as_scalar() % b.as_scalar())
}

fn atan2<H: Host>(state: &mut Evaluator<H>, _: &mut H, a: &Value, b: &Value) -> Value {
    if a.as_scalar() == 0.0 && b.as_scalar() == 0.0 {
        state.set_error(Error::DivisionByZero);
        return scalar(0.0);
    }
    scalar(degrees(a.as_scalar().atan2(b.as_scalar())))
}

fn same_text(a: &Value, b: &Value) -> bool {
    eq_ignore_case(&a.as_text(), &b.as_text())
}

fn join_text<H: Host>(state: &mut Evaluator<H>, _: &mut H, a: &Value, b: &Value) -> Value {
    let (a, b) = (a.as_text(), b.as_text());
    if a.len() + b.len() > MAX_LENGTH {
        return fail(state, Error::Generic);
    }
    Value::string([&*a, &*b].concat())
}

fn join_arrays<H: Host>(state: &mut Evaluator<H>, _: &mut H, a: &Value, b: &Value) -> Value {
    let (mut items, more) = (a.as_array().to_vec(), b.as_array().to_vec());
    if items.len() + more.len() > MAX_LENGTH {
        return fail(state, Error::Generic);
    }
    items.extend(more);
    Value::array(items)
}

fn subtract_arrays<H: Host>(_: &mut Evaluator<H>, host: &mut H, a: &Value, b: &Value) -> Value {
    let mut items = a.as_array().to_vec();
    let remove = b.as_array().to_vec();
    items.retain(|item| !remove.iter().any(|other| item.is_equal(other, host)));
    Value::array(items)
}

fn select<H: Host>(state: &mut Evaluator<H>, _: &mut H, a: &Value, b: &Value) -> Value {
    let array = a.as_array();
    let index = usize::try_from(to_int(b.as_scalar())).unwrap_or(usize::MAX);
    array.get(index).unwrap_or_else(|| {
        // One past the end is nil without an error.
        if index != array.len() {
            state.set_error(Error::DivisionByZero);
        }
        Value::Null
    })
}

fn resize<H: Host>(state: &mut Evaluator<H>, _: &mut H, a: &Value, b: &Value) -> Value {
    let array = a.as_array();
    if array.is_read_only() {
        return fail(state, Error::BadVariable);
    }
    if !array.resize(to_int(b.as_scalar()).max(0) as usize) {
        return fail(state, Error::Generic);
    }
    Value::Null
}

/// `array set [index, value]`
fn set<H: Host>(state: &mut Evaluator<H>, _: &mut H, a: &Value, b: &Value) -> Value {
    let array = a.as_array();
    let argument = b.as_array().to_vec();
    let [index, value] = argument.as_slice() else {
        // C++ reports the size of the array, not of the argument, which is the wrong one.
        state.size_error(array.len(), 2);
        return Value::Null;
    };
    if index.game_type() != Type::SCALAR {
        state.type_error(Type::SCALAR, index.game_type());
        return Value::Null;
    }
    let Ok(index) = usize::try_from(to_int(index.as_scalar())) else {
        return fail(state, Error::DivisionByZero);
    };
    if array.is_read_only() {
        return fail(state, Error::BadVariable);
    }
    if index >= array.len() && !array.resize(index.saturating_add(1)) {
        return fail(state, Error::Generic);
    }
    // DIVERGENCE: for `a set a`, C++ has just moved the array and reads the value from freed
    // memory. `value` here is a copy from before.
    if array.is_inside(value) {
        // DIVERGENCE: C++ does not pass the two numbers of the message, so it shows garbage.
        state.size_error(0, 0);
        return Value::Null;
    }
    array.set(index, value.clone());
    Value::Null
}

/// The index of the first item of `array` that is equal to `value`.
fn position<H: Host>(host: &H, array: &Value, value: &Value) -> Option<usize> {
    array.as_array().to_vec().iter().position(|item| item.is_equal(value, host))
}

fn find<H: Host>(_: &mut Evaluator<H>, host: &mut H, a: &Value, b: &Value) -> Value {
    scalar(position(host, a, b).map_or(-1.0, |index| index as f32))
}

/// `private "_a"` or `private ["_a", "_b"]`
fn private<H: Host>(state: &mut Evaluator<H>, _: &mut H, a: &Value) -> Value {
    let names = match a {
        Value::Array(array) => array.to_vec(),
        name => vec![name.clone()],
    };
    for name in names {
        if name.game_type() != Type::STRING {
            state.type_error(Type::STRING, name.game_type());
            break;
        }
        let name = name.as_text();
        if name.first() != Some(&b'_') {
            return fail(state, Error::Namespace);
        }
        state.declare_local(&name);
    }
    Value::Null
}

fn call<H: Host>(state: &mut Evaluator<H>, host: &mut H, a: &Value) -> Value {
    state.nested(|state| state.run(host, &a.as_text()))
}

fn call_with<H: Host>(state: &mut Evaluator<H>, host: &mut H, a: &Value, b: &Value) -> Value {
    state.nested(|state| {
        state.set_local(b"_this", a.clone(), true);
        state.run(host, &b.as_text())
    })
}

fn then<H: Host>(state: &mut Evaluator<H>, host: &mut H, a: &Value, b: &Value) -> Value {
    if a.as_bool() {
        call(state, host, b)
    } else {
        Value::Null
    }
}

/// `if a then {b} else {c}`: `else` makes an array of its two operands.
fn then_else<H: Host>(state: &mut Evaluator<H>, host: &mut H, a: &Value, b: &Value) -> Value {
    let array = b.as_array().to_vec();
    let [yes, no] = array.as_slice() else {
        state.size_error(array.len(), 2);
        return Value::Null;
    };
    for part in [yes, no] {
        if part.game_type() != Type::STRING {
            // The message asks for a number, as in C++.
            state.type_error(Type::SCALAR, part.game_type());
            return Value::Null;
        }
    }
    call(state, host, if a.as_bool() { yes } else { no })
}

/// `if a exitWith {b}`: ends the block that it is in, with [`Error::Break`].
fn exit_with<H: Host>(state: &mut Evaluator<H>, host: &mut H, a: &Value, b: &Value) -> Value {
    if !a.as_bool() {
        return Value::Null;
    }
    let value = call(state, host, b);
    state.exit_value = value.clone();
    state.set_error(Error::Break);
    value
}

/// Whether a loop should end because of `exitWith`, and with which value.
///
/// The error is that of the context outside the loop body, as in C++. `exitWith` in the body
/// sets it inside, where it ends the body but not the loop, although the C++ comments say
/// otherwise.
fn exit_value<H: Host>(state: &mut Evaluator<H>) -> Option<Value> {
    if state.last_error() != Some(Error::Break) {
        return None;
    }
    state.clear_error();
    Some(state.exit_value.clone())
}

fn while_do<H: Host>(state: &mut Evaluator<H>, host: &mut H, a: &Value, b: &Value) -> Value {
    const MAX_ITERATIONS: usize = 10_000;
    let (condition, body) = (a.as_text(), b.as_text());
    for _ in 0..MAX_ITERATIONS {
        // A condition that is no bool ends the loop, and the error is lost.
        if !state.nested(|state| state.run_bool(host, &condition)) {
            return Value::Null;
        }
        state.nested(|state| state.execute(host, &body));
        if let Some(value) = exit_value(state) {
            return value;
        }
    }
    fail(state, Error::Generic)
}

fn for_from<H: Host>(_: &mut Evaluator<H>, _: &mut H, a: &Value, b: &Value) -> Value {
    Value::ForFrom(Arc::new(ForFrom { variable: a.as_text(), from: b.as_scalar() }))
}

fn for_to<H: Host>(_: &mut Evaluator<H>, _: &mut H, a: &Value, b: &Value) -> Value {
    let Value::ForFrom(start) = a else { return Value::Null };
    Value::ForTo(Arc::new(ForTo {
        variable: start.variable.clone(),
        from: start.from,
        to: b.as_scalar(),
        step: 1.0,
    }))
}

fn for_step<H: Host>(_: &mut Evaluator<H>, _: &mut H, a: &Value, b: &Value) -> Value {
    let Value::ForTo(range) = a else { return Value::Null };
    Value::ForTo(Arc::new(ForTo { step: b.as_scalar(), ..(**range).clone() }))
}

fn for_do<H: Host>(state: &mut Evaluator<H>, host: &mut H, a: &Value, b: &Value) -> Value {
    const MAX_ITERATIONS: usize = 100_000;
    let Value::ForTo(range) = a else { return Value::Null };
    let ForTo { variable, from, to, step } = &**range;
    let body = b.as_text();
    if *step == 0.0 {
        return fail(state, Error::Generic);
    }
    let mut at = *from;
    let mut count = 0;
    while if *step > 0.0 { at <= *to } else { at >= *to } {
        if count >= MAX_ITERATIONS {
            return fail(state, Error::Generic);
        }
        count += 1;
        state.nested(|state| {
            // Fails if the name has no `_`. The body runs all the same.
            state.set_local(variable, scalar(at), false);
            state.execute(host, &body);
        });
        if let Some(value) = exit_value(state) {
            return value;
        }
        if state.last_error().is_some() {
            break;
        }
        at += step;
    }
    Value::Null
}

/// Run `body` with each item of the array as `_x`, while there is no error. All runs share their
/// local variables. The array can grow and shrink meanwhile.
fn each<H: Host>(
    state: &mut Evaluator<H>,
    array: &Array,
    mut body: impl FnMut(&mut Evaluator<H>),
) -> bool {
    state.nested(|state| {
        let mut index = 0;
        while let Some(item) = array.get(index) {
            state.set_local(b"_x", item, true);
            body(state);
            if state.last_error().is_some() {
                return false;
            }
            index += 1;
        }
        true
    })
}

fn count_if<H: Host>(state: &mut Evaluator<H>, host: &mut H, a: &Value, b: &Value) -> Value {
    let condition = a.as_text();
    let mut count = 0;
    let done = each(state, &b.as_array(), |state| {
        count += i32::from(state.run_bool(host, &condition));
    });
    if done {
        scalar(count as f32)
    } else {
        Value::Null
    }
}

fn for_each<H: Host>(state: &mut Evaluator<H>, host: &mut H, a: &Value, b: &Value) -> Value {
    let body: Text = a.as_text();
    each(state, &b.as_array(), |state| state.execute(host, &body));
    Value::Null
}
