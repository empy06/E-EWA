//! The language itself. Ports of `tests/unit/engine/Evaluator` and of `test_expressions.cpp` and
//! `test_errors.cpp`. `script_ops` in the Difftest crate also runs every text in those files.

use std::sync::Arc;

use poseidon_script::{
    is_variable_name, Commands, Error, Evaluator, Host, Type, Value, VarSpace, Variable, MAX_LENGTH,
};

struct NoGame;

impl Host for NoGame {
    fn random(&mut self) -> f32 {
        0.5
    }
}

fn evaluator() -> Evaluator<NoGame> {
    Evaluator::new(Arc::new(Commands::new()))
}

/// The value as text and the error.
fn run(text: &str) -> (String, Option<Error>) {
    let mut state = evaluator();
    let value = state.nested(|state| {
        let value = state.run(&mut NoGame, text.as_bytes());
        (value, state.last_error())
    });
    (String::from_utf8(value.0.to_text(&NoGame)).unwrap(), value.1)
}

#[track_caller]
fn check(cases: &[(&str, &str)]) {
    for (text, want) in cases {
        assert_eq!(run(text), ((*want).to_owned(), None), "{text}");
    }
}

#[test]
fn numbers() {
    check(&[
        ("42", "42"),
        ("3.14", "3.14"),
        ("2 + 3 * 4", "14"),
        ("(2 + 3) * 4", "20"),
        ("2 * 3 ^ 2", "18"),
        ("2 ^ 3 ^ 2", "64"),
        ("10 - 3 - 2", "5"),
        ("17 % 5", "2"),
        ("-7 mod 4", "-3"),
        ("-5 + 3", "-2"),
        ("- - 5", "5"),
        ("0x10 + $f", "31"),
        ("1000000", "1e+06"),
        ("1/3", "0.333333"),
        ("abs -3 + sqrt 16", "7"),
        ("sin 90 + cos 0", "2"),
        ("deg rad 180", "180"),
        ("random 10", "5"),
        ("pi", "3.14159"),
    ]);
}

#[test]
fn comparisons_and_logic() {
    check(&[
        ("5 == 5", "true"),
        ("5 != 3 && 3 < 5 && 5 > 3 && 3 <= 3 && 3 >= 3", "true"),
        ("\"Abc\" == \"aBC\"", "true"),
        ("false || true and not true", "false"),
        ("!true", "false"),
        // Both sides are always evaluated.
        ("a = 0; false && call {a = 1; true}; a", "1"),
    ]);
}

#[test]
fn strings() {
    check(&[
        ("\"hello\" + \" \" + \"world\"", "\"hello world\""),
        // The text of a value does not repeat quotes, so it is not always a valid literal.
        ("\"say \"\"x\"\"\"", "\"say \"x\"\""),
        ("{a {b} c}", "\"a {b} c\""),
    ]);
}

#[test]
fn arrays_are_shared() {
    check(&[
        ("[1, [2, \"a\"], []]", "[1,[2,\"a\"],[]]"),
        ("count [1, 2, 3, 4]", "4"),
        ("[10, 20, 30] select 1", "20"),
        ("[10, 20] select true", "20"),
        ("[1, 2] + [3] - [1]", "[2,3]"),
        ("3 in [1, 2, 3]", "true"),
        ("a = [1]; b = a; b set [2, 5]; a", "[1,<null>,5]"),
        ("a = [1]; b = +a; b set [0, 5]; a", "[1]"),
        ("a = [1, 2, 3]; a resize 1; a", "[1]"),
        ("a = [1]; a resize -5; a", "[]"),
    ]);
    // An array cannot contain itself.
    let mut state = evaluator();
    state.run(&mut NoGame, b"a = [1]; a set [0, [a]]");
    assert_eq!(state.last_error(), Some(Error::Dimension));
    assert_eq!(state.get(b"a").to_text(&NoGame), b"[1]");
}

#[test]
fn control_flow() {
    check(&[
        ("if true then {1}", "1"),
        ("if false then {1} else {2}", "2"),
        ("n = 0; while {n < 5} do {n = n + 1}; n", "5"),
        ("s = 0; {s = s + _x} forEach [1, 2, 3]; s", "6"),
        ("{_x > 1} count [1, 2, 3]", "2"),
        ("s = 0; for \"_i\" from 1 to 9 step 2 do {s = s + _i}; s", "25"),
        ("call {1}", "1"),
        ("42 call {_this + 1}", "43"),
        ("[10, 20] call {(_this select 0) + (_this select 1)}", "30"),
        // `exitWith` ends the loop that it is directly in, and gives it a value.
        ("n = 0; {if (_x == 2) exitWith {}; n = n + _x} forEach [1, 2, 3]; n", "1"),
        ("n = 0; for \"_i\" from 1 to 3 do {if (_i == 2) exitWith {}; n = n + _i}; n", "1"),
        ("n = 0; while {n < 5} do {n = n + 1; if (n == 2) exitWith {}}; n", "2"),
        ("while {true} do {if true exitWith {7}}", "7"),
        ("for \"_i\" from 1 to 9 do {if (_i == 4) exitWith {_i * 2}}", "8"),
        ("n = 0; for \"_i\" from 1 to 3 do {while {true} do {if true exitWith {}}; n = n + 1}; n", "3"),
        ("n = 0; for \"_i\" from 1 to 3 do {if true then {if true exitWith {}}; n = n + 1}; n", "3"),
        // Without a scope of its own, `_i` in the loop would be that of the caller.
        ("_i = 7; call {private \"_i\"; _i = 1}; _i", "7"),
        ("_i = 7; call {_i = 1}; _i", "1"),
    ]);
}

#[test]
fn undefined_values() {
    const NIL: &str = "scalar bool array string 0xfcffffef";
    check(&[
        ("undefined", NIL),
        ("a = 1; a = nil; a", NIL),
        ("undefined + 1", "scalar"),
        ("undefined == 1", "bool"),
    ]);
}

#[test]
fn errors_have_a_position() {
    let mut state = evaluator();
    for (text, error, pos) in [
        ("1 / 0", Error::DivisionByZero, 5),
        ("(1 + 2", Error::ClosingBracket, 6),
        ("1 + 2)", Error::OpeningBracket, 6),
        ("1 foo 2", Error::Operator, 2),
        ("1 < \"a\"", Error::Type, 7),
        // Not a type error, because `+` also takes strings and arrays.
        ("1 + \"a\"", Error::Generic, 7),
        ("\"open", Error::Number, 5),
        ("1; 2 3", Error::Operator, 5),
        ("5 = 3", Error::BadVariable, 0),
    ] {
        state.run(&mut NoGame, text.as_bytes());
        let got = (state.last_error(), state.last_error_pos());
        assert_eq!(got, (Some(error), pos), "{text}");
    }
    state.run(&mut NoGame, b"1 + 1");
    assert_eq!(state.last_error(), None);
}

#[test]
fn malformed_text_is_harmless() {
    for text in ["", " ", ")", "]", "[)", "((-[1,2)),3]", "[((1,2)),3]", "{", "}", "\"", "@#", "1+"]
    {
        run(text);
        run(&text.repeat(1000));
    }
}

#[test]
fn syntax_check_runs_nothing() {
    let mut state = evaluator();
    let host = &mut NoGame;
    assert!(state.check_evaluate(host, b"((a + b) * (c - d)) / ((e + f) ^ (g - h))"));
    assert!(state.check_evaluate(host, b"1 / 0"));
    assert!(!state.check_evaluate(host, b"5 + * 3"));
    assert!(state.check_run_bool(host, b"a > 1"));
    assert!(!state.check_run_bool(host, b"\"text\""));
    assert!(state.check_execute(host, b"a = 1; {b = 2} forEach [1]"));
    assert!(!state.globals().contains(b"a"));
}

#[test]
fn nesting_has_limits() {
    let nested = |depth: usize| {
        format!(
            "n = 0; f = {{n = n + 1; call ([{{n}}, f] select (n < {depth}))}}; call f; r = n; r"
        )
    };
    assert_eq!(run(&nested(61)), ("61".to_owned(), None));
    assert_eq!(run(&nested(100_000)).1, Some(Error::Generic));
    // Would take for ever if the outer calls went on.
    let twice = "n = 0; f = {n = n + 1; call f; call f; m = 1}; call f; m = 1";
    let mut state = evaluator();
    state.execute(&mut NoGame, twice.as_bytes());
    assert_eq!(state.last_error(), Some(Error::Generic));
    assert_eq!(state.get(b"n").as_scalar(), 63.0);
    assert!(state.get(b"m").is_nil());
    // The next script runs again.
    state.execute(&mut NoGame, b"m = call {2}");
    assert_eq!((state.last_error(), state.get(b"m").as_scalar()), (None, 2.0));
    // One array inside another, which must be printed and freed.
    let text = run("a = []; for \"_i\" from 1 to 50000 do {a = [a]}; a").0;
    assert_eq!(text.len(), 100_002);
    let brackets = [&*"(".repeat(100_000), "1"].concat();
    assert_eq!(run(&brackets).1, Some(Error::ClosingBracket));
    assert_eq!(run(&["1 + ("; 300].concat()).1, Some(Error::LineTooLong));
}

#[test]
fn sizes_have_limits() {
    assert!(run("a = []; a resize 1e38").1.is_some());
    assert!(run("a = []; a set [2e9, 1]").1.is_some());
    // Doubles its size a hundred times.
    run("a = \"text\"; for \"_i\" from 1 to 100 do {a = a + a}");
    let long = Value::string(vec![b'a'; MAX_LENGTH]);
    let mut state = evaluator();
    state.set(b"a", long, false);
    state.run(&mut NoGame, b"b = a + a");
    assert!(state.last_error().is_some());
}

#[test]
fn variables() {
    let mut state = evaluator();
    state.set(b"Score", 5.0.into(), false);
    assert_eq!(state.get(b"sCORE").as_scalar(), 5.0);
    assert_eq!(state.globals().get(b"score").unwrap().name, b"score"[..].into());
    state.delete(b"score");
    assert!(state.get(b"score").is_nil());

    // Scripts cannot change this one.
    state.set(b"fixed", 1.0.into(), true);
    assert!(state.is_read_only(b"fixed"));
    state.run(&mut NoGame, b"fixed = 2");
    assert_eq!(state.last_error(), Some(Error::BadVariable));
    assert_eq!(state.get(b"fixed").as_scalar(), 1.0);

    // Names with `_` need local variables.
    assert!(!state.has_locals());
    state.run(&mut NoGame, b"_a = 1");
    assert_eq!(state.last_error(), Some(Error::Namespace));

    assert!(is_variable_name(b"valid_Name1"));
    assert!(!is_variable_name(b"1a") && !is_variable_name(b"") && !is_variable_name(b"a b"));
}

/// `saveGame` in a script has to save the local variables of that script.
#[test]
fn commands_can_see_the_variables_of_running_scripts() {
    let mut state = evaluator();
    assert_eq!(state.running_vars().count(), 0);
    let mut outer = VarSpace::new();
    outer.insert(Variable::new("_n", 1.0.into(), false));
    let mut inner = VarSpace::new();
    inner.insert(Variable::new("_n", 5.0.into(), false));
    let values = state.with_vars(&mut outer, |state| {
        state.set(b"_n", 2.0.into(), false);
        state.nested(|state| {
            state.set_local(b"_block", 3.0.into(), false);
            state.with_vars(&mut inner, |state| {
                let n = |vars: &VarSpace| (vars.len(), vars.get(b"_n").unwrap().value.as_scalar());
                state.running_vars().map(n).collect::<Vec<_>>()
            })
        })
    });
    assert_eq!(values, [(1, 2.0), (1, 5.0)]);
}

#[test]
fn type_errors_can_name_the_command() {
    let mut state = evaluator();
    state.type_error(Type::STRING, Type::SCALAR);
    let text = state.last_error_text(&NoGame);
    state.type_error_in(b"remoteExec", Type::STRING, Type::SCALAR);
    assert_eq!(state.last_error_text(&NoGame), [b"remoteExec: ", &text[..]].concat());
}

#[test]
fn scopes() {
    let mut state = evaluator();
    let mut vars = VarSpace::new();
    vars.insert(Variable::new("_a", 1.0.into(), false));
    state.with_vars(&mut vars, |state| {
        state.nested(|state| {
            assert_eq!(state.get(b"_a").as_scalar(), 1.0);
            state.set(b"_a", 2.0.into(), false); // outside
            state.set_local(b"_b", 3.0.into(), false); // inside
            state.declare_local(b"_a");
            state.set(b"_a", 4.0.into(), false); // now inside too
            assert_eq!(state.get(b"_a").as_scalar(), 4.0);
        });
        assert!(state.get(b"_b").is_nil());
        let mut other = VarSpace::new();
        state.with_vars(&mut other, |state| assert!(state.get(b"_a").is_nil()));
    });
    assert_eq!(vars.get(b"_a").unwrap().value.as_scalar(), 2.0);
    assert_eq!(vars.len(), 1);
}

#[test]
fn values() {
    let array = Value::array([1.0.into(), Value::string("a"), true.into()]);
    assert_eq!(array.game_type(), Type::ARRAY);
    assert_eq!(array.to_text(&NoGame), b"[1,\"a\",true]");
    assert_eq!(array.to_debug_text(&NoGame), b"array [1,\"a\",true]");
    let copy = array.duplicate();
    array.as_array().set(0, 2.0.into());
    assert_eq!(copy.as_array().get(0).unwrap().as_scalar(), 1.0);
    // Two arrays are never equal, nor is nil.
    assert!(!array.is_equal(&array, &NoGame));
    assert!(!Value::Null.is_equal(&Value::Null, &NoGame));
    assert!(Value::from(2.0).is_equal(&2.0.into(), &NoGame));
    // The wrong type gives an empty value.
    assert_eq!((array.as_scalar(), array.as_bool(), array.as_text().len()), (0.0, false, 0));
    assert!(Value::from(1.0).as_array().is_empty());
    assert_eq!(Value::from(true).as_scalar(), 1.0);
}
