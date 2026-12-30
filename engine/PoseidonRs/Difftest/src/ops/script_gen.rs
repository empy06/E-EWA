//! Scripts for the ops in `script.rs`.

use crate::mutate::Rng;

fn pick<'a>(rng: &mut Rng, from: &[&'a str]) -> &'a str {
    from[rng.below(from.len())]
}

fn chance(rng: &mut Rng, one_in: usize) -> bool {
    rng.below(one_in) == 0
}

/// Text as a string literal.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

// Operators with fixed operands

const NUMBERS: [&str; 24] = [
    "0",
    "-0",
    "1",
    "2",
    "-1",
    "0.5",
    "1.5",
    "2.5",
    "3",
    "100",
    "0.1",
    "-7.25",
    "90",
    "360",
    "1e-45",
    "1e38",
    "1e10",
    "-3e9",
    "2147483647",
    "16777217",
    "1e39",
    "-1e39",
    "(1e39 - 1e39)",
    "$ff",
];

/// Operands of all types. Those for `do` end after a few rounds.
const OPERANDS: [&str; 33] = [
    "0",
    "1",
    "-1",
    "2.5",
    "1e39",
    "(1e39-1e39)",
    "true",
    "false",
    "\"\"",
    "\"a\"",
    "\"A\"",
    "\"_x\"",
    "\"g1\"",
    "\"_x > 1\"",
    "{true}",
    "{1; [_x, _this]}",
    "[]",
    "[1, 2]",
    "[0, \"a\"]",
    "[\"_x\", 1, true]",
    "[[1], \"a\", \"A\", 2.5, nil, player]",
    "[\"1\", \"2\"]",
    "nil",
    "undefined",
    "(hint \"\")",
    "player",
    "objNull",
    "west",
    "grpNull",
    "(if true)",
    "(while {false})",
    "(for \"_i\")",
    "(for \"_i\" from 1 to 3)",
];

pub fn operator_lines(name: &str) -> String {
    // Large arrays need too much memory.
    let large = ["1e10", "1e38", "1e39", "2147483647", "16777217"];
    let skip = |right: &str| name == "resize" && large.iter().any(|n| right.starts_with(n));
    let mut lines = String::new();
    let mut add = |left: &str, right: &str| {
        if !skip(right) {
            lines.push_str(&format!("{left} {name} {right}\n"));
        }
    };
    for left in OPERANDS.iter().chain(&["(for \"_i\" from 1)", "(for \"i\" from 1 to 2 step 1)"]) {
        for right in OPERANDS {
            add(left, right);
        }
    }
    for left in NUMBERS {
        for right in NUMBERS {
            add(left, right);
        }
        add("_a = [1, 2, 3]; _a", &format!("{left}; _a"));
    }
    lines
}

pub fn function_lines(name: &str) -> String {
    let operands = OPERANDS.iter().chain(&NUMBERS);
    operands.map(|operand| format!("{name} {operand}\n")).collect()
}

/// Names of commands that take text as code or have an effect on later lines.
const RISKY: [&str; 2] = ["resize", "set"];

pub fn lines(rng: &mut Rng, operators: &[&str], functions: &[&str], nulars: &[&str]) -> String {
    let mut lines = String::new();
    for _ in 0..150 {
        let operator = pick(rng, operators);
        let line = if RISKY.contains(&operator) {
            let index = rng.below(30) as i32 - 5;
            let value = expression(rng, Want::Any, 1);
            format!("_a = [1, 2]; _a set [{index}, {value}]; _a resize {}; _a", rng.below(20))
        } else {
            let left = operand(rng, nulars);
            let right = operand(rng, nulars);
            let function = if chance(rng, 3) { pick(rng, functions) } else { "" };
            format!("{function} ({left}) {operator} {right}")
        };
        lines.push_str(&line);
        lines.push('\n');
    }
    lines
}

fn operand(rng: &mut Rng, nulars: &[&str]) -> String {
    match rng.below(8) {
        0..=2 => number(rng),
        3 | 4 => pick(rng, &OPERANDS).to_owned(),
        5 => pick(rng, nulars).to_owned(),
        _ => expression(rng, Want::Any, 1),
    }
}

/// Any float, also those that are hard to round or print.
fn number(rng: &mut Rng) -> String {
    match rng.below(12) {
        0..=3 => rng.below(12).to_string(),
        4 => pick(rng, &NUMBERS).to_owned(),
        5 => format!("{:.*}", rng.below(5), rng.below(100_000) as f32 / 997.0),
        6 => format!("0x{:x}", rng.next() as u32 >> rng.below(32)),
        7 => format!("${:X}", rng.next() >> rng.below(64)),
        8 => format!("{}.5", rng.below(5000)),
        9 => format!("{}e{}", rng.below(1000), rng.below(60) as i32 - 30),
        10 => format!("0X{:x}.{:X}p{}", rng.below(99), rng.below(4096), rng.below(40) as i32 - 20),
        _ => {
            let value = f32::from_bits(rng.next() as u32);
            if value.is_finite() {
                format!("{value:e}")
            } else {
                "7".to_owned()
            }
        }
    }
}

// Programs

#[derive(Clone, Copy, PartialEq)]
enum Want {
    Number,
    Bool,
    Text,
    Array,
    Unit,
    Any,
}

/// Variables by the type they normally have. [`program`] sets them first.
fn variable(rng: &mut Rng, want: Want) -> &'static str {
    match want {
        Want::Number => pick(rng, &["n1", "n2", "_n1", "_n2", "N1", "_N2"]),
        Want::Bool => pick(rng, &["b1", "_b1"]),
        Want::Text => pick(rng, &["t1", "_t1", "_T1"]),
        Want::Array => pick(rng, &["l1", "l2", "_l1", "_l2"]),
        Want::Unit => pick(rng, &["u1", "_u1", "player"]),
        Want::Any => {
            pick(rng, &["_x", "_this", "_y", "undefined", "nil", "this", "n1", "l1", "t1"])
        }
    }
}

/// A block of code, as either kind of string.
fn code(rng: &mut Rng, body: &str) -> String {
    let balanced = body.matches('"').count() % 2 == 0;
    if balanced && !chance(rng, 4) {
        format!("{{{body}}}")
    } else {
        quoted(body)
    }
}

fn wrap(rng: &mut Rng, text: String) -> String {
    match rng.below(5) {
        0 => text,
        1 => format!("( {text} )"),
        _ => format!("({text})"),
    }
}

fn expression(rng: &mut Rng, want: Want, depth: usize) -> String {
    const WANTS: [Want; 5] = [Want::Number, Want::Bool, Want::Text, Want::Array, Want::Unit];
    let want = if want == Want::Any || chance(rng, 60) { WANTS[rng.below(5)] } else { want };
    if depth == 0 || chance(rng, 5) {
        return leaf(rng, want);
    }
    let depth = depth - 1;
    let e = |rng: &mut Rng, want| {
        let text = expression(rng, want, depth);
        wrap(rng, text)
    };
    // Constructs that can have any type.
    match rng.below(25) {
        0 => {
            let (a, b, c) = (e(rng, Want::Bool), e(rng, want), e(rng, want));
            return format!("if {a} then {} else {}", code(rng, &b), code(rng, &c));
        }
        1 => {
            let (a, b) = (e(rng, Want::Any), e(rng, want));
            let body = if chance(rng, 3) { format!("private \"_n1\"; {b}") } else { b };
            return format!("{a} call {}", code(rng, &body));
        }
        2 => {
            let (a, b, c) = (e(rng, want), e(rng, want), e(rng, Want::Bool));
            return format!("[{a}, {b}] select {c}");
        }
        3 => {
            let inner = e(rng, want);
            let run = pick(rng, &["call", "tEvaluate", "tRun", "parseSimpleArray"]);
            return format!("{run} {}", code(rng, &inner));
        }
        4 if want != Want::Unit => {
            let (a, b) = (e(rng, want), e(rng, want));
            let exit = format!("if {} exitWith {}", e(rng, Want::Bool), code(rng, &a));
            return format!("call {}", code(rng, &format!("{exit}; {b}")));
        }
        5 if want == Want::Array => {
            return format!("[{}, {}] select {}", e(rng, want), e(rng, want), rng.below(2));
        }
        _ => {}
    }
    match want {
        Want::Number => match rng.below(16) {
            0..=6 => {
                let operator = pick(
                    rng,
                    &["+", "-", "*", "/", "+", "-", "*", "%", "mod", "^", "atan2", "MOD"],
                );
                format!("{} {operator} {}", e(rng, want), e(rng, want))
            }
            7 | 8 => {
                let function = pick(
                    rng,
                    &[
                        "-", "+", "sin", "cos", "tg", "tan", "asin", "acos", "atg", "atan", "deg",
                        "rad", "log", "ln", "exp", "sqrt", "abs", "random", "Sin", "- -", "count",
                    ],
                );
                format!("{function} {}", e(rng, want))
            }
            9 => format!("count {}", e(rng, Want::Array)),
            10 => {
                let condition =
                    pick(rng, &["{true}", "{_x > 2}", "\"_x in [1, 2]\"", "{_x == _x}"]);
                format!("{condition} count {}", e(rng, Want::Array))
            }
            11 => format!("{} find {}", e(rng, Want::Array), e(rng, Want::Any)),
            12 => format!("{} select {}", e(rng, Want::Array), rng.below(4)),
            13 => format!("{} {}", pick(rng, &["damage", "getDir", "fuel"]), e(rng, Want::Unit)),
            14 => format!("{} distance {}", e(rng, Want::Unit), e(rng, Want::Unit)),
            _ => format!("tErrorPos {}", e(rng, Want::Any)),
        },
        Want::Bool => match rng.below(10) {
            0..=2 => {
                let operator = pick(rng, &["==", "!=", "<", ">", "<=", ">="]);
                format!("{} {operator} {}", e(rng, Want::Number), e(rng, Want::Number))
            }
            3 => {
                let operator = pick(rng, &["==", "!="]);
                format!("{} {operator} {}", e(rng, Want::Text), e(rng, Want::Text))
            }
            4 | 5 => {
                let operator = pick(rng, &["&&", "||", "and", "or", "And"]);
                format!("{} {operator} {}", e(rng, want), e(rng, want))
            }
            6 => format!("{} {}", pick(rng, &["!", "not", "! !"]), e(rng, want)),
            7 | 8 => format!("{} in {}", e(rng, Want::Any), e(rng, Want::Array)),
            _ => {
                let inner = expression(rng, Want::Any, depth);
                format!("{} {}", pick(rng, &["tCheck", "tBool"]), quoted(&inner))
            }
        },
        Want::Text => match rng.below(6) {
            0 | 1 => format!("{} + {}", e(rng, want), e(rng, want)),
            2 | 3 => format!("str {}", e(rng, Want::Any)),
            4 => {
                let (a, b) = (e(rng, Want::Any), e(rng, Want::Any));
                format!("format [\"%1 %2%% %3\", {a}, {b}]")
            }
            _ => format!("toString toArray {}", e(rng, want)),
        },
        Want::Array => match rng.below(10) {
            0..=3 => {
                let items: Vec<String> = (0..rng.below(4)).map(|_| e(rng, Want::Any)).collect();
                format!("[{}]", items.join(pick(rng, &[",", ", ", " , "])))
            }
            4 | 5 => {
                let operator = pick(rng, &["+", "-"]);
                format!("{} {operator} {}", e(rng, want), e(rng, want))
            }
            6 => format!("+{}", e(rng, want)),
            7 => format!("tFreeze {}", e(rng, want)),
            8 => format!("getPos {}", e(rng, Want::Unit)),
            _ => format!("toArray {}", e(rng, Want::Text)),
        },
        Want::Unit => match rng.below(4) {
            0 => format!("createVehicle [\"Tank\", {}]", e(rng, Want::Array)),
            1 => format!("nearestObject [{}, \"Tank\"]", e(rng, Want::Array)),
            2 => format!("leader group {}", e(rng, want)),
            _ => format!("vehicle {}", e(rng, want)),
        },
        Want::Any => leaf(rng, want),
    }
}

fn leaf(rng: &mut Rng, want: Want) -> String {
    if chance(rng, 3) {
        return variable(rng, want).to_owned();
    }
    match want {
        Want::Number => number(rng),
        Want::Bool => pick(rng, &["true", "false", "True"]).to_owned(),
        Want::Text => {
            pick(rng, &["\"\"", "\"a\"", "\"A\"", "\"say \"\"x\"\"\"", "{a; {b} \"}\"}"]).to_owned()
        }
        Want::Array => pick(rng, &["[]", "[1,2]", "[\"a\", 1]", "[[1],[2]]"]).to_owned(),
        Want::Unit => pick(rng, &["player", "objNull", "u1"]).to_owned(),
        Want::Any => pick(rng, &["nil", "west", "time", "pi"]).to_owned(),
    }
}

fn assignment(rng: &mut Rng, looping: bool) -> String {
    const WANTS: [Want; 5] = [Want::Number, Want::Bool, Want::Text, Want::Array, Want::Unit];
    let want = WANTS[rng.below(5)];
    let name = variable(rng, want);
    let value = if looping && matches!(want, Want::Text | Want::Array) {
        // Must not double in size each time.
        leaf(rng, want)
    } else {
        expression(rng, want, 2)
    };
    let private = if name.starts_with('_') && chance(rng, 4) { "private " } else { "" };
    format!("{private}{name}{}{value}", pick(rng, &[" = ", "=", " =", "\t=\n"]))
}

fn block(rng: &mut Rng, depth: usize, looping: bool) -> String {
    let count = rng.below(4) + 1;
    statements(rng, count, depth, looping)
}

fn statements(rng: &mut Rng, count: usize, depth: usize, looping: bool) -> String {
    let mut text = String::new();
    for _ in 0..count {
        text.push_str(&statement(rng, depth, looping));
        text.push_str(match rng.below(60) {
            0 => "",
            1 => ",",
            2 => ";;",
            3 => " ; ; ",
            4..=30 => "; ",
            _ => ";\n",
        });
    }
    if chance(rng, 3) {
        text.push_str(&expression(rng, Want::Any, 2));
    }
    text
}

fn statement(rng: &mut Rng, depth: usize, looping: bool) -> String {
    let kind = if depth == 0 { rng.below(14) } else { rng.below(24) };
    match kind {
        0..=4 => assignment(rng, looping),
        5 | 6 => {
            let value = if looping { leaf(rng, Want::Any) } else { expression(rng, Want::Any, 2) };
            let index = rng.below(7) as i32 - 1;
            format!("{} set [{index}, {value}]", variable(rng, Want::Array))
        }
        7 => format!("{} resize {}", variable(rng, Want::Array), rng.below(6)),
        8 => format!("{} {}", pick(rng, &["hint", "textLog"]), expression(rng, Want::Text, 2)),
        9 => {
            let names = ["\"_n1\"", "\"_y\"", "[\"_l1\", \"_t1\"]", "\"n1\"", "[\"_n1\", 1]", "[]"];
            format!("private {}", pick(rng, &names))
        }
        10 => {
            let setters =
                ["tSet", "tSetFixed", "tSetAsLocal", "tSetLocal", "tSetLocalAs", "tClear"];
            let name = pick(rng, &["n1", "_n1", "N2", "_Y", "_l1", "this", "pi", "count"]);
            format!("\"{name}\" {} {}", pick(rng, &setters), leaf(rng, Want::Any))
        }
        11 => {
            let command = pick(rng, &["tDelete", "tDeclare", "tGet", "tIsReadOnly", "tIsName"]);
            let name = pick(rng, &["n1", "_n1", "N2", "_y", "t1", "pi", ""]);
            format!("{command} \"{name}\"")
        }
        12 => match rng.below(6) {
            0 => format!("tError {}", rng.below(19)),
            1 => format!("tSize {}", expression(rng, Want::Array, 1)),
            2 => format!("tType {}", expression(rng, Want::Any, 1)),
            3 => format!("{} setDammage {}", variable(rng, Want::Unit), number(rng)),
            4 => format!("u1 setPos {}", expression(rng, Want::Array, 1)),
            // Hides a command.
            _ => format!("{} = 1", pick(rng, &["sin", "count", "in", "pi", "select", "true"])),
        },
        13 => expression(rng, Want::Any, 3),
        14..=16 => {
            let condition = expression(rng, Want::Bool, 2);
            let (a, b) = (block(rng, depth - 1, looping), block(rng, depth - 1, looping));
            let or =
                if chance(rng, 2) { format!(" else {}", code(rng, &b)) } else { String::new() };
            format!("if ({condition}) then {}{or}", code(rng, &a))
        }
        17 => {
            let condition = expression(rng, Want::Bool, 1);
            let value = expression(rng, Want::Any, 1);
            format!("if ({condition}) exitWith {}", code(rng, &value))
        }
        18 | 19 => {
            let array = expression(rng, Want::Array, 2);
            let body = block(rng, depth - 1, true);
            format!("{} forEach ({array})", code(rng, &body))
        }
        20 => {
            let name = pick(rng, &["_i", "_n1", "_I", "i"]);
            let step = pick(rng, &["", "", " step 0.5", " step -1", " step 0", " step 3"]);
            let body = block(rng, depth - 1, true);
            let end = rng.below(6);
            format!("for \"{name}\" from {} to {end}{step} do {}", rng.below(4), code(rng, &body))
        }
        21 if !looping => {
            let body = block(rng, 0, true);
            let limit = rng.below(8);
            let body = code(rng, &format!("{body}; n1 = n1 + 1"));
            format!("n1 = 0; while {{n1 < {limit}}} do {body}")
        }
        22 => format!("tExecute {}", quoted(&block(rng, depth - 1, looping))),
        _ => {
            let body = block(rng, depth - 1, looping);
            format!("call {}", code(rng, &body))
        }
    }
}

pub fn program(rng: &mut Rng) -> String {
    let mut text = String::from(
        "n1 = 1; n2 = 2.5; b1 = true; t1 = \"T\"; l1 = [1, \"b\"]; l2 = [l1, 3]; u1 = createUnit \
         [\"Tank\", [1, 2, 3], createGroup west]; _n1 = 3; _n2 = -4; _b1 = false; _t1 = \"t\"; \
         _l1 = l1; _l2 = [_l1, l2]; _u1 = player;\n",
    );
    if chance(rng, 8) {
        text.clear();
    }
    let count = rng.below(8) + 1;
    text.push_str(&statements(rng, count, 2, false));
    if chance(rng, 6) {
        let at = rng.below(text.len());
        let noise = pick(rng, &["(", ")", "[", "]", "{", "}", "\"", ";", ",", "=", "@", "1", " "]);
        text.insert_str(at, noise);
    }
    text
}

// Large scripts

pub fn hostile_seeds() -> Vec<Vec<u8>> {
    let sizes: [&[u16]; 15] = [
        &[10, 255, 256, 257, 30000],
        &[10, 255, 256, 257],
        &[10, 255, 256, 257],
        &[10, 126, 127, 128, 129, 255],
        &[60, 61, 62, 63, 64, 1000],
        &[1, 100, 500, 3000],
        &[255, 256, 1023, 1024, 5000],
        &[9999, 10000, 10001],
        &[1, 10000, 10001],
        &[1, 10, 1000, 20000],
        &[1, 300, 1000, 5000],
        &[1, 100, 3000],
        &[1, 60, 5000],
        &[1, 1000],
        &[1, 5000, 16777, 16778, 65535],
    ];
    let inputs = sizes.iter().zip(0u8..).flat_map(|(sizes, kind)| {
        sizes.iter().map(move |size| [&[kind][..], &size.to_le_bytes()].concat())
    });
    inputs.collect()
}

pub fn hostile(data: &[u8]) -> String {
    let byte = |i: usize| usize::from(data.get(i).copied().unwrap_or(0));
    let size = byte(1) | byte(2) << 8;
    let repeat = |text: &str| text.repeat(size);
    match byte(0) % 15 {
        // Entries on the stack: up to 256.
        0 => format!("{}1{}", repeat("[1,"), repeat("]")),
        1 => format!("{}1", repeat("-")),
        2 => format!("[{}1]", repeat("1,")),
        3 => format!("{}1{}", repeat("1+("), repeat(")")),
        // Contexts: up to 63 with that of the script.
        4 => {
            let size = size.min(1000);
            format!("n = 0; f = {{n = n + 1; call ([{{n}}, f] select (n < {size}))}}; call f")
        }
        // Evaluations in the same context. C++ gets to about 950.
        5 => {
            let size = size.min(3000);
            format!("n = 0; f = {{n = n + 1; if (n >= {size}) exitWith {{n}}; tRun f}}; tRun f")
        }
        // Long names.
        6 => {
            let name = repeat("a");
            format!("{name} = 1; {name}b = 2; _{name}c = 3; [{name}, _{name}]; 1 {name} 2")
        }
        // Rounds of loops.
        7 => format!("n = 0; while {{n < {size}}} do {{n = n + 1}}; m = n"),
        8 => format!("n = 0; for \"_i\" from 1 to {} do {{n = n + 1}}; m = n", size * 10),
        // Arrays in arrays: printing and freeing them.
        9 => {
            let size = size.min(25_000);
            format!(
                "a = []; for \"_i\" from 1 to {size} do {{a = [a]}}; b = str a; count toArray b"
            )
        }
        // The hash table of the variables, and arrays that grow.
        10 => {
            let size = size.min(5000);
            let add: String = (0..size).map(|i| format!("v{i} = {i};")).collect();
            let remove: String = (0..size).step_by(3).map(|i| format!("v{i} = nil;")).collect();
            format!("{add}{remove} a = []; for \"_i\" from 1 to {size} do {{a set [_i, _i]}}")
        }
        11 => format!("a = \"\"; {} count toArray a", "a = a + \"abc\";".repeat(size.min(4000))),
        // The same array many times inside another one.
        12 => format!("a = [1]; {} a set [0, 5]; c = [a, a]", repeat("c = [a, c];")),
        // A float that no longer changes, and a recursive array.
        13 => format!(
            "n = 0; for \"_i\" from 16777216 to 16777220 do {{n = n + 1}}; a = [1]; b = [a]; \
             a set [{}, b]; a set [0, a]; a",
            size.min(1000)
        ),
        // Up to 65 million items.
        _ => format!("a = []; a resize {}; n = count a; a = 0; n", size * 1000),
    }
}

// Damaged by the harness

pub const TEXTS: &[&str] = &[
    "",
    " ",
    ";",
    ";;1",
    "1;2",
    "1,2",
    "5 = 3",
    "= 5",
    "a == 5",
    "a = = 5",
    "private = 5",
    "private _a = 5; _a",
    "private _a; _a",
    "private x = 5",
    "private_a = 5; private_a",
    "PRIVATE _a = 5",
    "private \"_a\"; _a = 1; private [\"_a\", \"_B\"]; _b = [_a]; _b",
    "this = 1; THIS",
    "this = nil; this",
    "a = 1; a = nil; a; b = a; b",
    "_a = 1; _a = nil; _a; call {_a = 2; call {_a = nil}; _a}",
    "((1 + 2) * (3 - 4)) / 5 ^ 2 ^ 3 mod 7 atan2 -1",
    "1 + 2 * 3 == 7 && !false || true and not true or 1 >= 2",
    "[1, [2, [3]], \"a\"] + [4] - [1, 4]",
    "[1,2,3",
    "[1,2",
    "[1;2]",
    "[1,,2]",
    "[1,2,]",
    "[)",
    "(1,2)",
    "(1]",
    "[(1,2])",
    "((-[1,2)),3]",
    "((1+[2,3)),4]",
    "[((1,2)),3]",
    "1 (2)",
    "1 2",
    "(1",
    "1)",
    "1]",
    "[1]]",
    "1 +",
    "+",
    "1 + * 2",
    "- - - 1",
    "!!true",
    "1 & 2",
    "1 foo 2",
    "foo bar",
    "1 sin 2",
    "sin",
    "sin sin 1",
    "\"open",
    "\"a\"\"b\" + \"c",
    "{open",
    "{a \"}\" {b} c}",
    "{a \" b}",
    "}",
    "0x10 + 0xFFffFFff + $8000 + $ + 1",
    "0x",
    "0xg",
    "$",
    "0X10 + 0X1.8p3",
    ".5 + 5. + 1e3 + 1e+3 + 1.5e-3 + 1e",
    "1.2.3",
    ".",
    "1e39 - 1e39 + 0x7fffffff",
    "if true then {1} else {2}",
    "if (1 > 2) then {1} else {2; 3}",
    "if true then {1; 2 3; 4}",
    "if true then [\"1\", 2]",
    "if true then [\"1\"]",
    "if 1 then {1}",
    "if true",
    "a = if true",
    "a = while {true}; a",
    "n = 0; while {n < 5} do {n = n + 1; if (n == 3) exitWith {n * 10}}",
    "n = 0; for \"_i\" from 1 to 9 do {n = n + 1; if (_i == 4) exitWith {_i * 2}}; hint str n",
    "for \"_i\" from 1 to 3 do {while {true} do {if true exitWith {}}; hint str _i}; 5",
    "for \"_i\" from 1 to 3 do {if true then {if true exitWith {}}; hint str _i}",
    "while {true} do {if true exitWith {for \"_i\" from 1 to 3 do {if true exitWith {6}}; 7}}",
    "for \"_i\" from 1 to 3 do {hint str _i; if true exitWith {_i / 0}}; 8",
    "n = 0; f = {n = n + 1; if true then {call f}}; call f; hint str n; n",
    "n = 0; f = {n = n + 1; {call f} forEach [1, 2]}; call f; hint str n; n",
    "n = 0; f = {n = n + 1; {call f; true} count [1, 2]}; call f; hint str n; n",
    "n = 0; f = {n = n + 1; for \"_i\" from 1 to 2 do {call f}}; call f; hint str n; n",
    "n = 0; f = {n = n + 1; while {n < 200} do {call f}}; call f; hint str n; n",
    "n = 0; f = {n = n + 1; if true exitWith {call f}}; call f; hint str n; n",
    "n = 0; while {n < 5} do {n = n + 1; bad bad}",
    "while {1} do {2}",
    "while \"false\" do \"1\"",
    "r = []; for \"_i\" from 1 to 5 step 2 do {r = r + [_i]}; r",
    "for \"i\" from 1 to 2 do {hint \"x\"}; i",
    "for \"_i\" from 5 to 1 step -1 do {_i = _i - 1; hint str _i}",
    "for \"_i\" from 1 to 2 step 0 do {1}",
    "if true exitWith {5}; 6",
    "a = (if true exitWith {5}) + 1; a",
    "tError 17; for \"_i\" from 1 to 3 do {hint \"x\"}",
    "[tError 17, for \"_i\" from 1 to 3 do {hint \"x\"}]",
    "{if (_x > 1) exitWith {_x}; hint str _x} forEach [1,2,3]; 7",
    "{_x > 1} count [1,2,3]",
    "{_x} count [1]",
    "{_x = 1} count [1]",
    "\"_x = _x + 1; hint str _x\" forEach [1,2]",
    "a = [1,2]; {a set [count a, _x]; if (count a > 9) exitWith {}} forEach [a, 1, 2]; a",
    "a = [1,2,3]; {hint str _x; a resize 1} forEach a",
    "a = [1]; b = a; c = +a; b set [1, 5]; [a, b, c]",
    "a = [1]; a set [3, 1]; a set [-1, 1]; a set [true, 1]; a set [1]; a",
    "a = [1]; a set [0, a]; a",
    "a = [1]; a set [1, [[a]]]; a",
    "a = [1,2]; a resize 5; a resize 1.5; a resize -3; a",
    "a = tFreeze [1]; a set [0, 2]; a resize 0; b = +a; b set [0, 2]; [a, b]",
    "[1,2] select 2",
    "[1,2] select 3",
    "[1,2] select -1",
    "[1,2] select true",
    "[1,2] select 0.5",
    "2 in [1,2]; [2] in [[2]]; \"a\" in [\"A\"]; nil in [nil]; player in [player]",
    "[1,\"a\"] find \"a\"",
    "1/0",
    "1 mod 0",
    "0 atan2 0",
    "a = 1/0; hint \"x\"",
    "nil + 1",
    "undefined + 1",
    "undefined + undefined",
    "-undefined",
    "hint undefined; 1",
    "count undefined",
    "true + 1",
    "\"a\" + 1",
    "[1] + 1",
    "1 + hint \"a\"",
    "a = hint \"a\"; a",
    "\"a\" == \"A\"",
    "true == true",
    "west == west",
    "sin = 5; sin",
    "sin = 5; sin 1",
    "a = 1 + {in = 5; 1} count [1]; 1 in [1]",
    "count = 1; 1 + (count [1,2])",
    "pi = 3; pi",
    "[pi, tEvaluate \"pi = 3; 1\", pi]",
    "select = 1; [1] select 0",
    "a = 1 - call {tExecute \"select = 2\"; 5}; [1] select 0",
    "\"+\" tSet 1; 1 + 2",
    "\"-\" tSet 1; -1",
    "1 + tEvaluate \"2 * (3 + 4)\" * 5",
    "[1, tEvaluate \"bad bad\", 3]",
    "1 / 0 + tEvaluate \"1\"",
    "tEvaluate \"1/0\"; 5",
    "(1/0) select tEvaluate \"0\"",
    "-tEvaluate \"1/0\" * 5",
    "tRun \"1; 2 /\"",
    "tExecute \"_a = 1; _b = \"; _a",
    "tCheck \"1 +\"; tCheck \"1 + 1\"; tBool \"1\"",
    "tErrorText (1 + tEvaluate \"1 foo 2\")",
    "[tError 5, tErrorPos 1, tErrorText 1]",
    "tError 5; tErrorPos 1",
    "1 foo 2",
    "tSize [1]",
    "tType west",
    "west + 1",
    "hint 5",
    "hint format [\"%1 %2 %3 %%1 %0 % %01\", 1, [\"a\", \"b\"]]",
    "format [\"%4294967297\", 1]",
    "format [1]; format []",
    "toString [72, 0, 105]; toString [72, 361, -1, 1e10, \"a\"]; toArray \"a\\\"",
    "str [1, \"a\", true, nil, player, west, grpNull, if true, {b}, 1e10, -0.1]",
    "str undefined; str (tGet \"a\"); str tFreeze []",
    "\"_a\" tSetFixed 1; _a = 2; _a",
    "\"a\" tSetFixed 1; a = 2; a",
    "\"a\" tSetFixed nil; a = 2; a",
    "\"_a\" tSetLocal 1; call {\"_a\" tSetLocal 2; \"_A\" tSetAsLocal 3; _a}; _a",
    "\"a\" tSetLocal 1; \"a\" tSetLocalAs 2; \"A\" tSetAsLocal 3; a",
    "a = 1; \"a\" tSetLocalAs 2; [a, tGet \"a\"]; tDelete \"a\"; a",
    "tDelete \"A\"; tDelete \"_a\"; tDelete \"this\"; this",
    "tDeclare \"a\"; tDeclare \"_B\"; [a, _b]",
    "tIsReadOnly \"this\"; tIsName \"a1_\"; tIsName \"1a\"; tIsName \"\"",
    "\"a\" tClear 1; \"_x\" tClear 1",
    "{\"_x\" tClear 1; _x} forEach [1]",
    "call {}; call {1}; call {_y = 1; _y}; _y",
    "5 call {_this + 1}; [1,2] call {_this set [0, 5]; _this}",
    "nil call {_this}",
    "comment \"x\"; comment 5",
    "comment \"x\", 5",
    "parseSimpleArray \"[1,[2,\"\"a\"\"]]\"; parseSimpleArray \"\"; parseSimpleArray \"[1\"",
    "random 5; random -1; random random 1",
    "sqrt -1; ln 0; log -1; asin 2; 0 ^ 0; -8 ^ 0.5; exp 100; tan 90",
    "player setDammage 0.5; [damage player, alive player]; player allowDammage false; \
     player setDamage 1; [damage player, alive player]; player allowDammage true; \
     player setDamage 1e39 - 1e39; alive player",
    "g = createGroup east; u = createUnit [\"A\", [1,2,3], g]; v = createUnit [\"B\", [4], g]; \
     [units g, leader g, group u, side u, side player, group player]",
    "g = createGroup east; h = createGroup west; u = createUnit [\"A\", [], g]; u join h; \
     [units g, leader g, units h, group u]; u join grpNull; group u; leader h; objNull join g",
    "u = createVehicle [\"Car\", [3,4]]; v = createVehicle [\"Car\", [0,0,\"a\"]]; \
     [u distance v, nearestObject [[3,3], \"Car\"], nearestObject [[0], \"car\"], \
     countType [\"Car\", [u, v, player, 1]], typeOf u, name player, getPos v, isNull v]",
    "u = createVehicle [\"Car\"]; isNull u; isNull grpNull; isNull west; deleteVehicle u; isNull u",
    "player setVariable [\"v\", [1]]; a = player getVariable \"v\"; a set [0, 2]; \
     [player getVariable \"v\", player getVariable \"V\", player addAction [], player addAction []]",
    "player setPos [1,2]; getPos player; player setPos [1,\"a\",3,4]; getPos player; \
     player setDir 5; getDir player; player animationPhase \"a\"; fuel player; time",
    "createCenter west; vehicle player; exitWith 5; exit; 1 exec \"missing.sqs\"; isServer",
    "hint \"a\"; hintC \"b\"; logInfo \"c\"; debugLog [1]; 1 globalChat \"d\"; player sideChat 5",
    "a_b1 = 1; _1 = 2; 1a = 3",
    "a\x0b=\x0c1\r\n;\ta",
    "\u{e4} = 1",
    "\"\u{e4}\u{0}b\"",
];

pub const SQS_TEXTS: &[&str] = &[
    "",
    "; comment\n\n  ; another\n#start\nhint \"hello\"\nexit\nhint \"no\"\n#end",
    "goto \"skip\"\nhint \"no\"\n#skip\nhint \"after\"\nexit\n",
    "_x = 10\n? _x > 5 : hint \"big\"\n?_x < 5: hint \"small\"\n? true hint \"no colon\"\n?:hint \"empty\"\nexit",
    "_i = 0\n#loop\n_i = _i + 1\n? _i >= 3 : goto \"done\"\ngoto \"loop\"\n#done\nhint format [\"count: %1\", _i]\nexit\n",
    "~5\nhint str __waituntil\n&10\n@true\n@1\n@bad bad\n&bad bad\n~bad\nhint \"end\"",
    "hint str _this\n_this = 5\na = _this\nb = _time",
    "GOTO  LOOP \nhint \"no\"\n# Loop \r\nhint \"yes\"\r\nEXIT\r\nhint \"no\"",
    "goto \"missing\"\nhint \"no\"",
    "goto\n#\nhint \"empty label\"\ngoto \"\"",
    "gotox = 1\ngoto\tx\n#x\nhint \"a\"; hint \"b\"",
    "#a\nn = 1\ngoto \"a\"",
    "bad bad\nhint \"no\"",
    "if true exitWith {1}\nhint \"no\"",
    "? bad bad : hint \"no\"\n? 1 : hint \"no\"\n? true; bad : hint \"yes\"\n? \"a:b\" == \"a\" : hint \"x\"\nhint \"end\"",
    "a = 5; b = 6\n_c = a + b; hint str _c\n[1,2] exec \"missing.sqs\"\n{hint str _x} forEach [1,2]",
    "hint \"\x0bspace\x0c\"\n\x0b\x0chint \"x\"\x0b",
    "#same\nhint \"1\"\n?n == 1: exit\nn = 1\ngoto \"same\"\n#SAME\nhint \"2\"",
    "@n > 5\n~random 5\nhint str (random 1)\n? n == 1 : exit\nn = 1",
];

pub const TOOL_TEXTS: &[&str] = &[
    "",
    "1 + 1",
    "hint \"a\"; 5",
    "nil",
    "\"a\"\"b\"",
    "1 + ",
    "[1,2,3] foo",
    "exitWith 5",
    "_this",
    "hint str _this",
    "a = 5",
    "Text\n```sqf\n1 + 1\n```\n```sqf\n1 +\n```\n```sqs\nhint \"a\"\nexit\n```\n```sqs\nbad bad\n```\n```sqf\n```\n",
    "```sqf x\nplayer addWeapon \"a\"\n```\n```sqfoo\nhint \"\u{e4}\"\n``\n````\n ```sqf\n1\n```\n```sqs\nopen",
    "```sqf\r\na = 5\r\n```\r\n```sqf\r\nhint str a\r\n```\r\n",
    "{\"name\": \"hint\", \"examples\": [\"hint \\\"a\\\"\", \"1 +\", \"[1, 2]\", \"cutText [\\\"a\\\"]\"]}",
    "{\"examples\": [[\"1\"], {\"a\": [\"2 +\"]}, \"3\\n4\"], \"name\": \"\"}",
    "{\"name\": \"open, \"examples\" [\"1\", \"2]\"",
    "\"examples\" x [\"a\\\\\", \"]\", \"b\"] \"name\" \"c\"",
    "\"name\" : \"open",
];

pub const SAVE_TEXTS: &[&str] = &[
    "",
    "a = 1; b = \"x\"\"y\"; c = true; d = [1, [\"a\", []], nil, player, west]; e = {code}; f = -1e10",
    "a = if true; b = while {x}; c = for \"_i\"; d = for \"_i\" from 1; e = for \"_i\" from 1 to 5",
    "a = [1]; b = [a, a]; c = [undefined, hint \"\", 1e39, -0]",
    "a = [hint undefined, 1 + undefined, count undefined, hint \"\", str undefined]; b = hint undefined",
    "\"a\" tSetFixed 5; \"b\" tSetFixed nil; \"c\" tSetFixed undefined; \"d\" tSetFixed (hint \"\")",
    "\"\" tSet 1; \"a b\" tSet 2; \"\\\" tSet \"line\\n\"; this2 = tFreeze [1]",
    "a = [[[[[[1]]]], 2.5, 0.1, 16777216]]; b = 0.1; c = 1/3; d = \"1\"; e = \"\"",
];

pub const LOAD_TEXTS: &[&str] = &[
    "",
    "version=13;",
    "class Variables {items=0;};",
    "version=0;\nclass Variables {items=1;};",
    "version=13;\nclass Variables {items=2;\n\
     class Item0 {name=\"a\";class data {type=1;value=2.5;};readOnly=0;};\n\
     class Item1 {name=\"this\";class data {type=4;value=1;};readOnly=1;};};",
    "version=13;\nclass Variables {items=6;\n\
     class Item0 {name=\"n\";class data {nil=1;type=-520093713;};readOnly=0;};\n\
     class Item1 {name=\"s\";class data {type=8;value=\"text\";};readOnly=1;};\n\
     class Item2 {name=\"nothing\";class data {type=16;};readOnly=0;};\n\
     class Item3 {name=\"none\";readOnly=0;};\n\
     class Item4 {name=\"unknown\";class data {type=256;};readOnly=0;};\n\
     class Item5 {name=\"void\";class data {nil=0;type=-520093697;};readOnly=0;};};",
    "version=13;\nclass Variables {items=2;\n\
     class Item0 {name=\"a\";class data {type=2;class value {items=5;\n\
     class Item0 {class data {type=1;value=1;};};\n\
     class Item1 {class data {type=1;};};\n\
     class Item2 {class data {type=8;value=5;};};\n\
     class Item3 {class data {type=2;class value {};};};};};readOnly=0;};\n\
     class Item1 {name=\"b\";class data {type=2;};readOnly=0;};};",
    "version=13;\nclass Variables {items=5;\n\
     class Item0 {name=\"if\";class data {type=16777216;value=1;};readOnly=0;};\n\
     class Item1 {name=\"while\";class data {type=33554432;value=\"x\";};readOnly=0;};\n\
     class Item2 {name=\"for\";class data {type=67108864;value=\"y\";};readOnly=0;};\n\
     class Item3 {name=\"from\";class data {type=134217728;};readOnly=0;};\n\
     class Item4 {name=\"to\";class data {type=268435456;};readOnly=0;};};",
    "version=13;\nclass Variables {items=3;\n\
     class Item0 {name=\"void\";class data {type=-520093713;};readOnly=0;};\n\
     class Item1 {name=\"b\";class data {type=1;value=1;};readOnly=0;};\n\
     class Item2 {name=\"c\";class data {type=1;value=1;};};};",
    "version=13;\nclass Variables {items=2;\n\
     class Item0 {class data {type=1;value=1;};readOnly=0;};\n\
     class Item1 {name=\"b\";class data {type=1;value=1;};readOnly=0;};};",
];
