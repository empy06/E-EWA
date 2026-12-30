use std::path::{Path, PathBuf};
use std::rc::Rc;

use poseidon_core::text::until_nul;
use poseidon_core::{BinLoader, InStream, Keyed, OutStream, StringMap};
use poseidon_formats::archive::{
    load_matrix3, load_matrix4, load_vector, save_vectors, Archive, Color, EnumNames, Error,
    LoadArchive, Matrix4, Object, Pass, Reference, Result, SaveArchive, Serialize, Time, TimeSec,
    Vector3,
};
use poseidon_formats::paramfile::{Files, ParamFile, Sound};

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

/// Load a file twice into the same structures.
pub const LOAD: Op =
    Op { name: "archive_load", extension: "arc", seeds: files, prepare: write_parts, run: load };
/// Load, save, and load and save the result.
pub const SAVE: Op =
    Op { name: "archive_save", extension: "arc", seeds: files, prepare: write_parts, run: save };
/// Save into an existing file.
pub const UPDATE: Op = Op {
    name: "archive_update",
    extension: "arc",
    seeds: updates,
    prepare: write_parts,
    run: update,
};
/// Vectors and matrices in binary streams.
pub const BINARY: Op =
    Op { name: "archive_binary", extension: "bin", seeds: raw, prepare: no_setup, run: binary };

// An input starts with a description of the structures, which both sides interpret, so that
// damage also reaches types, versions and defaults. After that come the file to load and, for
// `UPDATE`, the one to save into.

const SPLIT: &[u8] = b"\n====\n";

/// `@ now version keep-going`, then for each type `type name` and its fields:
/// `kind name min-version default child`. Only the last can contain spaces.
struct Schema {
    types: Vec<Type>,
    now: i32,
    version: i32,
    keep_going: bool,
}

struct Type {
    name: Vec<u8>,
    fields: Vec<Field>,
}

struct Field {
    kind: u8,
    name: Vec<u8>,
    min_version: i32,
    default: Option<Vec<u8>>,
    child: Vec<u8>,
    child_type: usize,
}

const MAX_SAVED: usize = 20_000;

const KINDS: &[u8] = b"bicfstTvemkE1234VCSIDMoqOArlwRLWPHN";

fn number(text: &[u8]) -> i32 {
    let digits = text.strip_prefix(b"-").unwrap_or(text);
    let value = digits
        .iter()
        .take(9)
        .take_while(|c| c.is_ascii_digit())
        .fold(0, |n, c| n * 10 + i32::from(c - b'0'));
    if digits.len() < text.len() {
        -value
    } else {
        value
    }
}

fn split(data: &[u8]) -> (&[u8], &[u8]) {
    match data.windows(SPLIT.len()).position(|w| w == SPLIT) {
        Some(at) => (&data[..at], &data[at + SPLIT.len()..]),
        None => (data, b""),
    }
}

impl Schema {
    fn parse(data: &[u8]) -> Self {
        let mut schema = Self { types: Vec::new(), now: 0, version: 0, keep_going: false };
        for line in split(data).0.split(|&c| c == b'\n') {
            let mut fields = until_nul(line).splitn(5, |&c| c == b' ');
            let mut next = || fields.next().unwrap_or_default();
            match next() {
                b"@" => {
                    schema.now = number(next()).abs();
                    schema.version = number(next());
                    schema.keep_going = number(next()) != 0;
                }
                b"type" if schema.types.len() < 100 => {
                    schema.types.push(Type { name: next().to_vec(), fields: Vec::new() });
                }
                &[kind] if KINDS.contains(&kind) => {
                    let Some(current) = schema.types.last_mut() else { continue };
                    if current.fields.len() < 100 {
                        current.fields.push(Field {
                            kind,
                            name: next().to_vec(),
                            min_version: number(next()),
                            default: Some(next())
                                .filter(|d| !matches!(*d, b"" | b"-"))
                                .map(Vec::from),
                            child: next().to_vec(),
                            child_type: 0,
                        });
                    }
                }
                _ => {}
            }
        }
        if schema.types.is_empty() {
            schema.types.push(Type { name: Vec::new(), fields: Vec::new() });
        }
        let names: Vec<_> = schema.types.iter().map(|t| t.name.clone()).collect();
        for field in schema.types.iter_mut().flat_map(|t| &mut t.fields) {
            field.child_type = names.iter().position(|name| *name == field.child).unwrap_or(0);
        }
        schema
    }
}

struct Context {
    schema: Rc<Schema>,
    /// The type of the next node.
    current: usize,
    objects: Vec<i32>,
    errors: Vec<(i64, Vec<u8>)>,
    depth: usize,
    /// The number that was serialized in this pass.
    fields: usize,
}

impl Context {
    fn new(schema: &Rc<Schema>) -> Self {
        let schema = Rc::clone(schema);
        Self { schema, current: 0, objects: Vec::new(), errors: Vec::new(), depth: 0, fields: 0 }
    }
}

type Ar<'a> = Archive<'a, Context>;

#[derive(Clone, Copy, PartialEq)]
struct Level(i32);

impl EnumNames for Level {
    const NAMES: &'static [(&'static str, Self)] = &[
        ("NONE", Self(0)),
        ("Arcade", Self(1)),
        ("NORMAL", Self(2)),
        ("TRAINING", Self(1)),
        ("west side", Self(5)),
    ];
}

/// Handles to objects by id. Links that are `WEAK` become null when the object is deleted.
struct Handle<const WEAK: bool>(i32);

impl<const WEAK: bool> Reference<Context> for Handle<WEAK> {
    fn save(&self, ar: &mut Ar<'_>) -> Result {
        let mut id = self.0;
        ar.value("id", &mut id, 1)?;
        if id == 15 {
            return Err(Error::DiskFull);
        }
        Ok(())
    }

    fn load(ar: &mut Ar<'_>) -> Option<Self> {
        let mut id = -1;
        ar.value("id", &mut id, 1).ok()?;
        // The oracle has an object of another class for 17.
        (id != 17 && ar.context().objects.contains(&id)).then_some(Self(id))
    }

    fn exists(&self, context: &Context) -> bool {
        !WEAK || context.objects.contains(&self.0)
    }
}

struct Thing {
    id: i32,
    node: Node,
}

impl Serialize<Context> for Thing {
    fn serialize(&mut self, ar: &mut Ar<'_>) -> Result {
        self.node.serialize(ar)
    }
}

impl Object<Context> for Thing {
    fn create(ar: &mut Ar<'_>) -> Option<Self> {
        let mut id = -1;
        // A missing id is no error here.
        let _ignored = ar.value("id", &mut id, 1);
        match id {
            13 => return None,
            14 => ar.set_pass(Pass::Second),
            _ => {}
        }
        ar.context().objects.push(id);
        Some(Self { id, node: Node::default() })
    }
}

enum Data {
    Bool(bool),
    Int(i32),
    Byte(u8),
    Float(f32),
    Text(Vec<u8>),
    Time(Time),
    Seconds(TimeSec),
    Vector(Vector3),
    Enum(Level),
    Matrix(Matrix4),
    Color(Color),
    Bools(Vec<bool>),
    Ints(Vec<i32>),
    Floats(Vec<f32>),
    Texts(Vec<Vec<u8>>),
    Vectors(Vec<Vector3>),
    Class(Node),
    Sound(Sound),
    Items(Vec<Node>),
    Map(StringMap<Node>),
    Object(Option<Thing>),
    Objects(Vec<Option<Thing>>),
    Strong(Option<Handle<false>>),
    Weak(Option<Handle<true>>),
    AllStrong(Vec<Option<Handle<false>>>),
    AllWeak(Vec<Option<Handle<true>>>),
}

impl Data {
    fn new(kind: u8) -> Self {
        match kind {
            b'b' | b'H' => Self::Bool(true),
            b'c' => Self::Byte(77),
            b'f' => Self::Float(7.5),
            b's' => Self::Text(b"init".to_vec()),
            b't' => Self::Time(Time(7000)),
            b'T' => Self::Seconds(TimeSec(7)),
            b'v' => Self::Vector([7.0; 3]),
            b'e' => Self::Enum(Level(2)),
            b'm' => Self::Matrix(Matrix4::IDENTITY),
            b'k' => Self::Color([7.0; 4]),
            b'1' => Self::Bools(vec![true]),
            b'2' => Self::Ints(vec![77]),
            b'3' => Self::Floats(vec![7.5]),
            b'4' => Self::Texts(vec![b"init".to_vec()]),
            b'V' => Self::Vectors(vec![[7.0; 3]]),
            b'C' | b'P' => Self::Class(Node::default()),
            b'S' => Self::Sound(Sound {
                name: b"init".to_vec(),
                volume: 1.0,
                frequency: 2.0,
                volume_random: 3.0,
                frequency_random: 4.0,
            }),
            b'I' | b'D' => Self::Items(Vec::new()),
            b'M' => Self::Map(StringMap::new()),
            b'o' | b'q' => Self::Object(None),
            b'O' | b'A' => Self::Objects(Vec::new()),
            b'r' => Self::Strong(None),
            b'l' | b'w' => Self::Weak(None),
            b'R' => Self::AllStrong(Vec::new()),
            b'L' | b'W' => Self::AllWeak(Vec::new()),
            // Also `E` and `N`.
            _ => Self::Int(77),
        }
    }

    fn serialize(&mut self, field: &Field, ar: &mut Ar<'_>) -> Result {
        if ar.is_saving() {
            // A damaged count can give millions of items, and each becomes a class.
            match self {
                Self::Vectors(values) => values.truncate(MAX_SAVED),
                Self::Items(values) => values.truncate(MAX_SAVED),
                Self::Objects(values) => values.truncate(MAX_SAVED),
                Self::AllStrong(values) => values.truncate(MAX_SAVED),
                Self::AllWeak(values) => values.truncate(MAX_SAVED),
                _ => {}
            }
        }
        let (name, min) = (&field.name, field.min_version);
        let default = field.default.as_deref();
        let n = default.map(number);
        let unit = n.unwrap_or_default() as f32 / 8.0;
        /// A value, with or without a default.
        macro_rules! value {
            ($value:expr, $default:expr) => {
                match n {
                    None => ar.value(name, $value, min),
                    Some(_) => ar.value_or(name, $value, min, $default),
                }
            };
        }
        match self {
            Self::Bool(value) if field.kind == b'H' => {
                if ar.is_loading() {
                    *value = ar.has(name);
                }
                Ok(())
            }
            Self::Int(value) if field.kind == b'E' => {
                let list = field.child.split(|&c| c == b',').take_while(|name| !name.is_empty());
                let names: Vec<(&[u8], i32)> = list.zip(0..).collect();
                ar.enum_by_names(name, value, min, &names)
            }
            Self::Int(value) if field.kind == b'N' => {
                *value = ar.now().0;
                value!(value, n.unwrap_or_default())?;
                ar.set_now(Time(value.saturating_abs()));
                Ok(())
            }
            Self::Class(node) if field.kind == b'P' => {
                if ar.is_first_pass() {
                    return Ok(());
                }
                let Some(mut ar) = ar.subclass(name) else { return Ok(()) };
                ar.set_pass(Pass::First);
                node.serialize(&mut ar)
            }
            Self::Bool(value) => value!(value, n != Some(0)),
            Self::Int(value) => value!(value, n.unwrap_or_default()),
            Self::Byte(value) => value!(value, n.unwrap_or_default() as u8),
            Self::Float(value) => value!(value, unit),
            Self::Text(value) => {
                value!(value, default.filter(|&d| d != b"~").unwrap_or_default().to_vec())
            }
            Self::Time(value) => value!(value, Time(n.unwrap_or_default())),
            Self::Seconds(value) => value!(value, TimeSec(n.unwrap_or_default() as i16)),
            Self::Vector(value) => value!(value, [unit, unit + 1.0, unit + 2.0]),
            Self::Enum(value) => match n {
                None => ar.enum_value(name, value, min),
                Some(n) => ar.enum_value_or(name, value, min, Level(n)),
            },
            Self::Matrix(value) => match n {
                None => ar.matrix(name, value, min),
                Some(_) => ar.matrix_or(name, value, min, Matrix4::IDENTITY),
            },
            Self::Color(value) => match n {
                None => ar.color(name, value, min),
                Some(_) => ar.color_or(name, value, min, [unit, 0.0, 0.0, 1.0]),
            },
            Self::Bools(values) => ar.array(name, values, min),
            Self::Ints(values) => ar.array(name, values, min),
            Self::Floats(values) => ar.array(name, values, min),
            Self::Texts(values) => ar.array(name, values, min),
            Self::Vectors(values) => ar.vectors(name, values, min),
            Self::Sound(value) => ar.class(name, value, min),
            Self::Class(value) => ar.class(name, value, min),
            Self::Items(values) if field.kind == b'D' => ar.items_or_default(name, values, min),
            Self::Items(values) => ar.items(name, values, min),
            Self::Map(map) => ar.map(name, map, min),
            Self::Object(value) => ar.object(name, value, min),
            Self::Objects(values) => ar.objects(name, values, min),
            Self::Strong(value) => ar.reference(name, value, min),
            Self::Weak(value) => ar.reference(name, value, min),
            Self::AllStrong(values) => ar.references(name, values, min),
            Self::AllWeak(values) => ar.references(name, values, min),
        }
    }

    fn dump(&self, out: &mut Dump) {
        fn list<T>(out: &mut Dump, values: &[T], dump: impl Fn(&T, &mut Dump)) {
            out.int("size", values.len() as i64);
            values.iter().take(500).for_each(|value| dump(value, out));
        }
        let id = |id: Option<i32>, out: &mut Dump| out.int("id", id.unwrap_or(-1));
        let thing = |thing: &Option<Thing>, out: &mut Dump| match thing {
            None => out.int("null", 1),
            Some(thing) => {
                out.int("object", thing.id);
                thing.node.dump(out);
            }
        };
        match self {
            Self::Bool(value) => out.int("bool", *value),
            Self::Int(value) => out.int("int", *value),
            Self::Byte(value) => out.int("byte", *value),
            Self::Float(value) => out.float("float", *value),
            Self::Text(value) => out.text("text", value),
            Self::Time(value) => out.int("time", value.0),
            Self::Seconds(value) => out.int("seconds", value.0),
            Self::Vector(value) => out.floats("vector", value),
            Self::Enum(value) => out.int("enum", value.0),
            Self::Matrix(m) => {
                for column in [m.aside, m.up, m.dir, m.position] {
                    out.floats("matrix", &column);
                }
            }
            Self::Color(value) => out.floats("color", value),
            Self::Bools(values) => list(out, values, |v, out| out.int("bool", *v)),
            Self::Ints(values) => list(out, values, |v, out| out.int("int", *v)),
            Self::Floats(values) => list(out, values, |v, out| out.float("float", *v)),
            Self::Texts(values) => list(out, values, |v, out| out.text("text", v)),
            Self::Vectors(values) => list(out, values, |v, out| out.floats("vector", v)),
            Self::Class(node) => node.dump(out),
            Self::Sound(sound) => {
                out.text("sound", &sound.name);
                out.floats(
                    "sound",
                    &[sound.volume, sound.frequency, sound.volume_random, sound.frequency_random],
                );
            }
            Self::Items(values) => list(out, values, Node::dump),
            Self::Map(map) => {
                out.int("size", map.len() as i64);
                map.iter().for_each(|node| node.dump(out));
            }
            Self::Object(value) => thing(value, out),
            Self::Objects(values) => list(out, values, thing),
            Self::Strong(value) => id(value.as_ref().map(|v| v.0), out),
            Self::Weak(value) => id(value.as_ref().map(|v| v.0), out),
            Self::AllStrong(values) => list(out, values, |v, out| id(v.as_ref().map(|v| v.0), out)),
            Self::AllWeak(values) => list(out, values, |v, out| id(v.as_ref().map(|v| v.0), out)),
        }
    }
}

/// A structure with the fields of a [`Type`], once it was loaded or saved.
#[derive(Default)]
struct Node {
    data: Vec<Data>,
    /// How often it got default values: 1 for the first pass, 10 for the second.
    defaults: u32,
}

impl Keyed for Node {
    fn key(&self) -> &[u8] {
        let texts = self.data.iter().filter_map(|data| match data {
            Data::Text(text) => Some(text.as_slice()),
            _ => None,
        });
        texts.take(1).next().unwrap_or_default()
    }
}

impl Serialize<Context> for Node {
    fn serialize(&mut self, ar: &mut Ar<'_>) -> Result {
        let context = ar.context();
        let (current, schema) = (context.current, Rc::clone(&context.schema));
        context.fields += 1 + schema.types[current].fields.len();
        // Types can contain themselves, so a damaged one can grow without end.
        if context.depth > 40 || context.fields > 100_000 {
            return Err(Error::Unknown);
        }
        context.depth += 1;
        let fields = &schema.types[current].fields;
        if self.data.is_empty() {
            self.data = fields.iter().map(|field| Data::new(field.kind)).collect();
        }
        let mut result = Ok(());
        for (field, data) in fields.iter().zip(&mut self.data) {
            ar.context().current = field.child_type;
            result = data.serialize(field, ar);
            if let Err(error) = result {
                if !schema.keep_going {
                    break;
                }
                let place = ar.error_context().to_vec();
                ar.context().errors.push((code(error), place));
                result = Ok(());
            }
        }
        let context = ar.context();
        context.depth -= 1;
        context.current = current;
        result
    }

    fn is_default(&self, _: &Ar<'_>) -> bool {
        matches!(self.data.first(), None | Some(Data::Int(0)))
    }

    fn load_default(&mut self, list: &mut Ar<'_>) {
        self.defaults += if list.is_first_pass() { 1 } else { 10 };
    }
}

impl Node {
    fn dump(&self, out: &mut Dump) {
        out.int("node", self.defaults);
        self.data.iter().for_each(|data| data.dump(out));
        out.int("end", 0);
    }
}

/// The number of `LSError`.
const fn code(error: Error) -> i64 {
    match error {
        Error::FileNotFound => 1,
        Error::BadFile => 2,
        Error::Structure => 3,
        Error::UnsupportedFormat => 4,
        Error::VersionTooNew => 5,
        Error::VersionTooOld => 6,
        Error::DiskFull => 7,
        Error::AccessDenied => 8,
        Error::DiskError => 9,
        Error::NoEntry => 10,
        Error::NoAddOn => 11,
        Error::Unknown => 12,
    }
}

fn dump_result(result: Result, place: &[u8], context: &mut Context, out: &mut Dump) {
    out.int("result", result.map_or_else(code, |()| 0));
    out.text("name", result.err().map_or_else(String::new, |e| e.to_string()).as_bytes());
    out.text("context", place);
    out.int("errors", context.errors.len() as i64);
    for (code, place) in context.errors.drain(..).take(100) {
        out.int("error", code);
        out.text("at", &place);
    }
}

struct Disk;

impl Files for Disk {
    fn read(&self, name: &[u8]) -> Option<Vec<u8>> {
        std::fs::read(std::str::from_utf8(name).ok()?).ok()
    }
}

fn part(input: &Path, suffix: &str) -> PathBuf {
    let mut path = input.as_os_str().to_owned();
    path.push(suffix);
    path.into()
}

fn write_parts(input: &Path, data: &[u8]) -> anyhow::Result<()> {
    let (first, second) = split(split(data).1);
    for (suffix, data) in [(".a", first), (".b", second)] {
        // An empty part is a missing file.
        if !data.is_empty() {
            std::fs::write(part(input, suffix), data)?;
        }
    }
    Ok(())
}

/// `LoadBin`, or else `Load`.
fn open(input: &Path, schema: &Schema, out: &mut Dump) -> LoadArchive {
    let mut ar = LoadArchive::new();
    ar.set_max_missing_items(MAX_MISSING_ITEMS);
    ar.set_now(Time(schema.now));
    let path = part(input, ".a");
    let name = path.as_os_str().as_encoded_bytes();
    let loaded = ar.load_binary(name, &Disk);
    out.int("binary", loaded.is_ok());
    out.int("version", ar.version());
    out.text("context", ar.error_context());
    if loaded.is_err() {
        let loaded = ar.load(name, &Disk);
        out.int("text", loaded.map_or_else(code, |_| 0));
        out.int("version", ar.version());
        out.text("context", ar.error_context());
    }
    ar
}

fn run_pass(ar: &mut LoadArchive, pass: Pass, node: &mut Node, context: &mut Context) -> Result {
    context.fields = 0;
    node.serialize(&mut ar.archive(pass, context))
}

fn load(input: &Path, data: &[u8], out: &mut Dump) {
    let schema = Rc::new(Schema::parse(data));
    let mut context = Context::new(&schema);
    let mut ar = open(input, &schema, out);
    let mut node = Node::default();
    for pass in [Pass::First, Pass::Second, Pass::First] {
        let result = run_pass(&mut ar, pass, &mut node, &mut context);
        dump_result(result, ar.error_context(), &mut context, out);
        out.int("now", ar.now().0);
        node.dump(out);
        if stop(&ar, out) {
            return;
        }
    }
}

/// Load the first file quietly.
fn loaded(input: &Path, schema: &Rc<Schema>) -> (Node, Context, LoadArchive) {
    let mut context = Context::new(schema);
    let mut ar = open(input, schema, &mut Dump::default());
    let mut node = Node::default();
    let _ignored = run_pass(&mut ar, Pass::First, &mut node, &mut context);
    let _ignored = run_pass(&mut ar, Pass::Second, &mut node, &mut context);
    context.errors.clear();
    // Links to a deleted object.
    context.objects.retain(|id| *id != 16);
    (node, context, ar)
}

/// Loading can need minutes and all memory if a file says it has millions of items. So both sides
/// give up well before the limit of the Rust code, with this as the only result.
const MAX_MISSING_ITEMS: usize = 1 << 22;

fn stop(ar: &LoadArchive, out: &mut Dump) -> bool {
    if ar.has_too_many_items() {
        *out = Dump::default();
        out.int("too many items", 1);
    }
    ar.has_too_many_items()
}

fn dump_saved(
    ar: &mut SaveArchive,
    node: &mut Node,
    context: &mut Context,
    out: &mut Dump,
) -> Vec<u8> {
    context.fields = 0;
    let result = node.serialize(&mut ar.archive(context));
    dump_result(result, ar.error_context(), context, out);
    out.blob("text", &ar.to_text());
    let binary = ar.to_binary();
    out.blob("binary", &binary);
    binary
}

fn save(input: &Path, data: &[u8], out: &mut Dump) {
    let schema = Rc::new(Schema::parse(data));
    let (mut node, mut context, ar) = loaded(input, &schema);
    if stop(&ar, out) {
        return;
    }
    let now = ar.now();
    let mut ar = SaveArchive::new(schema.version);
    ar.set_now(now);
    let binary = dump_saved(&mut ar, &mut node, &mut context, out);

    // Its own output.
    let mut ar = LoadArchive::new();
    ar.set_max_missing_items(MAX_MISSING_ITEMS);
    ar.set_now(now);
    out.int("loaded", ar.parse_binary(&binary).is_ok());
    let mut node = Node::default();
    context.objects.clear();
    for pass in [Pass::First, Pass::Second] {
        let result = run_pass(&mut ar, pass, &mut node, &mut context);
        dump_result(result, ar.error_context(), &mut context, out);
    }
    if stop(&ar, out) {
        return;
    }
    node.dump(out);
    let now = ar.now();
    let mut ar = SaveArchive::new(schema.version);
    ar.set_now(now);
    dump_saved(&mut ar, &mut node, &mut context, out);
}

fn update(input: &Path, data: &[u8], out: &mut Dump) {
    let schema = Rc::new(Schema::parse(data));
    let (mut node, mut context, ar) = loaded(input, &schema);
    if stop(&ar, out) {
        return;
    }
    let now = ar.now();
    let mut ar = SaveArchive::with(ParamFile::new(), schema.version);
    ar.set_now(now);
    let path = part(input, ".b");
    let name = path.as_os_str().as_encoded_bytes();
    let parsed = ar.parse_binary(name, &Disk).is_ok();
    out.int("binary", parsed);
    if !parsed {
        out.int("text", ar.parse(name, &Disk).is_ok());
    }
    dump_saved(&mut ar, &mut node, &mut context, out);
}

fn binary(_: &Path, data: &[u8], out: &mut Dump) {
    let mut saved = OutStream::new();
    for start in [0, 4, 52, 88] {
        let mut f = BinLoader::new(InStream::new(data.get(start..).unwrap_or_default()));
        let matrix = load_matrix4(&mut f);
        out.int("error", f.stream.fail());
        let columns = [matrix.aside, matrix.up, matrix.dir, matrix.position];
        let rotation = load_matrix3(&mut f);
        out.int("error", f.stream.fail());
        let vector = load_vector(&mut f);
        let failed = f.stream.fail();
        out.int("error", failed);
        for column in columns.iter().chain(&rotation) {
            out.floats("matrix", column);
        }
        if !failed {
            out.floats("vector", &vector);
            save_vectors(&mut saved, &[vector]);
        }
        save_vectors(&mut saved, &rotation);
        save_vectors(&mut saved, &columns);
    }
    out.blob("saved", saved.as_bytes());
}

/// What `ArcadeTemplate` stores in a mission, more or less.
const MISSION: &str = "@ 0 11 0
type File
C Mission 1 - Template
C Intro 1 - Template
o OutroWin 1 - Template
o OutroLoose 1 - Template
type Template
i randomSeed 1 0
4 addOns 5
C Intel 1 - Intel
I Groups 1 - Group
I Vehicles 1 - Vehicle
type Intel
s briefingName 1 ~
f startWeather 1 4
i year 7 1985
type Group
e side 1 0
I Vehicles 1 - Vehicle
I Waypoints 1 - Waypoint
type Vehicle
v position 1
i id 1 0
E side 1 - EAST,WEST,GUER,CIV,LOGIC,EMPTY
s vehicle 1
s player 1 ~
b leader 1 0
f skill 1 4
f azimut 1 0
s special 2 FORM
2 synchronizations 1
type Waypoint
v position 1
C Effects 1 - Effects
type Effects
s sound 1 ~
";

/// A field of every kind with three combinations of version and default, and types for those
/// that need one.
fn every_kind(kinds: &[u8]) -> String {
    let mut schema = String::from("type File\n");
    for &kind in kinds {
        let kind = char::from(kind);
        let child = if kind == 'E' { "x,west side,3" } else { "Item" };
        for (i, rest) in ["1 -", "1 3", "5 0", "0 -"].iter().enumerate() {
            schema += &format!("{kind} {kind}{i} {rest} {child}\n");
        }
    }
    schema + "type Item\ni n 1 0\ns name 1 ~\nr ref 1\nt time 1 0\nI Items 1 - Item\nl link 1\nw soft 1\n"
}

/// Ways to fill the entry of a field, right or wrong for its kind. `@` is the name.
const FORMS: &[&str] = &[
    "",
    "@=3;",
    "@=0;",
    "@=-61.585;",
    "@=\"west side\";",
    "@=\"ARCADE\";",
    "@=\"\";",
    "@=300;",
    "@=1e30;",
    "@=nan;",
    "@[]={};",
    "@[]={1,\"2\",0.5};",
    "@[]={1,2,3,4};",
    "@[]={0.1,\"x\",{7},-1,300};",
    "class @ {};",
    "class @ { n=5; name=\"a\"; time=2; id=3; pos[]={1,2,3}; dir[]={4,5,6}; up[]={7,8,9}; aside[]={0,1,0}; vol=1; freq=2; volRnd=0.5; freqRnd=0.25; items=0; };",
    "class @ { id=4; name=\"b\"; pos[]={1,2,3}; dir[]={4,5}; vol=1; items=2; vector0[]={1,2,3}; vector1[]={4,5,6}; };",
    "class @ { items=3; vector0[]={1,2,3}; vector1[]={4,5}; vector2[]={7,8,9}; class Item0 { n=1; name=\"one\"; id=1; class ref { id=1; }; class link { id=2; }; class soft { id=1; }; }; class Item1 { n=2; name=\"two\"; id=2; class ref { id=9; }; }; class Item2 { n=3; name=\"three\"; id=3; time=-5.5; class Items { items=1; class Item0 { n=8; }; }; }; };",
    "class @ { items=4; class Item0 { id=1; name=\"b\"; }; class Item2 { n=2; id=2; name=\"a\"; }; Item3=5; };",
    "class @ { items=2; class Item0 { id=13; name=\"x\"; }; class Item1 { id=14; n=6; name=\"x\"; class ref { id=14; }; }; };",
    "class @ { items=3; class Item0 { id=15; }; class Item1 { id=16; class link { id=16; }; class soft { id=16; }; class ref { id=16; }; }; class Item2 { id=17; class link { id=17; }; }; };",
    "class @ { id=16; class ref { id=16; }; class link { id=16; }; };",
    "class @ { id=15; class ref { id=15; }; };",
    "class @ { id=14; n=4; class ref { id=14; }; };",
    "class @ { id=13; };",
    "class @ { id=17; class link { id=17; }; };",
    "class @ { class Item0 { id=1; }; };",
    "class @ { items=-2; class Item0 { id=1; }; };",
    "class @ { items=\"2\"; class Item0 { id=1; name=\"$STR_A\"; }; Item1[]={1}; };",
    "class @ { items=5000000; class Item0 { id=1; }; };",
    "class @ { items=2000; class Item1999 { id=1; n=1; }; };",
    "class @ { items[]={1}; class Item0 { id=1; }; };",
];

fn text_file(version: &str, kinds: &[u8], form: &str) -> String {
    let mut text = format!("version={version};\n");
    for &kind in kinds {
        for i in 0..4 {
            text += &form.replace('@', &format!("{}{i}", char::from(kind)));
            text.push('\n');
        }
    }
    text
}

fn join(parts: &[&[u8]]) -> Vec<u8> {
    parts.join(SPLIT)
}

fn to_binary(text: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut file = ParamFile::new();
    file.parse(text)?;
    Ok(file.to_binary())
}

/// Structures and a file that fits them.
fn files() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = Vec::new();
    let world = include_bytes!("archive_world.txt");
    let save = &fixtures("savegame", &["fps"])?[0];
    seeds.push(join(&[world, save]));
    for dir in ["missions/Tank.Intro", "mission_smoke/coop_scenario.abel"] {
        let mission = &fixtures(dir, &["sqm"])?[0];
        seeds.push(join(&[MISSION.as_bytes(), mission]));
        seeds.push(join(&[MISSION.replace("11 0", "3 1").as_bytes(), mission]));
        seeds.push(join(&[MISSION.as_bytes(), &to_binary(mission)?]));
    }

    let every = every_kind(KINDS);
    for (i, form) in FORMS.iter().enumerate() {
        // Mostly version 7, and versions between those of the fields.
        let version = ["7", "7", "3", "0", "7.9"][i % 5];
        for version in [version, "7"] {
            let header = format!("@ {} {} 1\n", i * 1000, [7, 2, 0][i % 3]);
            let text = text_file(version, KINDS, form);
            let data = if i % 2 == 0 { to_binary(text.as_bytes())? } else { text.into() };
            seeds.push(join(&[(header + &every).as_bytes(), &data]));
        }
    }
    // Each kind alone, stopping at the first error, with entries that suit most of them.
    for &kind in KINDS {
        let header = format!("@ 12345 7 0\n{}", every_kind(&[kind]));
        for form in [FORMS[17], FORMS[18]] {
            seeds.push(join(&[header.as_bytes(), text_file("7", &[kind], form).as_bytes()]));
        }
    }
    // Damage and odd versions outside of the fields.
    let good = text_file("7", b"bis", FORMS[1]);
    let binary = to_binary(good.as_bytes())?;
    for data in [
        &b""[..],
        b"nothing=1;",
        b"version=\"7\";",
        b"class version {}; b0=1;",
        b"version[]={7}; i0=2;",
        b"version=-1; i1=5;",
        b"version=2147483647; i2=5;",
        b"\0raP",
        &binary,
        &binary[..binary.len() - 6],
        &binary[..binary.len() / 2],
        &[&binary[..], b"tail"].concat(),
    ] {
        seeds.push(join(&[format!("@ 5 9 1\n{}", every_kind(b"bis")).as_bytes(), data]));
    }
    // Maps: larger than the first table, and in an order that is not that of the table.
    for (count, factor) in [(20, 7), (480, 1), (700, 1), (700, 11)] {
        let mut text = format!("version=7; class Objects {{ items={count};\n");
        for i in 0..count {
            text += &format!("class Item{i} {{ id={i}; }};\n");
        }
        text += &format!("}};\nclass Map {{ items={count};\n");
        for i in 0..count {
            let name = i * factor % count;
            text += &format!("class Item{i} {{ name=\"n{name}\"; class ref {{ id={i}; }}; }};\n");
        }
        text += "};";
        let schema = "@ 0 7 0\ntype File\nO Objects 1 - Thing\nM Map 1 - Item\ntype Thing\ntype Item\ns name 1\nr ref 1\n";
        seeds.push(join(&[schema.as_bytes(), text.as_bytes()]));
    }
    // Times at the limits of the types, saved from another time than loaded.
    let times = "version=1; t0=2147483.5; t1=-1e18; t2=1e18; t3=9.3e15; t4=9.2e15; t5=-9.3e15; t6=1e-4; t7=-0.0005; T0=32767; T1=33000; T2=-1e9; T3=1e20; T4=0.9999; T5=-0.9999; T6=inf; T7=-inf;";
    for now in [0, 1, 1585, 999_999_999] {
        let mut schema = format!("@ {now} 1 1\ntype File\n");
        for i in 0..8 {
            schema += &format!("t t{i} 1\nT T{i} 1\n");
        }
        schema += "N now 1 5\nt late 1 0\n";
        seeds.push(join(&[schema.as_bytes(), times.as_bytes()]));
        seeds.push(join(&[schema.as_bytes(), format!("{times} now=77777; late=1;").as_bytes()]));
    }
    Ok(seeds)
}

fn updates() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = Vec::new();
    let every = every_kind(KINDS);
    let schema = format!("@ 1000 7 1\n{every}");
    let defaults = text_file("7", KINDS, "");
    let values = text_file("7", KINDS, FORMS[17]);
    for (i, form) in FORMS.iter().enumerate() {
        let old = text_file("5", KINDS, form);
        let old = if i % 2 == 0 { to_binary(old.as_bytes())? } else { old.into() };
        for new in [&defaults, &values] {
            seeds.push(join(&[schema.as_bytes(), new.as_bytes(), &old]));
        }
    }
    let old = "b1=0; other=5; class Keep { x=1; }; class C0 { n=5; extra=1; }; class I0 { items=9; class Item8 { n=1; }; };";
    seeds.push(join(&[schema.as_bytes(), values.as_bytes(), old.as_bytes()]));
    // Entries of a class that must not be changed.
    let simple = every_kind(b"biesC");
    let new = text_file("7", b"biesC", FORMS[1]);
    for access in ["access=3;", "access=2;", "access=1;", "class C0 { access=3; n=1; };", ""] {
        let old = format!("{access} b0=0; i0=1;");
        seeds.push(join(&[
            format!("@ 0 7 1\n{simple}").as_bytes(),
            new.as_bytes(),
            old.as_bytes(),
        ]));
    }
    // No old file, and an old file with nothing to save.
    seeds.push(join(&[schema.as_bytes(), values.as_bytes()]));
    seeds.push(join(&[b"@ 0 3 0\ntype File", b"version=1;", b"version=\"x\"; a=1;"]));
    // Around a real mission.
    let mission = &fixtures("missions/Tank.Intro", &["sqm"])?[0];
    let other = &fixtures("mission_smoke/coop_scenario.abel", &["sqm"])?[0];
    seeds.push(join(&[MISSION.as_bytes(), mission, other]));
    seeds.push(join(&[MISSION.as_bytes(), other, &to_binary(mission)?]));
    Ok(seeds)
}

fn raw() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut rng = Rng::new(9);
    Ok([0, 3, 4, 11, 12, 35, 36, 47, 48, 52, 60, 88, 96, 100, 148, 184, 188, 300]
        .iter()
        .map(|&size| (0..size).map(|_| rng.next() as u8).collect())
        .collect())
}
