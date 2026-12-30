//! The script language. The evaluator has a few extra commands here that use its interface the
//! way the game does; `oracle/ops/script.cpp` has the same ones.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use poseidon_formats::paramfile::{Class, ClassMut, ParamFile};
use poseidon_script::mock::{self, MockWorld, GROUP, OBJECT};
use poseidon_script::sqs::SqsScript;
use poseidon_script::tool::Tool;
use poseidon_script::validate::{validate_book, validate_reference, Status, Summary};
use poseidon_script::{
    is_variable_name, to_int, Array, Commands, Error, Evaluator, LoadClass, Priority, SaveClass,
    Type, Value, VarSpace,
};

use super::script_gen as gen;
use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

/// Damaged scripts.
pub const TEXT: Op = Op {
    name: "script_text",
    extension: "sqf",
    seeds: texts,
    prepare: no_setup,
    run: |_, data, out| run_script(out, data),
};

/// Mostly valid scripts, new for each input.
pub const GEN: Op = Op {
    name: "script_gen",
    extension: "seed",
    seeds: || Ok((0..30u8).map(|n| vec![n; 8]).collect()),
    prepare: |input, data| write_script(input, &gen::program(&mut rng_from(data))),
    run: |input, _, out| run_script(out, &read_script(input)),
};

/// Deep, long and endless scripts. An input is a kind and a size.
pub const HOSTILE: Op = Op {
    name: "script_hostile",
    extension: "seed",
    seeds: || Ok(gen::hostile_seeds()),
    prepare: |input, data| write_script(input, &gen::hostile(data)),
    run: hostile,
};

/// Every operator and function with operands of every type.
pub const OPS: Op = Op {
    name: "script_ops",
    extension: "seed",
    seeds: || {
        let operators = commands().operator_names().count() as u8;
        Ok((0..operators + 3).map(|n| vec![n]).collect())
    },
    prepare: |input, data| write_script(input, &expressions(data)?),
    run: evaluate_lines,
};

pub const SQS: Op =
    Op { name: "script_sqs", extension: "sqs", seeds: sqs_texts, prepare: no_setup, run: sqs };

/// What the evaluator tool prints, and its check of the examples in documents.
pub const TOOL: Op = Op {
    name: "script_tool",
    extension: "txt",
    seeds: tool_texts,
    prepare: |input, data| {
        let folder = docs_folder(input);
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("a.md"), data)?;
        fs::write(folder.join("b.json"), data)?;
        Ok(())
    },
    run: tool,
};

/// Save the variables that a script leaves, and load them.
pub const SAVE: Op =
    Op { name: "script_save", extension: "sqf", seeds: save_texts, prepare: no_setup, run: save };

/// Load damaged variables.
pub const LOAD: Op =
    Op { name: "script_load", extension: "cpp", seeds: load_texts, prepare: no_setup, run: load };

fn script_path(input: &Path) -> PathBuf {
    let mut path = input.as_os_str().to_owned();
    path.push(".sqf");
    path.into()
}

fn write_script(input: &Path, text: &str) -> anyhow::Result<()> {
    Ok(fs::write(script_path(input), text)?)
}

fn read_script(input: &Path) -> Vec<u8> {
    fs::read(script_path(input)).expect("written by prepare")
}

fn docs_folder(input: &Path) -> PathBuf {
    let mut path = input.as_os_str().to_owned();
    path.push(".docs");
    path.into()
}

fn rng_from(data: &[u8]) -> Rng {
    Rng::new(data.iter().fold(7u64, |h, &b| h.wrapping_mul(0x100_0193).wrapping_add(b.into())))
}

// The same setup as in script.cpp

/// The comments are the C++ texts of `RegisterTestCommands`.
fn commands() -> Commands<MockWorld> {
    use Priority::Function;
    const ANY: Type = Type::ANY;
    const VOID: Type = Type::VOID;
    const BOOL: Type = Type::BOOL;
    const STRING: Type = Type::STRING;
    const NOTHING: Type = Type::NOTHING;

    let mut commands = mock::commands();
    let c = &mut commands;
    c.add_type(OBJECT, "Object");
    c.add_type(GROUP, "Group");
    c.function(ANY, "tEvaluate", |s, w, a| s.evaluate(w, &a.as_text()), STRING);
    c.function(ANY, "tRun", |s, w, a| s.run(w, &a.as_text()), STRING);
    c.function(BOOL, "tBool", |s, w, a| s.run_bool(w, &a.as_text()).into(), STRING);
    c.function(BOOL, "tCheck", |s, w, a| s.check_evaluate(w, &a.as_text()).into(), STRING);
    c.function(
        NOTHING,
        "tExecute",
        |s, w, a| {
            s.execute(w, &a.as_text());
            Value::Null
        },
        STRING,
    );
    c.function(NOTHING, "tError", |s, _, a| set_error(s, to_int(a.as_scalar())), Type::SCALAR);
    c.function(
        NOTHING,
        "tSize",
        |s, _, a| {
            s.size_error(a.as_array().len(), 3);
            Value::Null
        },
        Type::ARRAY,
    );
    c.function(
        NOTHING,
        "tType",
        |s, _, a| {
            s.type_error(Type::ARRAY | STRING | GROUP, a.game_type());
            Value::Null
        },
        VOID,
    );
    c.function(Type::SCALAR, "tErrorPos", |s, _, _| (s.last_error_pos() as f32).into(), VOID);
    c.function(STRING, "tErrorText", |s, w, _| Value::string(s.last_error_text(w)), VOID);
    c.function(
        Type::ARRAY,
        "tFreeze",
        |_, _, a| {
            a.as_array().set_read_only(true);
            a.clone()
        },
        Type::ARRAY,
    );
    c.function(ANY, "tGet", |s, _, a| s.get(&a.as_text()), STRING);
    c.function(
        NOTHING,
        "tDeclare",
        |s, _, a| {
            s.declare_local(&a.as_text());
            Value::Null
        },
        STRING,
    );
    c.function(
        NOTHING,
        "tDelete",
        |s, _, a| {
            s.delete(&a.as_text());
            Value::Null
        },
        STRING,
    );
    c.function(BOOL, "tIsReadOnly", |s, _, a| s.is_read_only(&a.as_text()).into(), STRING);
    c.function(BOOL, "tIsName", |_, _, a| is_variable_name(&a.as_text()).into(), STRING);
    type Set = poseidon_script::OperatorFn<MockWorld>;
    let setters: [(&str, Set); 6] = [
        ("tSet", |s, _, a, b| {
            s.set(&a.as_text(), b.clone(), false);
            Value::Null
        }),
        ("tSetFixed", |s, _, a, b| {
            s.set(&a.as_text(), b.clone(), true);
            Value::Null
        }),
        ("tSetAsLocal", |s, _, a, b| {
            s.set_as_local(&a.as_text(), b.clone(), false);
            Value::Null
        }),
        ("tSetLocal", |s, _, a, b| {
            s.set_local(&a.as_text(), b.clone(), false);
            Value::Null
        }),
        ("tSetLocalAs", |s, _, a, b| {
            s.set_local_as(&a.as_text(), b.clone(), true);
            Value::Null
        }),
        ("tClear", |s, _, a, _| {
            s.set(&a.as_text(), Value::Null, false);
            Value::Null
        }),
    ];
    for (name, set) in setters {
        c.operator(NOTHING, name, Function, set, STRING, VOID);
    }
    commands
}

fn set_error(state: &mut Evaluator<MockWorld>, code: i32) -> Value {
    use Error::*;
    let errors = [
        Generic,
        Exponent,
        Number,
        Variable,
        BadVariable,
        DivisionByZero,
        Tangent,
        OpeningBracket,
        ClosingBracket,
        EqualsSign,
        Semicolon,
        LineTooLong,
        Namespace,
        Break,
    ];
    if code == 0 {
        state.clear_error();
    } else if let Some(&error) = errors.iter().find(|error| error.code() == code) {
        state.set_error(error);
    }
    Value::Null
}

fn world(sizes: bool) -> MockWorld {
    let mut world = MockWorld::new();
    let mut count = 0i32;
    world.random = Box::new(move || {
        count += 1;
        ((count - 1).wrapping_mul(20011).wrapping_add(7) & 32767) as f32 / 32768.0
    });
    world.error_text = if sizes {
        |error| if error == Error::Dimension { b"size %d, not %d" } else { error_text(error) }
    } else {
        error_text
    };
    world.type_text = |ty| match ty {
        Type::SCALAR => b"Number",
        Type::ARRAY => b"Array",
        Type::BOOL => b"",
        Type::STRING => b"String",
        Type::NOTHING => b"Nothing",
        Type::IF => b"If",
        Type::FOR_TO => b"ForTo",
        Type::VOID => b"Anything",
        _ => b"Other",
    };
    world
}

fn error_text(error: Error) -> &'static [u8] {
    match error {
        Error::Operator => b"operator <%s>",
        Error::Type => b"100%% type %s, not %s",
        Error::Dimension => b"size",
        Error::DivisionByZero => b"zero",
        _ => b"other",
    }
}

// Results

struct ValueDump<'a> {
    out: &'a mut Dump,
    world: &'a MockWorld,
    arrays: Vec<Array>,
    depth: usize,
}

impl<'a> ValueDump<'a> {
    fn new(out: &'a mut Dump, world: &'a MockWorld) -> Self {
        Self { out, world, arrays: Vec::new(), depth: 0 }
    }

    fn text(&mut self, value: &Value) {
        let text = value.to_debug_text(self.world);
        self.out.blob("size", &text);
        self.out.text("text", &text[..text.len().min(300)]);
    }

    fn value(&mut self, value: &Value) {
        self.out.int("type", value.game_type().bits());
        self.out.int("nil", value.is_nil());
        if let Value::Scalar(number) = value {
            self.out.float("number", *number);
        }
        let Value::Array(array) = value else { return self.text(value) };
        if let Some(index) = self.arrays.iter().position(|other| other.is_same(array)) {
            self.out.int("same as", index as i64);
            return;
        }
        self.arrays.push(array.clone());
        self.out.int("items", array.len() as i64);
        self.out.int("fixed", array.is_read_only());
        if self.depth == 0 {
            self.text(value);
        }
        if self.depth < 20 {
            self.depth += 1;
            for item in array.to_vec().iter().take(100) {
                self.value(item);
            }
            self.depth -= 1;
        }
    }

    fn variables(&mut self, variables: &VarSpace) {
        self.out.int("variables", variables.len() as i64);
        for variable in variables.iter() {
            self.out.text("name", &variable.name);
            self.out.int("read only", variable.read_only);
            self.value(&variable.value);
        }
    }
}

fn dump_error(out: &mut Dump, state: &Evaluator<MockWorld>, world: &MockWorld) {
    out.int("error", state.last_error().map_or(0, Error::code));
    out.int("error pos", state.last_error_pos() as i64);
    out.text("error text", &state.last_error_text(world));
}

fn dump_shown(out: &mut Dump, world: &mut MockWorld) {
    out.int("shown", world.shown_errors.len().min(1000) as i64);
    for (place, text) in world.shown_errors.iter().take(20) {
        out.text("place", place);
        out.text("message", text);
    }
    world.shown_errors.clear();
}

fn dump_output(out: &mut Dump, output: &[u8]) {
    out.blob("size", output);
    out.text("output", &output[..output.len().min(1000)]);
}

type Run = fn(&mut Evaluator<MockWorld>, &mut MockWorld, &[u8]) -> Value;

const RUNS: [Run; 9] = [
    |s, w, text| s.run(w, text),
    |s, w, text| s.run_local(w, text),
    |s, w, text| s.evaluate(w, text),
    |s, w, text| {
        s.execute(w, text);
        Value::Null
    },
    |s, w, text| s.run_bool(w, text).into(),
    |s, w, text| s.run_bool_local(w, text).into(),
    |s, w, text| s.check_evaluate(w, text).into(),
    |s, w, text| s.check_run_bool(w, text).into(),
    |s, w, text| s.check_execute(w, text).into(),
];

fn run_script(out: &mut Dump, text: &[u8]) {
    let commands = Arc::new(commands());
    // C++ goes on with the random numbers in the next run.
    let mut random = world(false).random;
    for run in RUNS {
        for locals in [true, false] {
            let mut state = Evaluator::new(Arc::clone(&commands));
            let mut world = world(false);
            world.random = random;
            let mut vars = VarSpace::new();
            let mut run = |state: &mut Evaluator<MockWorld>| {
                let value = run(state, &mut world, text);
                dump_result(out, state, &mut world, &value)
            };
            let arrays = if locals { state.with_vars(&mut vars, run) } else { run(&mut state) };
            let mut dump = ValueDump { arrays, ..ValueDump::new(out, &world) };
            if locals {
                dump.variables(&vars);
            }
            state.globals().with(|vars| dump.variables(vars));
            random = world.random;
        }
    }
}

/// Returns the arrays it found.
fn dump_result(
    out: &mut Dump,
    state: &Evaluator<MockWorld>,
    world: &mut MockWorld,
    value: &Value,
) -> Vec<Array> {
    let mut dump = ValueDump::new(out, world);
    dump.value(value);
    let arrays = dump.arrays;
    dump_error(out, state, world);
    dump_shown(out, world);
    dump_output(out, &world.output);
    arrays
}

fn hostile(input: &Path, _: &[u8], out: &mut Dump) {
    let mut state = Evaluator::new(Arc::new(commands()));
    let mut world = world(false);
    let mut vars = VarSpace::new();
    let arrays = state.with_vars(&mut vars, |state| {
        let value = state.run(&mut world, &read_script(input));
        let mut dump = ValueDump::new(out, &world);
        dump.value(&value);
        let arrays = dump.arrays;
        dump_error(out, state, &world);
        arrays
    });
    let mut dump = ValueDump { arrays, ..ValueDump::new(out, &world) };
    dump.variables(&vars);
    state.globals().with(|vars| dump.variables(vars));
}

fn evaluate_lines(input: &Path, _: &[u8], out: &mut Dump) {
    let mut state = Evaluator::new(Arc::new(commands()));
    let mut world = world(true);
    for line in read_script(input).split_inclusive(|&c| c == b'\n') {
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        state.nested(|state| {
            let value = state.run(&mut world, line);
            ValueDump::new(out, &world).value(&value);
            dump_error(out, state, &world);
            out.int("ok", state.check_evaluate(&mut world, line));
            dump_error(out, state, &world);
        });
    }
    dump_shown(out, &mut world);
    let commands = state.commands();
    let names = commands.nular_names().chain(commands.function_names());
    for name in names.chain(commands.operator_names()) {
        out.text("command", name.as_bytes());
    }
}

/// One byte: an operator with all operands, then all functions, the rest, and the tests. More
/// bytes: random operators and operands.
fn expressions(data: &[u8]) -> anyhow::Result<String> {
    let commands = commands();
    let operators: Vec<_> = commands.operator_names().collect();
    let functions: Vec<_> = commands.function_names().collect();
    let nulars: Vec<_> = commands.nular_names().collect();
    let [kind] = data else {
        return Ok(gen::lines(&mut rng_from(data), &operators, &functions, &nulars));
    };
    let kind = usize::from(*kind);
    if let Some(operator) = operators.get(kind) {
        return Ok(gen::operator_lines(operator));
    }
    Ok(match kind - operators.len().min(kind) {
        0 => functions.iter().map(|function| gen::function_lines(function)).collect(),
        1 => nulars.iter().map(|nular| format!("{nular}\n{nular}{nular}\n")).collect(),
        _ => test_scripts()?.join("\n"),
    })
}

/// All string literals in the C++ tests, which include every script they run.
fn test_scripts() -> anyhow::Result<Vec<String>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/unit");
    let mut literals = Vec::new();
    for folder in ["engine/Evaluator", "apps/Evaluator"] {
        let mut files: Vec<_> = fs::read_dir(root.join(folder))?
            .map(|entry| Ok(entry?.path()))
            .collect::<anyhow::Result<_>>()?;
        files.retain(|path| path.extension().is_some_and(|extension| extension == "cpp"));
        files.sort();
        for file in files {
            let text = fs::read(file)?;
            for line in String::from_utf8_lossy(&text).lines() {
                let mut chars = line.chars();
                while chars.by_ref().any(|c| c == '"') {
                    let mut literal = String::new();
                    while let Some(c) = chars.next().filter(|&c| c != '"') {
                        literal.push(match c {
                            '\\' => match chars.next() {
                                Some('n' | 'r') | None => ' ',
                                Some('t') => '\t',
                                Some(c) => c,
                            },
                            c => c,
                        });
                    }
                    literals.push(literal);
                }
            }
        }
    }
    literals.sort();
    literals.dedup();
    Ok(literals)
}

fn sqs(_: &Path, data: &[u8], out: &mut Dump) {
    let script = SqsScript::parse(data);
    for line in &script.lines {
        out.text("wait", &line.wait_until);
        out.text("suspend", &line.suspend_until);
        out.text("condition", &line.condition);
        out.text("statement", &line.statement);
    }
    for label in &script.labels {
        out.text("label", &label.name);
        out.int("line", label.line as i64);
    }
    let mut state = Evaluator::new(Arc::new(commands()));
    let mut world = world(false);
    for argument in [Value::array([42.0.into(), Value::string("text")]), Value::Null] {
        out.int("result", script.run(&mut state, &mut world, &argument).is_err());
        dump_shown(out, &mut world);
        dump_output(out, &world.output);
        state.globals().with(|vars| ValueDump::new(out, &world).variables(vars));
    }
}

fn dump_summary(out: &mut Dump, summary: &Summary) {
    out.int("passed", summary.passed as i64);
    out.int("failed", summary.failed as i64);
    out.int("skipped", summary.skipped as i64);
    for example in &summary.examples {
        out.text("source", &example.source);
        out.int("index", example.index as i64);
        let status: &[u8] = match example.status {
            Status::Pass => b"pass",
            Status::Fail => b"fail",
            Status::Skip => b"skip",
        };
        out.text("status", status);
        out.text("error", &example.error);
        out.text("code", &example.code);
    }
}

fn tool(input: &Path, data: &[u8], out: &mut Dump) {
    let mut tool = Tool::new();
    tool.world.random = world(false).random;
    for result in [
        tool.run_sqf(data),
        tool.run_sqs(data),
        tool.run_sqf_file(data, &[b"a", b"b c"], false),
        tool.run_sqf_file(data, &[], true),
        tool.run_sqs_file(data, &[]),
        tool.run_sqs_file(data, &[b"a"]),
    ] {
        out.int("exit code", !result.ok);
        out.text("output", &result.output);
        out.text("errors", &result.errors);
    }
    let folder = docs_folder(input);
    for verbose in [true, false] {
        dump_summary(out, &validate_book(&folder, &mut tool, verbose).expect("made by prepare"));
        dump_summary(
            out,
            &validate_reference(&folder, &mut tool, verbose).expect("made by prepare"),
        );
    }
}

// Saved games. `ParamArchive` writes them to a ParamFile.

struct Saver<'a>(ClassMut<'a>);

impl SaveClass for Saver<'_> {
    fn add_int(&mut self, name: &str, value: i32) {
        self.0.add_int(name, value);
    }

    fn add_float(&mut self, name: &str, value: f32) {
        self.0.add_float(name, value);
    }

    fn add_text(&mut self, name: &str, value: &[u8]) {
        self.0.add_text(name, value);
    }

    fn add_class(&mut self, name: &str, fill: &mut dyn FnMut(&mut dyn SaveClass)) {
        if let Some(id) = self.0.add_class(name) {
            fill(&mut Saver(self.0.class_mut(id)));
        }
    }
}

struct Loader<'a>(Class<'a>);

impl LoadClass for Loader<'_> {
    fn int(&self, name: &str) -> Option<i32> {
        Some(self.0.find(name)?.int())
    }

    fn float(&self, name: &str) -> Option<f32> {
        Some(self.0.find(name)?.float())
    }

    fn text(&self, name: &str) -> Option<Vec<u8>> {
        Some(self.0.find(name)?.text().into_owned())
    }

    fn class(&self, name: &str) -> Option<Box<dyn LoadClass + '_>> {
        Some(Box::new(Loader(self.0.class(name)?)))
    }
}

fn save(_: &Path, data: &[u8], out: &mut Dump) {
    let mut state = Evaluator::new(Arc::new(commands()));
    let mut world = world(false);
    state.run(&mut world, data);
    let mut file = ParamFile::new();
    file.root_mut().add_int("version", 13);
    Saver(file.root_mut()).add_class("Variables", &mut |class| {
        state.globals().with(|vars| vars.save(&world, class));
    });
    out.int("save", 0);
    let text = file.to_text();
    out.blob("size", &text);
    out.text("text", &text[..text.len().min(4000)]);

    let mut loaded = ParamFile::new();
    loaded.load_binary(&file.to_binary()).expect("just saved");
    load_variables(&loaded, out, true);
}

fn load(_: &Path, data: &[u8], out: &mut Dump) {
    let mut file = ParamFile::new();
    // As in C++, what was read before an error is used.
    let _ = file.parse(data);
    load_variables(&file, out, false);
}

fn load_variables(file: &ParamFile, out: &mut Dump, second_pass: bool) {
    let state = Evaluator::new(Arc::new(commands()));
    let world = world(false);
    let version = file.root().find("version").map_or(-1, |version| version.int());
    let result = state.globals().with(|vars| match Loader(file.root()).class("Variables") {
        _ if version < 1 => Ok(()),
        Some(class) => vars.load(&world, &*class).map_err(drop),
        None => Err(()),
    });
    out.int("load", result.is_err());
    if second_pass {
        // Rust has no second pass, so it cannot fail.
        out.int("second pass", 0);
    }
    state.globals().with(|vars| ValueDump::new(out, &world).variables(vars));
}

// Seeds

fn texts() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds: Vec<Vec<u8>> = gen::TEXTS.iter().map(|text| text.as_bytes().to_vec()).collect();
    seeds.extend(fixtures("evaluator", &["sqf"])?);
    seeds.extend((1000..1020).map(|n| gen::program(&mut Rng::new(n * 7919)).into()));
    Ok(seeds)
}

fn sqs_texts() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds: Vec<Vec<u8>> =
        gen::SQS_TEXTS.iter().map(|text| text.as_bytes().to_vec()).collect();
    seeds.push(format!("~{}\n~{}\n#a", "1".repeat(230), "1+".repeat(200)).into());
    seeds.extend(fixtures("evaluator", &["sqs"])?);
    Ok(seeds)
}

fn tool_texts() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds: Vec<Vec<u8>> =
        gen::TOOL_TEXTS.iter().map(|text| text.as_bytes().to_vec()).collect();
    seeds.extend(fixtures("evaluator", &["sqf", "sqs"])?);
    seeds.extend(fixtures("evaluator/validate_book", &["md"])?);
    seeds.extend(fixtures("evaluator/validate_ref", &["json"])?);
    Ok(seeds)
}

fn save_texts() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds: Vec<Vec<u8>> =
        gen::SAVE_TEXTS.iter().map(|text| text.as_bytes().to_vec()).collect();
    let many = |count| (0..count).map(|i| format!("v{i} = [{i}, \"{i}\"];")).collect::<String>();
    seeds.push(many(20).into());
    seeds.push(many(400).into());
    // The table of variables grows.
    seeds.push(many(500).into());
    seeds.push(many(1100).into());
    let removed: String = (0..390).map(|i| format!("v{i} = nil;")).collect();
    seeds.push([many(400), removed].concat().into());
    seeds.extend((2000..2010).map(|n| gen::program(&mut Rng::new(n * 7919)).into()));
    Ok(seeds)
}

fn load_texts() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(gen::LOAD_TEXTS.iter().map(|text| text.as_bytes().to_vec()).collect())
}
