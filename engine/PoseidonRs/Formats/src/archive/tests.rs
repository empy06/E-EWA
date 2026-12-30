//! The first part is ported from `tests/unit/engine/Poseidon/World/test_world_serialization.cpp`,
//! `World/test_gamestate_vars_roundtrip.cpp`, `AI/test_ai.cpp` and
//! `Game/test_game_state_ext.cpp`, as far as they test this layer. Those tests use small types
//! that replay a line of the game's code, and so do these.
//!
//! `Core/test_user_config_serialization.cpp` tests `UserConfig`, which uses `ParamFile` directly.

use std::collections::HashMap;

use poseidon_core::{BinLoader, InStream, Keyed, OutStream, StringMap};

use super::*;
use crate::paramfile::{Files, ParamFile, Sound};

const WORLD_VERSION: i32 = 13;

/// Use a function as a type.
struct With<F>(F);

impl<C, F: FnMut(&mut Archive<'_, C>) -> Result> Serialize<C> for With<F> {
    fn serialize(&mut self, ar: &mut Archive<'_, C>) -> Result {
        (self.0)(ar)
    }
}

fn save<C>(context: &mut C, f: impl FnMut(&mut Archive<'_, C>) -> Result) -> Vec<u8> {
    let mut ar = SaveArchive::new(WORLD_VERSION);
    ar.archive(context).class("World", &mut With(f), 1).expect("saving works");
    ar.to_binary()
}

fn load<C>(data: &[u8], context: &mut C, mut f: impl FnMut(&mut Archive<'_, C>) -> Result) {
    let mut ar = LoadArchive::new();
    ar.parse_binary(data).expect("an archive");
    ar.both_passes(context, |ar| ar.class("World", &mut With(&mut f), 1)).expect("loading works");
}

/// A text archive in version 7.
fn text(entries: &str) -> LoadArchive {
    let mut ar = LoadArchive::new();
    ar.parse(format!("version=7;{entries}").as_bytes()).expect("a version");
    ar
}

fn saved(f: impl FnOnce(&mut Archive<'_>) -> Result) -> String {
    let mut ar = SaveArchive::new(7);
    f(&mut ar.archive(&mut ())).expect("saving works");
    let text = String::from_utf8(ar.to_text()).expect("ASCII");
    text.split_whitespace().collect::<String>().replacen("version=7;", "", 1)
}

fn simulation_time(ar: &mut Archive<'_>) -> Result {
    let mut time = ar.now().0;
    ar.value_or("SimulationTimeMs", &mut time, 13, 0)?;
    ar.set_now(Time(time));
    Ok(())
}

#[test]
fn simulation_time_survives() {
    let mut ar = SaveArchive::new(WORLD_VERSION);
    ar.set_now(Time(42_500));
    ar.archive(&mut ()).class("World", &mut With(simulation_time), 1).unwrap();
    let data = ar.to_binary();

    let mut ar = LoadArchive::new();
    ar.parse_binary(&data).unwrap();
    ar.both_passes(&mut (), |ar| ar.class("World", &mut With(simulation_time), 1)).unwrap();
    assert_eq!(ar.now(), Time(42_500));
}

#[test]
fn default_stands_in_for_what_older_saves_lack() {
    for (written, value, expected) in [(true, false, false), (false, false, true)] {
        let mut radio = value;
        let data = save(&mut (), |ar| {
            if written {
                ar.value_or("enableRadio", &mut radio, 1, true)?;
            }
            Ok(())
        });
        assert_eq!(radio, value);
        let mut loaded = true;
        load(&data, &mut (), |ar| ar.value_or("enableRadio", &mut loaded, 1, true));
        assert_eq!(loaded, expected);
    }
}

#[test]
fn saving_does_not_change_the_value() {
    let mut disabled = 3;
    let data = save(&mut (), |ar| ar.value_or("disabledAI", &mut disabled, 1, 0));
    assert_eq!(disabled, 3);
    let mut loaded = 0;
    load(&data, &mut (), |ar| ar.value_or("disabledAI", &mut loaded, 1, 0));
    assert_eq!(loaded, 3);

    // Without the entry, the previous value does not leak.
    let data = save(&mut (), |_| Ok(()));
    let mut loaded = 999;
    load(&data, &mut (), |ar| ar.value_or("disabledAI", &mut loaded, 1, 0));
    assert_eq!(loaded, 0);
}

#[derive(Debug, Default, PartialEq)]
struct SensorList {
    last_row: i32,
}

impl<C> Serialize<C> for SensorList {
    fn serialize(&mut self, ar: &mut Archive<'_, C>) -> Result {
        ar.value_or("lastUpdateRow", &mut self.last_row, 1, 0)
    }
}

impl<C> Object<C> for SensorList {
    fn create(_: &mut Archive<'_, C>) -> Option<Self> {
        Some(Self::default())
    }
}

#[test]
fn missing_object_is_none_and_can_be_restored() {
    fn serialize(sensors: &mut Option<SensorList>, ar: &mut Archive<'_>) -> Result {
        ar.object("SensorList", sensors, 1)?;
        if ar.is_second_pass() && sensors.is_none() {
            *sensors = Some(SensorList::default());
        }
        Ok(())
    }
    let data = save(&mut (), |_| Ok(()));
    let mut ar = LoadArchive::new();
    ar.parse_binary(&data).unwrap();
    let mut sensors = Some(SensorList { last_row: 9 });
    let mut world = With(|ar: &mut Archive<'_>| serialize(&mut sensors, ar));
    ar.archive(Pass::First, &mut ()).class("World", &mut world, 1).unwrap();
    assert_eq!(sensors, None);
    let mut world = With(|ar: &mut Archive<'_>| serialize(&mut sensors, ar));
    ar.archive(Pass::Second, &mut ()).class("World", &mut world, 1).unwrap();
    assert_eq!(sensors, Some(SensorList::default()));

    // An object that is there arrives.
    let mut sensors = Some(SensorList { last_row: 4 });
    let data = save(&mut (), |ar| serialize(&mut sensors, ar));
    let mut loaded = None;
    load(&data, &mut (), |ar| serialize(&mut loaded, ar));
    assert_eq!(loaded, sensors);
}

#[derive(Clone, Debug, PartialEq)]
enum GameValue {
    Nothing,
    Scalar(f32),
    Text(Vec<u8>),
}

#[derive(Debug)]
struct Variable {
    name: Vec<u8>,
    value: GameValue,
}

impl Default for Variable {
    fn default() -> Self {
        Self { name: Vec::new(), value: GameValue::Nothing }
    }
}

impl Keyed for Variable {
    fn key(&self) -> &[u8] {
        &self.name
    }
}

/// The context is what C++ passes with `SetParams`: the evaluator, which knows the types.
struct Evaluator {
    loaded: usize,
}

impl Serialize<Evaluator> for Variable {
    fn serialize(&mut self, ar: &mut Archive<'_, Evaluator>) -> Result {
        ar.value("name", &mut self.name, 1)?;
        let Some(mut data) = ar.subclass("data") else {
            return Err(ar.fail(Error::NoEntry, "data"));
        };
        let mut kind = match self.value {
            GameValue::Nothing => 0,
            GameValue::Scalar(_) => 1,
            GameValue::Text(_) => 2,
        };
        data.value("type", &mut kind, 1)?;
        if data.is_first_pass() {
            data.context().loaded += 1;
            self.value = match kind {
                1 => GameValue::Scalar(0.0),
                2 => GameValue::Text(Vec::new()),
                _ => GameValue::Nothing,
            };
        }
        match &mut self.value {
            GameValue::Nothing => Ok(()),
            GameValue::Scalar(value) => data.value("value", value, 1),
            GameValue::Text(value) => data.value("value", value, 1),
        }
    }
}

#[test]
fn script_variables_survive() {
    let mut variables = StringMap::new();
    let values = [
        ("regress_scalar", GameValue::Scalar(42.5)),
        ("s", GameValue::Text(b"hello world".into())),
    ];
    for (name, value) in &values {
        variables.insert(Variable { name: name.as_bytes().to_vec(), value: value.clone() });
    }
    let mut evaluator = Evaluator { loaded: 0 };
    let data =
        save(&mut (), |ar| ar.with_context(&mut evaluator).map("Variables", &mut variables, 1));
    let mut loaded = StringMap::<Variable>::new();
    load(&data, &mut (), |ar| ar.with_context(&mut evaluator).map("Variables", &mut loaded, 1));
    // Once in each pass, as the second needs the names.
    assert_eq!(evaluator.loaded, 4);
    for (name, value) in &values {
        assert_eq!(loaded.get(name.as_bytes()).expect("a variable").value, *value);
    }
}

#[test]
fn texts_keep_their_code_page() {
    // C++ converts old missions to UTF-8 behind this layer.
    let mut name = b"M\xedsto dopadu".to_vec();
    let data = save(&mut (), |ar| ar.value("text", &mut name, 1));
    let mut loaded = Vec::new();
    load(&data, &mut (), |ar| ar.value("text", &mut loaded, 1));
    assert_eq!(loaded, b"M\xedsto dopadu");
}

struct Disk(HashMap<&'static str, Vec<u8>>);

impl Files for Disk {
    fn read(&self, name: &[u8]) -> Option<Vec<u8>> {
        self.0.get(std::str::from_utf8(name).ok()?).cloned()
    }
}

#[test]
fn profile_without_a_file_gives_defaults() {
    // As `LoadAdvancedEditorModeFromUserParams`.
    let advanced = |files: &Disk| {
        let mut ar = LoadArchive::new();
        let result = ar.load(b"userinfo.cfg", files).map(|_| ());
        let mut value = false;
        ar.archive(Pass::First, &mut ()).value_or("advancedEditor", &mut value, 1, true).unwrap();
        (result, value)
    };
    assert_eq!(advanced(&Disk(HashMap::new())), (Err(Error::NoEntry), true));

    let mut ar = SaveArchive::new(2);
    ar.archive(&mut ()).value("advancedEditor", &mut false, 1).unwrap();
    let files = Disk(HashMap::from([("userinfo.cfg", ar.to_text())]));
    assert_eq!(advanced(&files), (Ok(()), false));
}

// The rest has no C++ counterpart.

#[test]
fn versions_and_defaults() {
    let mut ar = text("a=1; b=text; c[]={1,2};");
    let none = &mut ();
    let mut ar = ar.archive(Pass::First, none);
    let mut value = 5;
    ar.value("missing", &mut value, 8).unwrap();
    assert_eq!(value, 5);
    ar.value_or("a", &mut value, 8, 6).unwrap();
    assert_eq!(value, 6);
    ar.value_or("a", &mut value, 7, 6).unwrap();
    assert_eq!(value, 1);
    // Entries are converted.
    ar.value("b", &mut value, 1).unwrap();
    assert_eq!(value, 0);

    assert_eq!(ar.value("missing", &mut value, 1), Err(Error::NoEntry));
    assert_eq!(ar.error_context(), b".missing");
    ar.value_or("missing", &mut value, 1, 3).unwrap();
    assert_eq!((value, ar.error_context()), (3, &b""[..]));

    // A default does not help against an entry of the wrong kind.
    let mut vector = [9.0; 3];
    assert_eq!(ar.value_or("c", &mut vector, 1, [0.0; 3]), Err(Error::Structure));
    assert_eq!((vector, ar.error_context()), ([9.0; 3], &b".c"[..]));

    assert_eq!(saved(|ar| ar.value_or("a", &mut 1, 1, 1)), "");
    assert_eq!(saved(|ar| ar.value_or("a", &mut 2, 1, 1)), "a=2;");
    assert_eq!(saved(|ar| ar.value_or("a", &mut 2, 8, 1)), "");
}

#[test]
fn values_are_only_read_in_the_first_pass() {
    let mut ar = text("a=1; class Matrix { };");
    let none = &mut ();
    let mut ar = ar.archive(Pass::Second, none);
    let mut value = 5;
    ar.value("a", &mut value, 1).unwrap();
    ar.value("missing", &mut value, 1).unwrap();
    assert_eq!(value, 5);
    ar.set_pass(Pass::First);
    ar.value("a", &mut value, 1).unwrap();
    assert_eq!(value, 1);
}

#[test]
fn times_are_relative() {
    let mut save = SaveArchive::new(7);
    save.set_now(Time(10_000));
    let none = &mut ();
    let mut ar = save.archive(none);
    ar.value("t", &mut Time(12_500), 1).unwrap();
    ar.value("s", &mut TimeSec(4), 1).unwrap();
    ar.value("never", &mut Time(i32::MAX), 1).unwrap();
    let data = save.to_binary();
    assert_eq!(save.file().root().find("t").unwrap().float(), 2.5);

    let mut load = LoadArchive::new();
    load.parse_binary(&data).unwrap();
    load.set_now(Time(100_000));
    let none = &mut ();
    let mut ar = load.archive(Pass::First, none);
    let (mut time, mut seconds) = (Time(0), TimeSec(0));
    ar.value("t", &mut time, 1).unwrap();
    ar.value("s", &mut seconds, 1).unwrap();
    assert_eq!((time, seconds), (Time(102_500), TimeSec(94)));
    ar.value("never", &mut time, 1).unwrap();
    assert_eq!(time, Time::MAX);
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum GameMode {
    Arcade,
    Netware,
    Undefined,
}

impl EnumNames for GameMode {
    const NAMES: &'static [(&'static str, Self)] =
        &[("ARCADE", Self::Arcade), ("NORMAL", Self::Arcade), ("NETWARE", Self::Netware)];
}

#[test]
fn enums_are_stored_by_name() {
    assert_eq!(saved(|ar| ar.enum_value("m", &mut GameMode::Arcade, 1)), "m=\"ARCADE\";");
    assert_eq!(saved(|ar| ar.enum_value("m", &mut GameMode::Undefined, 1)), "m=\"ERROR\";");
    let mut ar = text("a=normal; b=ERROR;");
    let none = &mut ();
    let mut ar = ar.archive(Pass::First, none);
    let mut mode = GameMode::Netware;
    ar.enum_value("a", &mut mode, 1).unwrap();
    assert_eq!(mode, GameMode::Arcade);
    assert_eq!(ar.enum_value_or("b", &mut mode, 1, GameMode::Netware), Err(Error::Structure));
    ar.enum_value_or("c", &mut mode, 1, GameMode::Netware).unwrap();
    assert_eq!(mode, GameMode::Netware);

    let names = [(b"up".to_vec(), 1), (b"normal".to_vec(), 2)];
    let mut state = 0;
    ar.enum_by_names("a", &mut state, 1, &names).unwrap();
    assert_eq!(state, 2);
}

#[test]
fn errors_in_items_are_ignored() {
    let mut ar = text("class List { items=3; class Item0 { x=1; }; class Item2 { }; };");
    let none = &mut ();
    let mut ar = ar.archive(Pass::First, none);
    #[derive(Debug, PartialEq)]
    struct Item(i32);
    impl Default for Item {
        fn default() -> Self {
            Self(-1)
        }
    }
    impl<C> Serialize<C> for Item {
        fn serialize(&mut self, ar: &mut Archive<'_, C>) -> Result {
            ar.value("x", &mut self.0, 1)
        }
        fn is_default(&self, _: &Archive<'_, C>) -> bool {
            self.0 == 0
        }
        fn load_default(&mut self, _: &mut Archive<'_, C>) {
            self.0 = 0;
        }
    }
    let mut items = Vec::<Item>::new();
    ar.items("List", &mut items, 1).unwrap();
    assert_eq!(items, [Item(1), Item(-1), Item(-1)]);
    assert_eq!(ar.error_context(), b"/List/Item2.x");
    ar.items_or_default("List", &mut items, 1).unwrap();
    assert_eq!(items, [Item(1), Item(0), Item(-1)]);
    ar.items("Other", &mut items, 1).unwrap();
    assert!(items.is_empty());

    let mut items = vec![Item(0), Item(4)];
    assert_eq!(
        saved(|ar| ar.items_or_default("L", &mut items, 1)),
        "classL{items=2;classItem1{x=4;};};"
    );
}

#[test]
fn item_count_cannot_exhaust_memory() {
    let mut ar = text("class List { items=2000000000; }; class Vectors { items=2000000000; };");
    let none = &mut ();
    let mut ar = ar.archive(Pass::First, none);
    assert_eq!(ar.items("List", &mut Vec::<SensorList>::new(), 1), Err(Error::Structure));
    assert_eq!(ar.vectors("Vectors", &mut Vec::new(), 1), Err(Error::Structure));
    assert_eq!(ar.map("List", &mut StringMap::<Named>::new(), 1), Err(Error::NoEntry));
}

/// Errors in items are ignored otherwise, so the last lists would just be empty.
#[test]
fn too_many_items_end_loading() {
    #[derive(Default)]
    struct Row(Vec<SensorList>);
    impl<C> Serialize<C> for Row {
        fn serialize(&mut self, ar: &mut Archive<'_, C>) -> Result {
            ar.items_or_default("Row", &mut self.0, 1)
        }
    }
    let row = |i| format!("class Item{i} {{ class Row {{ items=101; }}; }};");
    let mut file = text(&format!("class List {{ items=2; {} {} }};", row(0), row(1)));
    let mut rows = Vec::<Row>::new();
    file.both_passes(&mut (), |ar| ar.items("List", &mut rows, 1)).unwrap();
    assert_eq!((rows[0].0.len(), rows[1].0.len()), (101, 101));

    file.set_max_missing_items(150);
    let result = file.both_passes(&mut (), |ar| ar.items("List", &mut rows, 1));
    assert_eq!(result, Err(Error::Structure));
    assert!(file.has_too_many_items());
    assert_eq!(file.error_context(), b"/List/Item1/Row.items");
}

#[derive(Debug, Default)]
struct Named {
    name: Vec<u8>,
    target: Option<VehicleId>,
}

impl Keyed for Named {
    fn key(&self) -> &[u8] {
        &self.name
    }
}

impl<C> Serialize<C> for Named {
    fn serialize(&mut self, ar: &mut Archive<'_, C>) -> Result {
        ar.value("name", &mut self.name, 1)
    }
}

/// The world as the context: objects are created in it, and references are ids.
#[derive(Default)]
struct World {
    ids: Vec<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct VehicleId(i32);

impl Reference<World> for VehicleId {
    fn save(&self, ar: &mut Archive<'_, World>) -> Result {
        ar.value("id", &mut self.0.clone(), 1)
    }

    fn load(ar: &mut Archive<'_, World>) -> Option<Self> {
        let mut id = -1;
        ar.value("id", &mut id, 1).ok()?;
        ar.context().ids.contains(&id).then_some(Self(id))
    }

    fn exists(&self, world: &World) -> bool {
        world.ids.contains(&self.0)
    }
}

/// A class hierarchy, as `Vehicle` with its virtual functions.
trait Vehicle: Serialize<World> {
    fn kind(&self) -> &'static str;
    fn target(&self) -> Option<VehicleId>;
}

#[derive(Default)]
struct Base {
    id: i32,
    target: Option<VehicleId>,
}

impl Serialize<World> for Base {
    fn serialize(&mut self, ar: &mut Archive<'_, World>) -> Result {
        ar.value("id", &mut self.id, 1)?;
        ar.reference("Target", &mut self.target, 1)
    }
}

#[derive(Default)]
struct Tank {
    base: Base,
    fuel: f32,
}

impl Serialize<World> for Tank {
    fn serialize(&mut self, ar: &mut Archive<'_, World>) -> Result {
        let mut kind = b"tank".to_vec();
        ar.value("type", &mut kind, 1)?;
        self.base.serialize(ar)?;
        ar.value_or("fuel", &mut self.fuel, 1, 0.0)
    }
}

impl Vehicle for Tank {
    fn kind(&self) -> &'static str {
        "tank"
    }
    fn target(&self) -> Option<VehicleId> {
        self.base.target
    }
}

#[derive(Default)]
struct Man {
    base: Base,
}

impl Serialize<World> for Man {
    fn serialize(&mut self, ar: &mut Archive<'_, World>) -> Result {
        ar.value("type", &mut b"man".to_vec(), 1)?;
        self.base.serialize(ar)
    }
}

impl Vehicle for Man {
    fn kind(&self) -> &'static str {
        "man"
    }
    fn target(&self) -> Option<VehicleId> {
        self.base.target
    }
}

impl Object<World> for Box<dyn Vehicle> {
    fn create(ar: &mut Archive<'_, World>) -> Option<Self> {
        let (mut kind, mut id) = (Vec::new(), -1);
        ar.value("type", &mut kind, 1).ok()?;
        ar.value("id", &mut id, 1).ok()?;
        ar.context().ids.push(id);
        match kind.as_slice() {
            b"tank" => Some(Box::new(Tank::default())),
            b"man" => Some(Box::new(Man::default())),
            _ => None,
        }
    }
}

#[test]
fn references_between_objects_of_several_types() {
    let link = |id| Some(VehicleId(id));
    // The man refers to an object that comes later, and the tank to one that is gone.
    let mut vehicles: Vec<Option<Box<dyn Vehicle>>> = vec![
        Some(Box::new(Man { base: Base { id: 1, target: link(2) } })),
        None,
        Some(Box::new(Tank { base: Base { id: 2, target: link(3) }, fuel: 0.5 })),
    ];
    let mut world = World { ids: vec![1, 2] };
    let mut map = vec![link(2), None, link(1)];
    let serialize = |ar: &mut Archive<'_, World>,
                     vehicles: &mut Vec<Option<Box<dyn Vehicle>>>,
                     map: &mut Vec<Option<VehicleId>>| {
        ar.objects("Vehicles", vehicles, 1)?;
        ar.references("VehiclesMap", map, 1)
    };
    let data = save(&mut world, |ar| serialize(ar, &mut vehicles, &mut map));

    let mut world = World::default();
    let (mut loaded, mut loaded_map) = (Vec::new(), Vec::new());
    load(&data, &mut world, |ar| serialize(ar, &mut loaded, &mut loaded_map));
    let found: Vec<_> = loaded.iter().map(|v| v.as_ref().map(|v| (v.kind(), v.target()))).collect();
    assert_eq!(found, [Some(("man", link(2))), None, Some(("tank", None))]);
    assert_eq!(loaded_map, map);
}

impl Serialize<World> for With<Named> {
    fn serialize(&mut self, ar: &mut Archive<'_, World>) -> Result {
        self.0.serialize(ar)?;
        ar.reference("Target", &mut self.0.target, 1)
    }
}
impl Default for With<Named> {
    fn default() -> Self {
        Self(Named::default())
    }
}
impl Keyed for With<Named> {
    fn key(&self) -> &[u8] {
        &self.0.name
    }
}

#[test]
fn second_pass_of_a_map_goes_by_key() {
    // The chain of "o" comes before that of "p", unlike in the file.
    let mut ar = text(
        "class Map { items=2; class Item0 { name=p; class Target { id=1; }; };
         class Item1 { name=o; class Target { id=2; }; }; };",
    );
    let mut world = World { ids: vec![1, 2] };
    let mut map = StringMap::<With<Named>>::new();
    ar.both_passes(&mut world, |ar| ar.map("Map", &mut map, 1)).unwrap();
    let found: Vec<_> = map.iter().map(|item| (&item.0.name[..], item.0.target)).collect();
    assert_eq!(found, [(&b"o"[..], Some(VehicleId(2))), (&b"p"[..], Some(VehicleId(1)))]);
}

#[test]
fn damaged_colours_are_errors() {
    let mut ar = text("short[]={1,2,3}; good[]={1,0.5,0,1};");
    let none = &mut ();
    let mut ar = ar.archive(Pass::First, none);
    let mut color = [0.0; 4];
    assert_eq!(ar.color("missing", &mut color, 1), Err(Error::NoEntry));
    assert_eq!(ar.color_or("short", &mut color, 1, [1.0; 4]), Err(Error::Structure));
    ar.color_or("missing", &mut color, 1, [0.5; 4]).unwrap();
    assert_eq!((color, ar.error_context()), ([0.5; 4], &b""[..]));
    ar.color("good", &mut color, 1).unwrap();
    assert_eq!(color, [1.0, 0.5, 0.0, 1.0]);
}

#[test]
fn sounds_and_matrices() {
    let mut sound = Sound {
        name: b"fire".to_vec(),
        volume: 1.0,
        frequency: 2.0,
        volume_random: 0.5,
        frequency_random: 0.25,
    };
    let mut matrix = Matrix4 { position: [1.0, 2.0, 3.0], ..Matrix4::IDENTITY };
    let data = save(&mut (), |ar| {
        ar.class("Sound", &mut sound, 1)?;
        ar.matrix("Transform", &mut matrix, 1)
    });
    let mut loaded = Sound {
        name: Vec::new(),
        volume: 0.0,
        frequency: 0.0,
        volume_random: 0.0,
        frequency_random: 0.0,
    };
    let mut transform = Matrix4::default();
    load(&data, &mut (), |ar| {
        ar.class("Sound", &mut loaded, 1)?;
        ar.matrix("Transform", &mut transform, 1)
    });
    assert_eq!((loaded, transform), (sound, matrix));
}

#[test]
fn damaged_files() {
    let mut ar = SaveArchive::new(5);
    ar.archive(&mut ()).value("a", &mut 3, 1).unwrap();
    let data = ar.to_binary();

    let mut ar = LoadArchive::new();
    assert_eq!(ar.version(), -1);
    assert_eq!(ar.parse_binary(b"version=5;"), Err(Error::BadFile));
    assert_eq!(ar.version(), -1);
    // A file that is cut off behind the version is not noticed.
    ar.parse_binary(&data[..data.len() - 5]).unwrap();
    assert_eq!(ar.version(), 5);
    ar.parse_binary(&data).unwrap();
    assert_eq!(ar.file().root().find("a").unwrap().int(), 3);
    assert_eq!(ar.load_binary(b"missing", &Disk(HashMap::new())), Err(Error::FileNotFound));
    assert_eq!(ar.error_context(), b"missing.missing");
}

#[test]
fn saving_into_a_file_keeps_the_rest() {
    let files =
        Disk(HashMap::from([("old", b"version=1; other=5; a=1; b=1; class C { x=1; };".to_vec())]));
    let mut ar = SaveArchive::with(ParamFile::new(), 7);
    ar.parse(b"old", &files).unwrap();
    {
        let none = &mut ();
        let mut ar = ar.archive(none);
        ar.value("a", &mut 2, 1).unwrap();
        // The old value stays.
        ar.value_or("b", &mut 0, 1, 0).unwrap();
    }
    let root = ar.file().root();
    let int = |name: &str| root.find(name).unwrap().int();
    assert_eq!([int("version"), int("other"), int("a"), int("b")], [7, 5, 2, 1]);
}

#[test]
fn arrays_are_not_added_to_read_only_classes() {
    // C++ crashes.
    let files = Disk(HashMap::from([("old", b"class C { access=2; a=1; };".to_vec())]));
    let mut ar = SaveArchive::new(7);
    ar.parse(b"old", &files).unwrap();
    let before = ar.to_text();
    let mut class = With(|ar: &mut Archive<'_>| {
        ar.value("vector", &mut [1.0; 3], 1)?;
        ar.array("array", &mut vec![1, 2], 1)?;
        ar.color("color", &mut [1.0; 4], 1)
    });
    ar.archive(&mut ()).class("C", &mut class, 1).unwrap();
    assert_eq!(ar.to_text(), before);
}

#[test]
fn binary_vectors() {
    let vectors = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0], [10.0, 11.0, 12.0]];
    let mut out = OutStream::new();
    save_vectors(&mut out, &vectors);
    let read = |size: usize| {
        let mut f = BinLoader::new(InStream::new(&out.as_bytes()[..size]));
        load_matrix4(&mut f)
    };
    let matrix = read(48);
    assert_eq!([matrix.aside, matrix.up, matrix.dir, matrix.position], vectors);
    assert_eq!(read(47), Matrix4::IDENTITY);
}

#[test]
fn error_names() {
    assert_eq!(Error::NoEntry.to_string(), "No entry");
    assert_eq!(Error::DiskFull.to_string(), "No such file");
    assert_eq!(Error::NoAddOn.to_string(), "Unknown error");
}
