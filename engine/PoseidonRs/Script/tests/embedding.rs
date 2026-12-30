//! What the engine does with the evaluator: its own types and commands, scripts inside commands,
//! saved games and config files. Ports `test_evaluator_reentrancy.cpp`, the tests about
//! registering commands, and `test_gamestate_vars_roundtrip.cpp`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use poseidon_core::{BinLoader, OutStream};
use poseidon_formats::paramfile::{self, NoStringtable, ParamFile};
use poseidon_script::{
    to_int, Commands, Error, Evaluator, Globals, Host, LoadClass, Object, Priority, SaveClass,
    Type, Value, VarSpace, Variable,
};

#[derive(Default)]
struct World {
    calls: usize,
    shown: Vec<String>,
}

const TANK: Type = Type::new(0x100);

#[derive(PartialEq)]
struct Tank(i32);

fn tank(number: i32) -> Value {
    Value::Object(Object::new(TANK, "object", Tank(number)))
}

impl Host for World {
    fn random(&mut self) -> f32 {
        0.0
    }

    fn error_text(&self, error: Error) -> std::borrow::Cow<'_, [u8]> {
        match error {
            Error::Type => b"%s, not %s"[..].into(),
            _ => b"error"[..].into(),
        }
    }

    fn show_error(&mut self, place: &[u8], text: &[u8]) {
        let parts = [place, b" - ", text].concat();
        self.shown.push(String::from_utf8(parts).unwrap());
    }

    fn object_text(&self, object: &Object) -> Vec<u8> {
        object.get::<Tank>().map_or(Vec::new(), |tank| format!("tank {}", tank.0).into())
    }

    fn is_same_object(&self, a: &Object, b: &Object) -> bool {
        a.get::<Tank>() == b.get::<Tank>()
    }

    fn save_object(&self, object: &Object, class: &mut dyn SaveClass) {
        if let Some(Tank(number)) = object.get() {
            class.add_int("number", *number);
        }
    }

    fn load_object(&self, ty: Type, class: &dyn LoadClass) -> Option<Value> {
        (ty == TANK).then(|| tank(class.int("number").unwrap_or(0)))
    }
}

fn commands() -> Commands<World> {
    let mut commands = Commands::new();
    commands.add_type(TANK, "Tank");
    commands.nular(TANK, "firstTank", |_, _| tank(1));
    commands.function(Type::SCALAR, "number", |_, _, a| object_number(a), TANK);
    commands.function(Type::SCALAR, "number", |_, _, a| (a.as_text().len() as f32).into(), {
        Type::STRING
    });
    commands.operator(
        Type::SCALAR,
        "plus",
        Priority::Add,
        |_, _, a, b| (a.as_scalar() + b.as_scalar()).into(),
        Type::SCALAR,
        Type::SCALAR,
    );
    // Commands that run scripts themselves.
    commands.function(
        Type::SCALAR,
        "passThrough",
        |state, world: &mut World, a| {
            world.calls += 1;
            state.evaluate(world, b"1 + 1");
            state.evaluate(world, b"[2, 3] select (1 - 1)");
            a.clone()
        },
        Type::SCALAR,
    );
    commands.function(
        Type::SCALAR,
        "deep",
        |state, world: &mut World, a| {
            world.calls += 1;
            state.run(world, b"a = passThrough 99; (a + passThrough 1");
            a.clone()
        },
        Type::SCALAR,
    );
    commands
}

fn object_number(value: &Value) -> Value {
    value.object().map_or(0.0, |Tank(number)| *number as f32).into()
}

fn evaluator() -> Evaluator<World> {
    Evaluator::new(Arc::new(commands()))
}

#[test]
fn commands_of_the_game() {
    let mut state = evaluator();
    let world = &mut World::default();
    assert_eq!(state.run(world, b"number FIRSTTANK + number \"abc\"").as_scalar(), 4.0);
    assert_eq!(state.run(world, b"1 plus 2 * 3").as_scalar(), 7.0);
    assert!(state.run(world, b"firstTank in [1, firstTank]").as_bool());
    assert_eq!(state.run(world, b"[firstTank]").to_text(world), b"[tank 1]");

    state.run(world, b"number 5");
    assert_eq!(state.last_error(), Some(Error::Type));
    assert_eq!(world.shown.len(), 1);
    assert!(world.shown[0].starts_with("number 5|#| - "), "{}", world.shown[0]);

    // A variable of the same name hides a command.
    state.run(world, b"firstTank = 5");
    assert_eq!(state.last_error(), None);
    assert!(state.commands().nular_names().any(|name| name.eq_ignore_ascii_case("firstTank")));
}

#[test]
fn scripts_inside_commands() {
    let mut state = evaluator();
    let world = &mut World::default();
    for (text, want, calls) in [
        ("5 + passThrough 7 + 11", 23.0, 1),
        ("passThrough 1 + passThrough 2 + passThrough 4 + passThrough 8", 15.0, 4),
        ("passThrough 10 * (passThrough 2 + 3)", 50.0, 2),
    ] {
        world.calls = 0;
        assert_eq!(state.evaluate(world, text.as_bytes()).as_scalar(), want, "{text}");
        assert_eq!((state.last_error(), world.calls), (None, calls), "{text}");
    }
    // An error in the inner script also stops the outer one, and both show it.
    state.evaluate(world, b"1000 + deep 500");
    assert_eq!(state.last_error(), Some(Error::ClosingBracket));
    assert_eq!(world.shown.len(), 2);
}

// Saved games

#[derive(Clone, Debug, Default, PartialEq)]
struct Class {
    ints: BTreeMap<String, i32>,
    floats: BTreeMap<String, f32>,
    texts: BTreeMap<String, Vec<u8>>,
    classes: BTreeMap<String, Class>,
}

impl SaveClass for Class {
    fn add_int(&mut self, name: &str, value: i32) {
        self.ints.insert(name.into(), value);
    }

    fn add_float(&mut self, name: &str, value: f32) {
        self.floats.insert(name.into(), value);
    }

    fn add_text(&mut self, name: &str, value: &[u8]) {
        self.texts.insert(name.into(), value.into());
    }

    fn add_class(&mut self, name: &str, fill: &mut dyn FnMut(&mut dyn SaveClass)) {
        fill(self.classes.entry(name.into()).or_default());
    }
}

struct Saved<'a>(&'a Class);

impl LoadClass for Saved<'_> {
    fn int(&self, name: &str) -> Option<i32> {
        self.0.ints.get(name).copied()
    }

    fn float(&self, name: &str) -> Option<f32> {
        self.0.floats.get(name).copied()
    }

    fn text(&self, name: &str) -> Option<Vec<u8>> {
        self.0.texts.get(name).cloned()
    }

    fn class(&self, name: &str) -> Option<Box<dyn LoadClass + '_>> {
        Some(Box::new(Saved(self.0.classes.get(name)?)))
    }
}

#[test]
fn saved_variables() {
    let world = &mut World::default();
    let mut state = evaluator();
    state.run(world, b"score = 42.5; name = \"Alpha\"; list = [1, [true], firstTank, nil]");
    state.set(b"fixed", 1.0.into(), true);
    let mut class = Class::default();
    state.globals().with(|vars| vars.save(world, &mut class));

    let mut loaded = VarSpace::new();
    loaded.load(world, &Saved(&class)).unwrap();
    assert_eq!(loaded.len(), 5); // and `this`
    assert_eq!(loaded.get(b"score").unwrap().value.as_scalar(), 42.5);
    assert_eq!(loaded.get(b"name").unwrap().value.as_text(), "Alpha".into());
    let list = loaded.get(b"list").unwrap().value.to_text(world);
    assert_eq!(list, b"[1,[true],tank 1,scalar bool array string 0xfcffffef]");
    assert!(loaded.get(b"fixed").unwrap().read_only);

    let mut again = Class::default();
    loaded.save(world, &mut again);
    assert_eq!(again, class);

    class.classes.get_mut("Item2").unwrap().texts.clear();
    let error = VarSpace::new().load(world, &Saved(&class)).unwrap_err();
    assert_eq!(error.to_string(), "no entry name");
}

// Config files: how the hooks of `ParamFile` connect.

struct Config {
    shared: Arc<Commands<World>>,
    globals: Globals,
    vars: VarSpace,
    /// The hooks that evaluate have `&self`.
    running: Mutex<(Evaluator<World>, World)>,
}

impl Config {
    fn new(shared: Arc<Commands<World>>, globals: Globals) -> Self {
        let state = Evaluator::with_globals(Arc::clone(&shared), globals.clone());
        let running = Mutex::new((state, World::default()));
        Self { shared, globals, vars: VarSpace::new(), running }
    }

    fn evaluate(&self, expression: &[u8]) -> Value {
        let (state, world) = &mut *self.running.lock().unwrap();
        // An expression cannot assign, so a copy will do.
        state.with_vars(&mut self.vars.clone(), |state| state.evaluate(world, expression))
    }
}

impl paramfile::Evaluator for Config {
    fn reset(&mut self) {
        *self = Self::new(Arc::clone(&self.shared), self.globals.clone());
    }

    fn evaluate_float(&self, expression: &[u8]) -> f32 {
        self.evaluate(expression).as_scalar()
    }

    fn evaluate_string(&self, expression: &[u8]) -> Vec<u8> {
        self.evaluate(expression).to_text(&World::default())
    }

    fn execute(&mut self, statement: &[u8]) {
        let (state, world) = self.running.get_mut().unwrap();
        state.with_vars(&mut self.vars, |state| state.execute(world, statement));
    }

    fn set_constant(&mut self, name: &[u8], value: f32) {
        let (state, _) = self.running.get_mut().unwrap();
        state.with_vars(&mut self.vars, |state| state.set_as_local(name, value.into(), true));
    }

    fn load(&mut self, f: &mut BinLoader<'_>) {
        self.vars.clear();
        for _ in 0..f.count().unwrap_or(0) {
            let name = f.string();
            let value = f.int() as f32;
            if f.error().is_some() {
                break;
            }
            self.vars.insert(Variable::new(name, value.into(), true));
        }
    }

    fn save(&self, out: &mut OutStream) {
        out.write_i32(self.vars.len() as i32);
        for variable in self.vars.iter() {
            out.write_cstr(&variable.name);
            out.write_i32(to_int(variable.value.as_scalar()));
        }
    }
}

#[test]
fn config_files() {
    let shared = Arc::new(commands());
    let globals = Globals::new();
    let new = || {
        let hooks = Config::new(Arc::clone(&shared), globals.clone());
        ParamFile::with(Box::new(hooks), Arc::new(NoStringtable))
    };
    let mut file = new();
    file.parse(
        b"enum { zero, one, two }; __EXEC(shared = 5; _own = 7)
        a = __EVAL(shared + _own); b = two; c = \"two * 10\"; d = __EVAL(\"x\" + \"y\");",
    )
    .unwrap();
    let root = file.root();
    assert_eq!((root.int("a"), root.int("b"), root.float("c")), (12, 2, 20.0));
    assert_eq!(&*root.text("d"), b"\"xy\"");

    let mut other = new();
    other.parse(b"a = __EVAL(shared); b = __EVAL(_own);").unwrap();
    assert_eq!(other.root().int("a"), 5);
    assert_eq!(&*other.root().text("b"), b"scalar bool array string 0xfcffffef");

    let mut binary = new();
    binary.load_binary(&file.to_binary()).unwrap();
    assert_eq!(binary.root().float("c"), 20.0);
}
