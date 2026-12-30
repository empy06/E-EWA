//! `EvalState` and `MockObjects`: a small stand-in for the game, with units and groups that are
//! only data. The evaluator tool and tests run scripts against it.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;

use poseidon_core::text::until_nul;

use crate::commands::{Commands, Priority::Function};
use crate::error::Error;
use crate::evaluator::Evaluator;
use crate::host::Host;
use crate::sqs::SqsScript;
use crate::text::Text;
use crate::types::Type;
use crate::value::{Object, Value};

/// `MockGameObject` and so on, with the numbers of the real types in `GameStateExt.hpp`.
pub const OBJECT: Type = Type::new(0x100);
pub const SIDE: Type = Type::new(0x1000);
pub const GROUP: Type = Type::new(0x2000);

/// `MockGameDataObject`: the number of a unit, 0 for `objNull`. It need not exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectId(pub i32);

/// `MockGameDataGroup`: the number of a group, 0 for `grpNull`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupId(pub i32);

/// `MockSide`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    West,
    East,
    Resistance,
    Civilian,
    #[default]
    Unknown,
    Logic,
}

impl From<ObjectId> for Value {
    fn from(id: ObjectId) -> Self {
        Self::Object(Object::new(OBJECT, "object", id))
    }
}

impl From<GroupId> for Value {
    fn from(id: GroupId) -> Self {
        Self::Object(Object::new(GROUP, "group", id))
    }
}

impl From<Side> for Value {
    fn from(side: Side) -> Self {
        Self::Object(Object::new(SIDE, "side", side))
    }
}

/// `MockObject`
#[derive(Clone, Debug)]
pub struct Unit {
    pub type_name: Text,
    pub name: Text,
    pub position: [f32; 3],
    pub direction: f32,
    pub damage: f32,
    pub allow_damage: bool,
    pub alive: bool,
    /// -1 until it joins a group.
    pub group: i32,
    pub next_action: i32,
    pub variables: BTreeMap<Vec<u8>, Value>,
}

/// `MockGroup`
#[derive(Clone, Debug)]
pub struct Group {
    pub side: Side,
    pub units: Vec<i32>,
    /// -1 while the group is empty.
    pub leader: i32,
}

/// The state that `EvalState` adds to `GameState`.
pub struct MockWorld {
    /// What `hint`, `textLog` and similar commands wrote.
    pub output: Vec<u8>,
    pub units: BTreeMap<i32, Unit>,
    pub groups: BTreeMap<i32, Group>,
    next_unit: i32,
    next_group: i32,
    /// The unit that `player` made, 0 before that.
    pub player: i32,
    /// For `random`.
    pub random: Box<dyn FnMut() -> f32 + Send>,
    /// Texts for [`Host::error_text`] and [`Host::type_text`]. Empty by default, because the
    /// tool has no string table.
    pub error_text: fn(Error) -> &'static [u8],
    pub type_text: fn(Type) -> &'static [u8],
    /// What [`Host::show_error`] got.
    pub shown_errors: Vec<(Vec<u8>, Vec<u8>)>,
}

impl Default for MockWorld {
    fn default() -> Self {
        let mut seed = 0u32;
        Self {
            output: Vec::new(),
            units: BTreeMap::new(),
            groups: BTreeMap::new(),
            next_unit: 1,
            next_group: 1,
            player: 0,
            // C++ uses the generator of the engine, which starts differently each time.
            random: Box::new(move || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 16) as f32 / 65536.0
            }),
            error_text: |_| b"",
            type_text: |_| b"",
            shown_errors: Vec::new(),
        }
    }
}

impl Host for MockWorld {
    fn random(&mut self) -> f32 {
        (self.random)()
    }

    fn error_text(&self, error: Error) -> Cow<'_, [u8]> {
        (self.error_text)(error).into()
    }

    fn type_text(&self, ty: Type) -> Cow<'_, [u8]> {
        (self.type_text)(ty).into()
    }

    fn show_error(&mut self, place: &[u8], text: &[u8]) {
        self.shown_errors.push((place.into(), text.into()));
    }

    fn object_text(&self, object: &Object) -> Vec<u8> {
        if let Some(ObjectId(id)) = object.get() {
            return format!("<object {id}>").into();
        }
        if let Some(GroupId(id)) = object.get() {
            return format!("<group {id}>").into();
        }
        match object.get::<Side>() {
            Some(Side::West) => "WEST",
            Some(Side::East) => "EAST",
            Some(Side::Resistance) => "GUER",
            Some(Side::Civilian) => "CIV",
            Some(Side::Logic) => "LOGIC",
            _ => "UNKNOWN",
        }
        .into()
    }

    fn is_same_object(&self, a: &Object, b: &Object) -> bool {
        fn same<T: PartialEq + 'static>(a: &Object, b: &Object) -> bool {
            a.get::<T>().is_some_and(|a| b.get::<T>() == Some(a))
        }
        same::<ObjectId>(a, b) || same::<GroupId>(a, b) || same::<Side>(a, b)
    }
}

impl MockWorld {
    pub fn new() -> Self {
        Self::default()
    }

    /// `ObjectRegistry::createObject`
    pub fn create_unit(&mut self, type_name: Text, position: [f32; 3]) -> i32 {
        let id = self.next_unit;
        self.next_unit += 1;
        let unit = Unit {
            name: type_name.clone(),
            type_name,
            position,
            direction: 0.0,
            damage: 0.0,
            allow_damage: true,
            alive: true,
            group: -1,
            next_action: 0,
            variables: BTreeMap::new(),
        };
        self.units.insert(id, unit);
        id
    }

    /// `GroupRegistry::createGroup`
    pub fn create_group(&mut self, side: Side) -> i32 {
        let id = self.next_group;
        self.next_group += 1;
        self.groups.insert(id, Group { side, units: Vec::new(), leader: -1 });
        id
    }

    fn add_to_group(&mut self, unit: i32, group: i32) -> bool {
        let Some(group) = self.groups.get_mut(&group) else { return false };
        group.units.push(unit);
        if group.leader < 0 {
            group.leader = unit;
        }
        true
    }

    fn unit(&self, value: &Value) -> Option<&Unit> {
        self.units.get(&unit_id(value))
    }

    fn unit_mut(&mut self, value: &Value) -> Option<&mut Unit> {
        self.units.get_mut(&unit_id(value))
    }

    fn write(&mut self, label: &str, text: &[u8]) {
        self.output.extend([label.as_bytes(), b" ", text, b"\n"].concat());
    }
}

/// `getObjectId`: 0 for other types.
///
/// DIVERGENCE: C++ also takes a nil that should have been a unit for the unit itself, and reads
/// the number from the wrong class. Here it is 0.
fn unit_id(value: &Value) -> i32 {
    value.object().map_or(0, |ObjectId(id)| *id)
}

fn group_id(value: &Value) -> i32 {
    value.object().map_or(0, |GroupId(id)| *id)
}

/// Missing parts are 0.
fn position(value: Option<&Value>) -> [f32; 3] {
    let items = value.map(|value| value.as_array().to_vec()).unwrap_or_default();
    std::array::from_fn(|axis| items.get(axis).map_or(0.0, Value::as_scalar))
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let [x, y, z] = std::array::from_fn(|axis| a[axis] - b[axis]);
    (x * x + y * y + z * z).sqrt()
}

/// `displayText`: like [`Value::to_text`], but without quotes around a string. Nil is empty if a
/// string was expected.
fn plain_text(world: &MockWorld, value: &Value) -> Vec<u8> {
    if value.game_type() == Type::STRING {
        value.as_text().to_vec()
    } else {
        value.to_text(world)
    }
}

type State = Evaluator<MockWorld>;

/// `EvalState::Init` and `RegisterEvalCommands`.
///
/// C++ also registers `call` again. That does nothing, because the built-in one takes the same
/// operands and comes first.
pub fn commands() -> Commands<MockWorld> {
    const SCALAR: Type = Type::SCALAR;
    const ARRAY: Type = Type::ARRAY;
    const BOOL: Type = Type::BOOL;
    const STRING: Type = Type::STRING;
    const NOTHING: Type = Type::NOTHING;
    const VOID: Type = Type::VOID;

    let mut commands: Commands<MockWorld> = Commands::new();
    let c = &mut commands;

    for name in ["hint", "hintC", "hintCadet"] {
        c.function(
            NOTHING,
            name,
            |_, world, a| {
                world.write("[HINT]", &a.as_text());
                Value::Null
            },
            STRING,
        );
    }
    for name in ["logInfo", "textLog", "diag_log"] {
        c.function(
            NOTHING,
            name,
            |_, world, a| {
                world.write("[LOG]", &plain_text(world, a));
                Value::Null
            },
            VOID,
        );
    }
    c.function(
        NOTHING,
        "debugLog",
        |_, world, a| {
            world.write("[DEBUG]", &plain_text(world, a));
            Value::Null
        },
        VOID,
    );
    for name in ["globalChat", "sideChat", "groupChat", "vehicleChat"] {
        c.operator(
            NOTHING,
            name,
            Function,
            |_, world, _, b| {
                world.write("[CHAT]", &b.as_text());
                Value::Null
            },
            VOID,
            STRING,
        );
    }
    c.function(STRING, "format", |_, world, a| format(world, a), ARRAY);
    c.function(STRING, "str", |_, world, a| Value::string(a.to_text(world)), VOID);
    c.function(
        ARRAY,
        "toArray",
        |_, _, a| {
            Value::array(a.as_text().iter().map(|&c| f32::from(c).into()).collect::<Vec<_>>())
        },
        STRING,
    );
    c.function(
        STRING,
        "toString",
        |_, _, a| {
            Value::string(
                a.as_array().to_vec().iter().map(|v| to_byte(v.as_scalar())).collect::<Vec<_>>(),
            )
        },
        ARRAY,
    );

    c.nular(SCALAR, "time", |_, _| Value::Scalar(0.0));
    c.nular(BOOL, "isServer", |_, _| true.into());
    c.nular(OBJECT, "objNull", |_, _| ObjectId(0).into());
    c.nular(GROUP, "grpNull", |_, _| GroupId(0).into());
    c.nular(OBJECT, "player", player);

    // Units
    c.function(
        BOOL,
        "alive",
        |_, world, a| world.unit(a).is_some_and(|unit| unit.alive).into(),
        OBJECT,
    );
    c.function(
        STRING,
        "typeOf",
        |_, world, a| {
            Value::String(world.unit(a).map(|unit| unit.type_name.clone()).unwrap_or_default())
        },
        OBJECT,
    );
    c.function(
        STRING,
        "name",
        |_, world, a| {
            Value::String(world.unit(a).map(|unit| unit.name.clone()).unwrap_or_default())
        },
        OBJECT,
    );
    c.function(
        ARRAY,
        "getPos",
        |_, world, a| {
            Value::array(world.unit(a).map_or([0.0; 3], |unit| unit.position).map(Value::Scalar))
        },
        OBJECT,
    );
    c.function(
        SCALAR,
        "getDir",
        |_, world, a| world.unit(a).map_or(0.0, |unit| unit.direction).into(),
        OBJECT,
    );
    c.function(SCALAR, "getDammage", damage, OBJECT);
    c.function(
        BOOL,
        "isNull",
        |_, _, a| (a.object() == Some(&ObjectId(0)) || a.object() == Some(&GroupId(0))).into(),
        VOID,
    );
    c.operator(
        NOTHING,
        "setPos",
        Function,
        |_, world, a, b| {
            if let Some(unit) = world.unit_mut(a) {
                if b.as_array().len() >= 3 {
                    unit.position = position(Some(b));
                }
            }
            Value::Null
        },
        OBJECT,
        ARRAY,
    );
    c.operator(
        NOTHING,
        "setDir",
        Function,
        |_, world, a, b| {
            if let Some(unit) = world.unit_mut(a) {
                unit.direction = b.as_scalar();
            }
            Value::Null
        },
        OBJECT,
        SCALAR,
    );
    for name in ["setDammage", "setDamage"] {
        c.operator(
            NOTHING,
            name,
            Function,
            |_, world, a, b| {
                let damage = b.as_scalar();
                if let Some(unit) = world.unit_mut(a) {
                    let blocked = !unit.allow_damage && damage > unit.damage;
                    if !blocked {
                        unit.damage = damage;
                        unit.alive = damage < 1.0;
                    }
                }
                Value::Null
            },
            OBJECT,
            SCALAR,
        );
    }
    for name in ["allowDammage", "allowDamage"] {
        c.operator(
            NOTHING,
            name,
            Function,
            |_, world, a, b| {
                if let Some(unit) = world.unit_mut(a) {
                    unit.allow_damage = b.as_bool();
                }
                Value::Null
            },
            OBJECT,
            BOOL,
        );
    }

    // Making units and groups
    c.nular(SIDE, "west", |_, _| Side::West.into());
    c.nular(SIDE, "east", |_, _| Side::East.into());
    c.nular(SIDE, "resistance", |_, _| Side::Resistance.into());
    c.nular(SIDE, "civilian", |_, _| Side::Civilian.into());
    c.nular(SIDE, "sideLogic", |_, _| Side::Logic.into());
    c.function(OBJECT, "createVehicle", |_, world, a| create(world, a, 2), ARRAY);
    c.function(OBJECT, "createUnit", |_, world, a| create(world, a, 3), ARRAY);
    c.function(
        NOTHING,
        "deleteVehicle",
        |_, world, a| {
            world.units.remove(&unit_id(a));
            Value::Null
        },
        OBJECT,
    );
    c.function(
        GROUP,
        "createGroup",
        |_, world, a| {
            let side = a.object().copied().unwrap_or_default();
            GroupId(world.create_group(side)).into()
        },
        SIDE,
    );
    c.function(SIDE, "createCenter", |_, _, a| a.clone(), SIDE);
    c.function(
        GROUP,
        "group",
        |_, world, a| GroupId(world.unit(a).map_or(0, |unit| unit.group)).into(),
        OBJECT,
    );
    c.function(
        ARRAY,
        "units",
        |_, world, a| {
            let units = world.groups.get(&group_id(a)).map(|group| group.units.clone());
            Value::array(
                units
                    .unwrap_or_default()
                    .into_iter()
                    .map(|id| ObjectId(id).into())
                    .collect::<Vec<_>>(),
            )
        },
        GROUP,
    );
    c.function(
        OBJECT,
        "leader",
        |_, world, a| {
            ObjectId(world.groups.get(&group_id(a)).map_or(0, |group| group.leader)).into()
        },
        GROUP,
    );
    c.operator(NOTHING, "join", Function, join, OBJECT, GROUP);

    // Properties
    c.operator(
        SCALAR,
        "distance",
        Function,
        |_, world, a, b| {
            let (Some(a), Some(b)) = (world.unit(a), world.unit(b)) else { return 0.0.into() };
            distance(a.position, b.position).into()
        },
        OBJECT,
        OBJECT,
    );
    c.function(OBJECT, "vehicle", |_, _, a| a.clone(), OBJECT);
    c.function(
        SIDE,
        "side",
        |_, world, a| {
            let group = world.unit(a).and_then(|unit| world.groups.get(&unit.group));
            group.map_or(Side::Unknown, |group| group.side).into()
        },
        OBJECT,
    );
    for name in ["rating", "score", "speed"] {
        c.function(SCALAR, name, |_, _, _| 0.0.into(), OBJECT);
    }
    c.function(SCALAR, "fuel", |_, _, _| 1.0.into(), OBJECT);
    c.function(SCALAR, "damage", damage, OBJECT);
    c.function(
        SCALAR,
        "countType",
        |_, world, a| {
            let items = a.as_array().to_vec();
            let [ty, units, ..] = items.as_slice() else { return 0.0.into() };
            let is_type =
                |unit: &Value| world.unit(unit).is_some_and(|u| u.type_name == ty.as_text());
            (units.as_array().to_vec().iter().filter(|unit| is_type(unit)).count() as f32).into()
        },
        ARRAY,
    );
    c.function(OBJECT, "nearestObject", nearest_object, ARRAY);

    // Variables of units
    c.operator(
        NOTHING,
        "setVariable",
        Function,
        |_, world, a, b| {
            if let (Some(unit), [name, value, ..]) = (world.unit_mut(a), &*b.as_array().to_vec()) {
                unit.variables.insert(name.as_text().to_vec(), value.clone());
            }
            Value::Null
        },
        OBJECT,
        ARRAY,
    );
    c.operator(
        VOID,
        "getVariable",
        Function,
        |_, world, a, b| {
            let unit = world.unit(a);
            unit.and_then(|unit| unit.variables.get(&*b.as_text()).cloned()).unwrap_or_default()
        },
        OBJECT,
        STRING,
    );
    c.operator(
        SCALAR,
        "addAction",
        Function,
        |_, world, a, _| {
            let Some(unit) = world.unit_mut(a) else { return 0.0.into() };
            unit.next_action += 1;
            ((unit.next_action - 1) as f32).into()
        },
        OBJECT,
        ARRAY,
    );
    for (name, right) in [
        ("removeAllEventHandlers", STRING),
        ("removeAction", ARRAY),
        ("animate", ARRAY),
        ("switchMove", STRING),
        ("playMove", STRING),
        ("enableSimulation", BOOL),
        ("setIdentity", STRING),
    ] {
        c.operator(NOTHING, name, Function, |_, _, _, _| Value::Null, OBJECT, right);
    }
    c.operator(SCALAR, "animationPhase", Function, |_, _, _, _| 0.0.into(), OBJECT, STRING);

    // Scripts
    c.operator(NOTHING, "exec", Function, exec, VOID, STRING);
    c.nular(NOTHING, "exit", |_, _| Value::Null);
    c.function(VOID, "exitWith", |_, _, a| a.duplicate(), VOID);

    commands
}

/// `format ["%1 and %2", a, b]`. A number that is out of range is left out.
///
/// DIVERGENCE: C++ writes the result to a buffer of 2048 bytes without a check, so a longer
/// one overwrites the stack.
fn format(world: &MockWorld, argument: &Value) -> Value {
    let items = argument.as_array().to_vec();
    let Some(Value::String(template)) = items.first() else { return Value::string("") };
    let mut out = Vec::new();
    let mut rest = &**template;
    while let Some((&c, tail)) = rest.split_first() {
        rest = tail;
        if c != b'%' {
            out.push(c);
            continue;
        }
        let digits = tail.iter().take_while(|c| c.is_ascii_digit()).count();
        // DIVERGENCE: a number that is too large for an int is undefined in C++. In practice it
        // wraps around, as here.
        let index = tail[..digits]
            .iter()
            .fold(0i32, |index, c| index.wrapping_mul(10).wrapping_add(i32::from(c - b'0')));
        rest = &tail[digits..];
        if let Some(value) =
            usize::try_from(index).ok().filter(|&i| i > 0).and_then(|i| items.get(i))
        {
            out.extend(plain_text(world, value));
        }
    }
    Value::string(out)
}

/// `(char)(int)value`
fn to_byte(value: f32) -> u8 {
    // DIVERGENCE: undefined in C++ for numbers that do not fit an int. x86 gives 0 for all of
    // them, and so does this.
    const LIMIT: f32 = 2_147_483_648.0;
    if (-LIMIT..LIMIT).contains(&value) {
        value as i32 as u8
    } else {
        0
    }
}

fn player(_: &mut State, world: &mut MockWorld) -> Value {
    if world.player == 0 {
        world.player = world.create_unit("SoldierWB".into(), [0.0; 3]);
        if let Some(unit) = world.units.get_mut(&world.player) {
            unit.name = "player".into();
        }
    }
    ObjectId(world.player).into()
}

fn damage(_: &mut State, world: &mut MockWorld, unit: &Value) -> Value {
    world.unit(unit).map_or(0.0, |unit| unit.damage).into()
}

/// `createVehicle [type, position]` and `createUnit [type, position, group]`
fn create(world: &mut MockWorld, argument: &Value, needed: usize) -> Value {
    let items = argument.as_array().to_vec();
    if items.len() < needed {
        return ObjectId(0).into();
    }
    let id = world.create_unit(items[0].as_text(), position(items.get(1)));
    if needed > 2 {
        let group = group_id(&items[2]);
        if world.add_to_group(id, group) {
            if let Some(unit) = world.units.get_mut(&id) {
                unit.group = group;
            }
        }
    }
    ObjectId(id).into()
}

fn join(_: &mut State, world: &mut MockWorld, unit: &Value, group: &Value) -> Value {
    let (id, new) = (unit_id(unit), group_id(group));
    let Some(unit) = world.units.get_mut(&id) else { return Value::Null };
    let old = std::mem::replace(&mut unit.group, new);
    if let Some(group) = world.groups.get_mut(&old) {
        group.units.retain(|&unit| unit != id);
        if group.leader == id {
            group.leader = group.units.first().copied().unwrap_or(-1);
        }
    }
    world.add_to_group(id, new);
    Value::Null
}

/// `nearestObject [position, type]`
fn nearest_object(_: &mut State, world: &mut MockWorld, argument: &Value) -> Value {
    let items = argument.as_array().to_vec();
    let [place, ty, ..] = items.as_slice() else { return ObjectId(0).into() };
    let (place, ty) = (position(Some(place)), ty.as_text());
    let mut best = (0, 1e30);
    for (&id, unit) in world.units.iter().filter(|(_, unit)| unit.type_name == ty) {
        let distance = distance(unit.position, place);
        if distance < best.1 {
            best = (id, distance);
        }
    }
    ObjectId(best.0).into()
}

/// `argument exec "file"`. The game returns at once and runs the script later; this runs it to
/// the end. A missing file and errors in the script are ignored.
fn exec(state: &mut State, world: &mut MockWorld, argument: &Value, file: &Value) -> Value {
    if let Ok(text) = std::fs::read(path(&file.as_text())) {
        // The error only matters inside the script.
        let _ = SqsScript::parse(&text).run(state, world, argument);
    }
    Value::Null
}

#[cfg(unix)]
fn path(name: &[u8]) -> &Path {
    use std::os::unix::ffi::OsStrExt;
    Path::new(std::ffi::OsStr::from_bytes(until_nul(name)))
}

#[cfg(not(unix))]
fn path(name: &[u8]) -> &Path {
    // The other bytes would need the code page of the system.
    Path::new(std::str::from_utf8(until_nul(name)).unwrap_or_default())
}
