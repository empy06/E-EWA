use std::path::Path;

use poseidon_net::message::*;

use super::single::text_of;
use super::{hex, hex_float, hex_matrix, hex_vector, note, note_problems, plain, Script};
use crate::dump::Dump;

/// What `message_formats` says about `GMsgFormats`.
const GAME: &str = include_str!("formats.txt");

/// `NMTMessages`
const MESSAGES: i32 = 3;

/// `NMTMagazine`
const MAGAZINE: usize = 108;

pub fn formats(_: &Path, _: &[u8], out: &mut Dump) {
    for line in GAME.lines() {
        let text = line.strip_prefix("format=\"").and_then(|line| line.strip_suffix('"'));
        out.text("format", text.expect("a format").as_bytes());
    }
}

/// An item of a format. `nested` is the type of the message in it.
#[derive(Clone, Copy)]
struct Entry {
    kind: Kind,
    compression: i32,
    nested: usize,
    measure: u8,
    coef: f32,
}

type Table = Vec<Vec<Entry>>;

fn game_formats() -> Table {
    let entry = |text: &str| {
        let parts: Vec<_> = text.split(',').collect();
        let number = |i: usize| parts[i].parse::<i32>().expect("a number");
        Entry {
            kind: Kind::from_code(number(0)).expect("a kind"),
            compression: number(1),
            nested: number(2) as usize,
            measure: number(3) as u8,
            coef: f32::from_bits(u32::from_str_radix(parts[4], 16).expect("a coefficient")),
        }
    };
    let content = |line: &'static str| line.split('"').nth(1).expect("a format");
    GAME.lines().map(|line| content(line).split_whitespace().map(entry).collect()).collect()
}

/// A value and what belongs to it, as C++ has it in a message.
enum Node {
    Value(Value<'static>),
    /// Texts, or texts and floats.
    Words(usize, Vec<Value<'static>>),
    Data(Kind, i32, Box<Node>),
    Object(Vec<Node>),
    Objects(Vec<Vec<Node>>),
}

fn leak<T>(values: Vec<T>) -> &'static [T] {
    values.leak()
}

fn array<T>(script: &mut Script, make: fn(&mut Script) -> T) -> &'static [T] {
    let count = script.below(5);
    leak((0..count).map(|_| make(script)).collect())
}

fn make_value(script: &mut Script, table: &Table, entry: &Entry) -> Node {
    Node::Value(match entry.kind {
        Kind::Bool => Value::Bool(script.below(2) != 0),
        Kind::Int => Value::Int(script.int()),
        Kind::Float => Value::Float(script.float()),
        Kind::Text => Value::Text(leak(script.text())),
        Kind::Bytes => Value::Bytes(leak(script.bytes())),
        Kind::Time => Value::Time(script.int()),
        Kind::Vector => Value::Vector(script.vector()),
        Kind::Matrix => Value::Matrix(script.matrix()),
        Kind::Ints => Value::Ints(array(script, Script::int)),
        Kind::Floats => Value::Floats(array(script, Script::float)),
        Kind::Id => Value::Id(script.id()),
        Kind::Ids => Value::Ids(array(script, Script::id)),
        Kind::Texts | Kind::Sentence => {
            let count = script.below(5).into();
            let mut words = Vec::new();
            for _ in 0..count {
                words.push(Value::Text(leak(script.text())));
                if entry.kind == Kind::Sentence {
                    words.push(Value::Float(script.float()));
                }
            }
            return Node::Words(count, words);
        }
        Kind::Object => return Node::Object(make_message(script, table, entry.nested)),
        Kind::Objects => {
            let count = script.below(4);
            let messages = (0..count).map(|_| make_message(script, table, entry.nested));
            return Node::Objects(messages.collect());
        }
        Kind::Data => {
            let kind = Kind::from_code(script.below(16).into()).expect("a kind");
            let compression = script.below(3).into();
            let inner = Entry { kind: data_kind(kind), ..*entry };
            let value = make_value(script, table, &inner);
            return Node::Data(kind, compression, value.into());
        }
    })
}

/// Nested messages in `NDTData` are the number of their format.
fn data_kind(kind: Kind) -> Kind {
    match kind {
        Kind::Object | Kind::Objects => Kind::Int,
        _ => kind,
    }
}

fn make_message(script: &mut Script, table: &Table, format: usize) -> Vec<Node> {
    table[format].iter().map(|entry| make_value(script, table, entry)).collect()
}

type Flat = Vec<(Value<'static>, Compression)>;

/// The values as they are sent.
fn flatten(node: &Node, table: &Table, entry: &Entry, to: &mut Flat) {
    let compression = Compression(entry.compression);
    let count = |count| (Value::Count(count), Compression::NONE);
    match node {
        Node::Value(value) => to.push((*value, compression)),
        Node::Words(n, words) => {
            to.push(count(*n));
            to.extend(words.iter().map(|&word| (word, compression)));
        }
        Node::Data(kind, compression, node) => {
            to.push((Value::Data(*kind, Compression(*compression)), Compression::NONE));
            let compression = match kind {
                Kind::Object | Kind::Objects => Compression::SMALL_UNSIGNED.0,
                _ => *compression,
            };
            flatten(node, table, &Entry { compression, ..*entry }, to);
        }
        Node::Object(nodes) => flatten_all(nodes, table, entry.nested, to),
        Node::Objects(messages) => {
            to.push(count(messages.len()));
            messages.iter().for_each(|nodes| flatten_all(nodes, table, entry.nested, to));
        }
    }
}

fn flatten_all(nodes: &[Node], table: &Table, format: usize, to: &mut Flat) {
    for (node, entry) in nodes.iter().zip(&table[format]) {
        flatten(node, table, entry, to);
    }
}

fn describe_array(count: usize, describe: impl FnMut() -> Option<String>) -> String {
    let mut text = String::from("[");
    for element in std::iter::repeat_with(describe).take(count).map_while(|element| element) {
        text += &element;
        text.push(' ');
    }
    text + "]"
}

type Values<'a> = std::vec::IntoIter<Value<'a>>;

fn describe_message(values: &mut Values, table: &Table, format: usize) -> String {
    let mut text = String::from("{");
    for entry in &table[format] {
        text += &describe(values, table, entry);
        text.push(' ');
    }
    text + "}"
}

fn describe(values: &mut Values, table: &Table, entry: &Entry) -> String {
    let value = values.next().expect("a value");
    let string =
        |value: &Value| (*value != Value::Nothing).then(|| "s".to_owned() + &hex(&text_of(value)));
    match value {
        Value::Nothing if entry.kind == Kind::Data => "-".into(),
        Value::Nothing | Value::Text(_) | Value::Name(..) => string(&value).unwrap_or("s".into()),
        Value::Bool(value) => i32::from(value).to_string(),
        Value::Int(value) | Value::Time(value) => value.to_string(),
        Value::Float(value) => hex_float(value),
        Value::Vector(value) => hex_vector(value),
        Value::Matrix(value) => hex_matrix(&value),
        Value::Id(Id { creator, id }) => format!("{creator}:{id}"),
        Value::Bytes(bytes) => "r".to_owned() + &hex(bytes),
        Value::ZeroBytes(count) => "r".to_owned() + &hex(&vec![0; count]),
        Value::Object => describe_message(values, table, entry.nested),
        Value::Count(count) => describe_array(count, || match entry.kind {
            Kind::Objects => {
                assert_eq!(values.next(), Some(Value::Object));
                Some(describe_message(values, table, entry.nested))
            }
            Kind::Texts => string(&values.next().expect("a text")),
            Kind::Sentence => {
                let text = string(&values.next().expect("a text"))?;
                let Some(Value::Float(pause)) = values.next() else { panic!("no pause") };
                Some(format!("{text} {}", hex_float(pause)))
            }
            _ => Some(describe(values, table, entry)),
        }),
        Value::Data(kind, compression) => {
            let inner = Entry { kind: data_kind(kind), ..*entry };
            let value = describe(values, table, &inner);
            format!("d{},{}:{value}", kind as i32, compression.0)
        }
        Value::Byte(_) | Value::Ints(_) | Value::Floats(_) | Value::Ids(_) => {
            panic!("{value:?} was read")
        }
    }
}

fn read_message(reader: &mut Reader, table: &Table, format: usize) -> String {
    // The format, and those of messages in it.
    let mut formats = vec![format];
    let (mut items, mut ends) = (Vec::new(), Vec::new());
    let mut done = 0;
    while let Some(&format) = formats.get(done) {
        for entry in &table[format] {
            let mut item =
                Item { kind: entry.kind as u8, compression: entry.compression as u8, format: 0 };
            if matches!(entry.kind, Kind::Object | Kind::Objects) {
                let known = formats.iter().position(|&format| format == entry.nested);
                item.format = known.unwrap_or(formats.len()) as u16;
                if known.is_none() {
                    formats.push(entry.nested);
                }
            }
            items.push(item);
        }
        ends.push(items.len() as u32);
        done += 1;
    }
    let mut values = Vec::new();
    decode(reader, &Formats { items: &items, ends: &ends }, &mut values);
    let mut values = values.into_iter();
    let text = describe_message(&mut values, table, format);
    assert!(values.next().is_none());
    text
}

fn read(bytes: &[u8], table: &Table, format: usize, out: &mut Dump) {
    let mut reader = Reader::new(bytes, 0);
    out.text("read", read_message(&mut reader, table, format).as_bytes());
    out.int("pos", reader.pos() as i64);
    note_problems(&mut reader.problems, out);
}

/// What [`Field::error`] gets: only the compared items, and of magazines three numbers.
fn compared(
    node: &Node,
    table: &Table,
    entry: &Entry,
    measure: u8,
    coef: f32,
) -> (Vec<Field>, Vec<Value<'static>>) {
    let mut fields = vec![Field { kind: entry.kind as u8, measure, fields: 0, coef }];
    let mut values = Vec::new();
    match node {
        Node::Value(value) => values.push(*value),
        Node::Words(count, words) if entry.kind == Kind::Texts => {
            values.push(Value::Count(*count));
            values.extend(words);
        }
        Node::Words(..) | Node::Data(..) => {}
        Node::Object(nodes) => {
            for (node, entry) in nodes.iter().zip(&table[entry.nested]) {
                if entry.measure != 0 {
                    let (more, own) = compared(node, table, entry, entry.measure, entry.coef);
                    fields.extend(more);
                    values.extend(own);
                }
            }
            fields[0].fields = fields.len() as u16 - 1;
        }
        Node::Objects(messages) => {
            if measure == Measure::Magazines as u8 {
                values.push(Value::Count(messages.len()));
                for message in messages {
                    let number = |i: usize| match message[i] {
                        Node::Value(value) => value,
                        _ => panic!("not a magazine"),
                    };
                    values.extend([number(1), number(5), number(6)]);
                }
            }
        }
    }
    (fields, values)
}

fn error(
    a: &Node,
    b: &Node,
    table: &Table,
    entry: &Entry,
    measure: u8,
    time: f32,
) -> (f32, Vec<String>) {
    let (fields, a) = compared(a, table, entry, measure, 1.0);
    let (_, b) = compared(b, table, entry, measure, 1.0);
    let mut mistakes = Mistakes::default();
    let (mut a, mut b) = (a.into_iter(), b.into_iter());
    let mut rest = &fields[1..];
    let error = fields[0].error(&mut rest, &mut a, &mut b, time, &mut mistakes);
    assert!(rest.is_empty() && a.next().is_none() && b.next().is_none());
    let mut lines =
        vec!["Error calculation not implemented".into(); mistakes.not_implemented as usize];
    lines.extend(vec!["Unexpected error type".into(); mistakes.unexpected as usize]);
    lines.extend(vec!["value.Size() == withValue.Size()".into(); mistakes.sizes as usize]);
    (plain(error), lines)
}

fn make_measure(script: &mut Script, kind: Kind, nested: usize) -> u8 {
    let measure = 1 + script.below(9);
    let magazines = kind == Kind::Objects && nested == MAGAZINE;
    if measure == Measure::Magazines as u8 && !magazines {
        Measure::DistanceInTime as u8
    } else {
        measure
    }
}

fn with_checksum(values: &Flat) -> Vec<u8> {
    let mut writer = Writer::default();
    values.iter().for_each(|(value, compression)| writer.put(value, *compression));
    let sum = crc(&writer.data);
    writer.put(&Value::Int(sum as i32), Compression::NONE);
    writer.data
}

fn steps(script: &mut Script, table: &Table, types: usize, most: usize, out: &mut Dump) {
    for _ in 0..most {
        if script.done() {
            break;
        }
        let format = usize::from(script.byte()) % types;
        let start = script.pos;
        let a = make_message(script, table, format);
        let b = make_message(&mut script.changed(start), table, format);

        out.int("type", format as i64);
        let mut flat = Vec::new();
        flatten_all(&a, table, format, &mut flat);
        let mut writer = Writer::default();
        flat.iter().for_each(|(value, compression)| writer.put(value, *compression));
        let Writer { data: mut bytes, mut problems } = writer;
        out.text("bytes", hex(&bytes).as_bytes());
        note_problems(&mut problems, out);
        let mut sum = |flat: &Flat| -> i32 {
            flat.iter().map(|(value, compression)| size(value, *compression, &mut problems)).sum()
        };
        let whole = sum(&flat);
        let header = sum(&vec![
            (Value::Int(format as i32), Compression::SMALL_UNSIGNED),
            (Value::Time(5), Compression::NONE),
        ]);
        out.int("size", whole);
        note_problems(&mut problems, out);
        out.int("message size", whole + header);

        let kind = (Value::Int(format as i32), Compression::SMALL_UNSIGNED);
        let packet = [&[kind, (Value::Time(5), Compression::NONE)][..], &flat].concat();
        let packet = with_checksum(&packet);
        out.text("packet", hex(&packet).as_bytes());
        out.int("packet size", packet.len() as i64 - 4);
        let head = [
            (Value::Int(MESSAGES), Compression::SMALL_UNSIGNED),
            (Value::Time(9), Compression::NONE),
            (Value::Count(2), Compression::NONE),
            kind,
        ];
        let mut both = [&head[..], &flat, &[kind]].concat();
        flatten_all(&b, table, format, &mut both);
        out.text("packets", hex(&with_checksum(&both)).as_bytes());

        read(&bytes, table, format, out);
        script.damage_and_cut(&mut bytes);
        read(&bytes, table, format, out);

        let time = f32::from(script.byte()) / 32.0;
        for ((a, b), entry) in a.iter().zip(&b).zip(&table[format]) {
            let mut lines = Vec::new();
            if entry.measure != 0 {
                let (error, more) = error(a, b, table, entry, entry.measure, time);
                out.float("error", error);
                lines = more;
            }
            let measure = make_measure(script, entry.kind, entry.nested);
            let (error, more) = error(a, b, table, entry, measure, time);
            out.float("other", error);
            lines.extend(more);
            lines.sort();
            note(&lines, out);
        }
        let all =
            Entry { kind: Kind::Object, compression: 0, nested: format, measure: 0, coef: 1.0 };
        let (difference, mut lines) =
            error(&Node::Object(a), &Node::Object(b), table, &all, 0, time);
        out.float("difference", difference);
        lines.sort();
        note(&lines, out);
    }
}

pub fn game(_: &Path, data: &[u8], out: &mut Dump) {
    let table = game_formats();
    steps(&mut Script::new(data.to_vec()), &table, table.len(), usize::MAX, out);
}

pub fn any(_: &Path, data: &[u8], out: &mut Dump) {
    let script = &mut Script::new(data.to_vec());
    let mut table = game_formats();
    const TYPES: u8 = 4;
    while !script.done() {
        for format in 0..TYPES {
            let count = script.below(12);
            let mut entry = || {
                let mut kind = Kind::from_code(script.below(17).into()).expect("a kind");
                if format == TYPES - 1 && matches!(kind, Kind::Object | Kind::Objects) {
                    kind = Kind::Int;
                }
                let compression = script.below(32);
                let compression = if compression < 14 { compression } else { compression % 3 };
                let nested = if format < TYPES - 1 {
                    format + 1 + script.below(TYPES - 1 - format)
                } else {
                    0
                };
                let measure = if script.below(4) == 0 {
                    0
                } else {
                    make_measure(script, kind, nested.into())
                };
                let coef = (1.0 + f32::from(script.byte())) / 16.0;
                Entry {
                    kind,
                    compression: compression.into(),
                    nested: nested.into(),
                    measure,
                    coef,
                }
            };
            let entries = (0..count).map(|_| entry()).collect();
            table[usize::from(format)] = entries;
        }
        steps(script, &table, TYPES.into(), 3, out);
    }
}

/// `DecodeMessage`: the messages of a packet up to the first one that has no type or format.
fn read_packet(reader: &mut Reader, table: &Table, size: usize, out: &mut Dump) -> Option<()> {
    let mut kind = reader.int(Compression::SMALL_UNSIGNED)?;
    let time = reader.time(Compression::NONE)?;
    let packet = kind == MESSAGES;
    let count = if packet { reader.int(Compression::SMALL_UNSIGNED)? } else { 1 };
    if packet && !decode_count_fits(count, size - reader.pos()) {
        return None;
    }
    for _ in 0..count {
        if packet {
            kind = reader.int(Compression::SMALL_UNSIGNED)?;
        }
        let format = usize::try_from(kind).ok().filter(|&format| format < table.len())?;
        let text = read_message(reader, table, format);
        out.text("message", format!("{format}@{time}{text}").as_bytes());
    }
    Some(())
}

pub fn packet(_: &Path, data: &[u8], out: &mut Dump) {
    let script = &mut Script::new(data.to_vec());
    let table = game_formats();
    let mut read = |bytes: &[u8]| {
        let mut reader = Reader::new(bytes, 0);
        read_packet(&mut reader, &table, bytes.len(), out);
        out.int("pos", reader.pos() as i64);
        note_problems(&mut reader.problems, out);
    };
    while !script.done() {
        let count = usize::from(2 + script.below(6));
        let mut values = Vec::new();
        for _ in 0..count {
            let format = usize::from(script.byte()) % table.len();
            values.push((Value::Int(format as i32), Compression::SMALL_UNSIGNED));
            let message = make_message(script, &table, format);
            flatten_all(&message, &table, format, &mut values);
        }
        let head = [
            (Value::Int(MESSAGES), Compression::SMALL_UNSIGNED),
            (Value::Time(script.int()), Compression::NONE),
            (Value::Count(count), Compression::NONE),
        ];
        let mut bytes = with_checksum(&[&head[..], &values].concat());
        read(&bytes);

        let end = script.bits() as usize % (bytes.len() + 1);
        bytes[end..].iter_mut().filter(|byte| **byte == 0).for_each(|byte| *byte = 1);
        read(&bytes);
        script.damage(&mut bytes);
        read(&bytes);
    }
}

pub fn bytes(_: &Path, data: &[u8], out: &mut Dump) {
    let script = &mut Script::new(data.to_vec());
    let table = game_formats();
    while !script.done() {
        let format = usize::from(script.byte()) % table.len();
        let count = script.byte();
        let byte = |byte: u8| if byte < 128 { byte % 8 } else { byte };
        let bytes: Vec<_> = (0..count).map(|_| byte(script.byte())).collect();
        out.int("type", format as i64);
        read(&bytes, &table, format, out);
    }
}
