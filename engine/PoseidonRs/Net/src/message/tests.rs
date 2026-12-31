use super::*;

const NONE: Compression = Compression::NONE;
const UNSIGNED: Compression = Compression::SMALL_UNSIGNED;
const DEFAULT: Compression = Compression::DEFAULT;

fn put(values: &[(Value, Compression)]) -> Vec<u8> {
    let mut writer = Writer::default();
    values.iter().for_each(|(value, compression)| writer.put(value, *compression));
    assert_eq!(writer.problems, []);
    writer.data
}

fn read_items<'a>(data: &'a [u8], items: &[(Kind, Compression)]) -> (Vec<Value<'a>>, usize) {
    let items: Vec<_> = items
        .iter()
        .map(|&(kind, compression)| Item {
            kind: kind as u8,
            compression: compression.0 as u8,
            format: 0,
        })
        .collect();
    let mut reader = Reader::new(data, 0);
    let mut values = Vec::new();
    decode(&mut reader, &Formats { items: &items, ends: &[items.len() as u32] }, &mut values);
    (values, reader.pos())
}

#[test]
fn numbers_as_bytes() {
    let int = |value, compression| put(&[(Value::Int(value), compression)]);
    assert_eq!(int(-2, NONE), [0xfe, 0xff, 0xff, 0xff]);
    assert_eq!(int(127, UNSIGNED), [0x7f]);
    assert_eq!(int(300, UNSIGNED), [0xac, 0x02]);
    assert_eq!(int(-1, UNSIGNED), [0xff, 0xff, 0xff, 0xff, 0x0f]);
    assert_eq!(int(63, DEFAULT), [0x7e]);
    assert_eq!(int(-63, DEFAULT), [0x7f]);
    assert_eq!(int(64, DEFAULT), [0x80, 0x01]);
    for value in [0, 1, -1, 1000, -1000, i32::MAX, -i32::MAX] {
        for compression in [NONE, UNSIGNED, DEFAULT] {
            let data = int(value, compression);
            assert_eq!(size(&Value::Int(value), compression, &mut Vec::new()), data.len() as i32);
            assert_eq!(Reader::new(&data, 0).int(compression), Some(value));
        }
    }
}

#[test]
fn numbers_that_do_not_end_or_are_too_long() {
    let mut reader = Reader::new(&[0x80, 0x80], 0);
    assert_eq!(reader.int(UNSIGNED), None);
    assert_eq!(reader.pos(), 2);
    let long = [0x81, 0x80, 0x80, 0x80, 0x80, 0xff, 0xff, 0x7f, 5];
    let mut reader = Reader::new(&long, 0);
    assert_eq!(reader.int(UNSIGNED), Some(1));
    assert_eq!(reader.pos(), 8);
}

#[test]
fn floats_are_not_compressed_but_count_as_if() {
    let value = Value::Float(0.5);
    let mut problems = Vec::new();
    for (compression, expected) in [
        (NONE, 4),
        (DEFAULT, 4),
        (Compression::FLOAT_0_TO_1, 1),
        (Compression::FLOAT_M1_TO_P1, 1),
        (Compression::FLOAT_MOSTLY_0_TO_1, 2),
        (Compression::FLOAT_ANGLE, 2),
    ] {
        let data = put(&[(value, compression)]);
        assert_eq!(data, 0.5_f32.to_le_bytes());
        assert_eq!(Reader::new(&data, 0).float(compression), Some(0.5));
        assert_eq!(size(&value, compression, &mut problems), expected);
    }
    assert_eq!(problems, []);
}

#[test]
fn names_are_numbers() {
    let text =
        |text: &'static str, compression| put(&[(Value::Text(text.as_bytes()), compression)]);
    assert_eq!(text("M16", DEFAULT), [1]);
    assert_eq!(text("m16", DEFAULT), b"\0m16\0");
    assert_eq!(text("M16", Compression::MOVE), b"\0M16\0");
    assert_eq!(text("combatsprintrf", Compression::MOVE), [2]);
    assert_eq!(text("M16", NONE), b"M16\0");

    let mut reader = Reader::new(&[1, 200, 1, 0, b'x', 0], 0);
    assert_eq!(reader.text(DEFAULT), Some(Value::Name(Names::Generic, 0)));
    let unknown = Value::Name(Names::Generic, 199);
    assert_eq!(reader.text(DEFAULT), Some(unknown));
    assert_eq!(Names::Generic.get(199), None);
    assert_eq!(put(&[(unknown, NONE)]), [0]);
    assert_eq!(reader.text(DEFAULT), Some(Value::Text(b"x")));
}

#[test]
fn every_name_is_found() {
    for (names, count) in [(Names::Generic, 92), (Names::Moves, 57)] {
        for index in 0..count {
            let name = names.get(index).expect("a name");
            assert_eq!(names.find(name.to_bytes()), Some(index));
        }
        assert_eq!(names.get(count), None);
        assert_eq!(names.find(b""), None);
    }
}

#[test]
fn text_without_an_end() {
    let mut reader = Reader::new(b"abc", 0);
    assert_eq!(reader.text(NONE), None);
    assert_eq!(reader.pos(), 0);
    assert_eq!(reader.text(NONE), None);
    assert_eq!(reader.byte(NONE), Some(b'a'));
    assert_eq!(reader.text(NONE), None);
    // The next reader of the same data knows it too.
    assert_eq!(reader.no_nul_from(), 0);
    let mut reader = Reader::resume(b"abc", 1, reader.no_nul_from());
    assert_eq!(reader.text(NONE), None);
    assert_eq!((reader.pos(), reader.no_nul_from()), (1, 0));
}

#[test]
fn fixed_sizes() {
    let known = |kind, compression| fixed_size(kind, Compression(compression));
    assert_eq!(known(Kind::Bool, 0), Some(1));
    assert_eq!(known(Kind::Int, 0), Some(4));
    assert_eq!(known(Kind::Float, 2), Some(4));
    assert_eq!(known(Kind::Float, 4), Some(1));
    assert_eq!(known(Kind::Matrix, 11), Some(10));
    assert_eq!(known(Kind::Vector, 1), Some(0));
    // These depend on the value.
    for (kind, compression) in [(Kind::Int, 1), (Kind::Float, 7), (Kind::Text, 0), (Kind::Ids, 0)] {
        assert_eq!(known(kind, compression), None);
    }
    // There is something to report about this one.
    assert_eq!(known(Kind::Bool, 1), None);
}

#[test]
fn unsupported_compressions() {
    let mut writer = Writer::default();
    writer.put(&Value::Bool(true), UNSIGNED);
    writer.put(&Value::Int(1), Compression::MOVE);
    writer.put(&Value::Bytes(b"ab"), UNSIGNED);
    assert_eq!(writer.data, [2]);
    let problem = |compression| Problem::Unsupported(compression);
    let expected = [UNSIGNED, Compression::MOVE, UNSIGNED, UNSIGNED].map(problem);
    assert_eq!(writer.problems, expected);

    // Sizes say it only for some kinds.
    let mut problems = Vec::new();
    assert_eq!(size(&Value::Int(1), Compression::MOVE, &mut problems), 0);
    assert_eq!(problems, []);
    assert_eq!(size(&Value::Bool(true), UNSIGNED, &mut problems), 0);
    assert_eq!(problems, [problem(UNSIGNED)]);

    let mut reader = Reader::new(&[1, 2, 3, 4], 0);
    assert_eq!(reader.bool(UNSIGNED), None);
    assert_eq!((reader.pos(), reader.problems.len()), (0, 1));
}

#[test]
fn vectors_keep_what_could_be_read() {
    let mut data = 5.0_f32.to_le_bytes().to_vec();
    data.push(1);
    let mut reader = Reader::new(&data, 0);
    let mut value = Vector3::new(1.0, 2.0, 3.0);
    assert!(!reader.vector(&mut value, NONE));
    assert_eq!(value, Vector3::new(5.0, 2.0, 3.0));
    assert_eq!(reader.pos(), 4);
}

#[test]
fn counts_have_to_fit() {
    let read = |data: &'static [u8]| read_items(data, &[(Kind::Ints, UNSIGNED)]);
    // -1, more than there is, and what fits
    assert_eq!(read(&[0xff, 0xff, 0xff, 0xff, 0x0f, 0, 0, 0]), (vec![Value::Count(0)], 5));
    assert_eq!(read(&[0xe8, 0x07, 0, 0, 0, 0]), (vec![Value::Count(0)], 2));
    let three = vec![Value::Count(3), Value::Int(7), Value::Int(8), Value::Int(9)];
    assert_eq!(read(&[3, 7, 8, 9, 1]), (three, 4));
    // Elements that are not there are 0.
    let two = vec![Value::Count(2), Value::Int(128), Value::Int(0)];
    assert_eq!(read(&[2, 0x80, 1]), (two, 3));
}

#[test]
fn texts_end_with_the_data() {
    let items = [(Kind::Texts, NONE), (Kind::Int, UNSIGNED)];
    let (values, pos) = read_items(b"\x03a\0bc", &items);
    let expected =
        [Value::Count(3), Value::Text(b"a"), Value::Nothing, Value::Int(i32::from(b'b'))];
    assert_eq!((values.as_slice(), pos), (expected.as_slice(), 4));

    // A word without its pause is no word.
    let (values, pos) = read_items(b"\x02a\0\0\0\0\0b\0\0", &[(Kind::Sentence, NONE)]);
    let expected = [Value::Count(2), Value::Text(b"a"), Value::Float(0.0), Value::Nothing];
    assert_eq!((values.as_slice(), pos), (expected.as_slice(), 9));
}

#[test]
fn very_many_texts_without_an_end_take_no_time() {
    let count = 1 << 20;
    let mut data = put(&[(Value::Count(count), NONE)]);
    data.resize(data.len() + count, b'x');
    let mut reader = Reader::new(&data, 3);
    for _ in 0..count {
        assert_eq!(reader.text(NONE), None);
    }
}

#[test]
fn data_says_its_kind() {
    let item = [(Kind::Data, NONE)];
    let data = put(&[(Value::Data(Kind::Int, UNSIGNED), NONE), (Value::Int(5), UNSIGNED)]);
    assert_eq!(data, [1, 1, 5]);
    let expected = vec![Value::Data(Kind::Int, UNSIGNED), Value::Int(5)];
    assert_eq!(read_items(&data, &item), (expected, 3));
    // A nested message is given by its number.
    let expected = vec![Value::Data(Kind::Object, NONE), Value::Int(9)];
    assert_eq!(read_items(&[12, 0, 9], &item), (expected, 3));
    // Data in data, and kinds and compressions that do not exist
    for data in [[16, 0, 1], [17, 0, 1], [1, 12, 1]] {
        assert_eq!(read_items(&data, &item), (vec![Value::Nothing], 2));
    }
}

#[test]
fn nested_messages() {
    let item = |kind: Kind, format| Item { kind: kind as u8, compression: 1, format };
    let items =
        [item(Kind::Objects, 1), item(Kind::Object, 7), item(Kind::Int, 0), item(Kind::Int, 0)];
    let mut reader = Reader::new(&[2, 5, 6, 7, 8], 0);
    let mut values = Vec::new();
    decode(&mut reader, &Formats { items: &items, ends: &[3, 4] }, &mut values);
    let int = Value::Int;
    let expected =
        [Value::Count(2), Value::Object, int(5), Value::Object, int(6), Value::Nothing, int(7)];
    assert_eq!(values, expected);

    // A format in itself comes to an end.
    let mut values = Vec::new();
    let itself = Formats { items: &[item(Kind::Object, 0)], ends: &[1] };
    decode(&mut Reader::new(&[], 0), &itself, &mut values);
    assert_eq!(values.last(), Some(&Value::Nothing));
}

#[test]
fn formats_that_make_no_sense() {
    let item = Item { kind: Kind::Object as u8, compression: 0, format: 1 };
    for ends in [&[][..], &[5], &[1, 0]] {
        let mut values = Vec::new();
        decode(&mut Reader::new(&[], 0), &Formats { items: &[item], ends }, &mut values);
        assert!(values.iter().all(|value| *value == Value::Nothing));
    }
}

fn close(a: Vector3, b: Vector3) -> bool {
    a.distance2(b) < 1e-5
}

/// Turned around the axis y.
fn turned(angle: f32) -> Matrix3 {
    let (sin, cos) = angle.sin_cos();
    Matrix3 {
        aside: Vector3::new(cos, 0.0, -sin),
        up: Vector3::new(0.0, 1.0, 0.0),
        direction: Vector3::new(sin, 0.0, cos),
    }
}

#[test]
fn rotations_as_bytes() {
    let mut problems = Vec::new();
    for angle in [0.0, 0.785, 2.5, 3.1, -1.0] {
        let matrix = turned(angle);
        let rotation = Rotation::new(&matrix, &mut problems);
        assert_eq!(Rotation::from_bytes(rotation.to_bytes()), rotation);
        let decoded = rotation.matrix();
        assert!(close(decoded.aside, matrix.aside));
        assert!(close(decoded.up, matrix.up) && close(rotation.direction_up(), matrix.up));
        assert!(close(decoded.direction, matrix.direction));
        assert!(close(rotation.direction(), matrix.direction));
    }
    assert_eq!(problems, []);
    assert_eq!(Rotation::new(&turned(0.0), &mut problems).up, [0, 0x4000]);

    // It may be a little out of range.
    let mut matrix = turned(0.0);
    matrix.up.y = 1.0005;
    assert_eq!(Rotation::new(&matrix, &mut problems).up, [0, 0x4000]);
    assert_eq!(problems, []);
    matrix.up.y = f32::NEG_INFINITY;
    matrix.direction.x = 2.0;
    assert_eq!(Rotation::new(&matrix, &mut problems).up, [0, -0x4000]);
    assert_eq!(problems, [Problem::NotFinite, Problem::TooSmall, Problem::TooLarge]);
}

#[test]
fn a_missing_rotation_is_a_success() {
    let mut reader = Reader::new(&[1, 2, 3], 0);
    assert!(reader.matrix(&mut Matrix3::default(), Compression::ROTATION));
    assert_eq!(reader.pos(), 0);
}

#[test]
fn checksums() {
    // The same as CRC-32/BZIP2 has.
    assert_eq!(crc(b""), 0);
    assert_eq!(crc(b"123456789"), 0xfc89_1918);
    let one_by_one = |data: &[u8]| {
        !data.iter().fold(!0_u32, |crc, &byte| {
            (0..8).fold(crc ^ u32::from(byte) << 24, |crc, _| {
                crc << 1 ^ if crc >> 31 == 0 { 0 } else { 0x04c1_1db7 }
            })
        })
    };
    let data: Vec<u8> = (0..100).map(|i| (i * 37) as u8).collect();
    for size in 0..data.len() {
        assert_eq!(crc(&data[..size]), one_by_one(&data[..size]));
    }
}

fn difference(kind: Kind, measure: Measure, a: Value, b: Value) -> (f32, Mistakes) {
    let field = Field { kind: kind as u8, measure: measure as u8, fields: 0, coef: 5.0 };
    let mut mistakes = Mistakes::default();
    let (mut a, mut b) = (std::iter::once(a), std::iter::once(b));
    let error = field.error(&mut &[][..], &mut a, &mut b, 0.5, &mut mistakes);
    (error, mistakes)
}

#[test]
fn differences_of_values() {
    let fine = |kind, measure, a, b| {
        let (error, mistakes) = difference(kind, measure, a, b);
        assert_eq!(mistakes, Mistakes::default());
        error
    };
    let int = |measure| fine(Kind::Int, measure, Value::Int(2), Value::Int(5));
    assert_eq!(int(Measure::NotEqual), 1.0);
    assert_eq!(int(Measure::Distance), 3.0);
    assert_eq!(int(Measure::SquareDistance), 9.0);
    assert_eq!(int(Measure::DistanceInTime), 1.5);
    let time = fine(Kind::Time, Measure::Distance, Value::Time(3000), Value::Time(1000));
    assert_eq!(time, 2.0);
    let text = |b| fine(Kind::Text, Measure::NotEqual, Value::Text(b"Ab"), Value::Text(b));
    assert_eq!((text(b"aB"), text(b"a")), (0.0, 1.0));
    let (a, b) = (Value::Floats(&[1.0, 2.0]), Value::Floats(&[1.5]));
    assert_eq!(fine(Kind::Floats, Measure::Distance, a, b), 1.5);
    let id = |creator, id| Id { creator, id };
    let (a, b) = ([id(1, 1), id(1, 2)], [id(1, 2), id(0, 9), id(1, 3)]);
    let missing = fine(Kind::Ids, Measure::NotContainedCount, Value::Ids(&a), Value::Ids(&b));
    assert_eq!(missing, 1.0);
}

#[test]
fn mistakes_of_differences() {
    let (a, b) = ([Id::default(); 2], [Id { creator: 1, id: 1 }]);
    let (error, mistakes) =
        difference(Kind::Ids, Measure::NotEqualCount, Value::Ids(&a), Value::Ids(&b));
    assert_eq!((error, mistakes.sizes, mistakes.unexpected), (1.0, 1, 0));
    let bools = (Value::Bool(true), Value::Bool(false));
    let (error, mistakes) = difference(Kind::Bool, Measure::Magazines, bools.0, bools.1);
    assert_eq!((error, mistakes.unexpected), (0.0, 1));
    let (_, mistakes) = difference(Kind::Data, Measure::NotEqual, bools.0, bools.1);
    assert_eq!((mistakes.not_implemented, mistakes.unexpected), (1, 0));
}

#[test]
fn differences_of_positions() {
    let bytes = |position: f32| {
        let mut bytes = Rotation::new(&turned(0.0), &mut Vec::new()).to_bytes().to_vec();
        bytes.resize(12, 0);
        [position, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]
            .iter()
            .for_each(|number| bytes.extend(number.to_le_bytes()));
        bytes
    };
    let (a, b) = (bytes(1.0), bytes(3.0));
    let error =
        |a, b| difference(Kind::Bytes, Measure::EntityPosition, Value::Bytes(a), Value::Bytes(b)).0;
    assert!((error(&a, &b) - 2.0).abs() < 1e-2);
    assert_eq!(error(&a, &b[1..]), 0.0);
    let man = |b| difference(Kind::Bytes, Measure::ManPosition, Value::Bytes(&[0; 4]), b).0;
    let half_turn = man(Value::Bytes(&[127, 0, 0, 0]));
    assert!((half_turn - 0.1 * std::f32::consts::PI).abs() < 1e-6);
    assert_eq!(man(Value::Bytes(&[1])), 0.0);
}

#[test]
fn differences_of_messages() {
    let field = |kind: Kind, measure: Measure, fields, coef| Field {
        kind: kind as u8,
        measure: measure as u8,
        fields,
        coef,
    };
    let fields = [
        field(Kind::Object, Measure::NotEqual, 4, 100.0),
        field(Kind::Texts, Measure::NotEqual, 0, 10.0),
        field(Kind::Object, Measure::NotEqual, 1, 3.0),
        field(Kind::Int, Measure::Distance, 0, 2.0),
        field(Kind::Objects, Measure::Magazines, 0, 1.0),
    ];
    let error = |a: &[Value<'static>], b: &[Value<'static>]| {
        let mut rest = &fields[1..];
        let (mut a, mut b) = (a.iter().copied(), b.iter().copied());
        let mut mistakes = Mistakes::default();
        let error = fields[0].error(&mut rest, &mut a, &mut b, 1.0, &mut mistakes);
        assert_eq!(mistakes, Mistakes::default());
        assert!(rest.is_empty() && a.next().is_none() && b.next().is_none());
        error
    };
    let int = Value::Int;
    let texts = [Value::Count(1), Value::Text(b"a")];
    let more_texts = [Value::Count(2), Value::Text(b"a"), Value::Text(b"b")];
    let magazine = |ammo| [Value::Count(1), int(ammo), int(1), int(2)];
    let a = [&texts[..], &[int(1)], &magazine(30)].concat();
    let b = [&more_texts[..], &[int(4)], &magazine(20)].concat();
    assert_eq!(error(&a, &a), 0.0);
    assert_eq!(error(&a, &b), 10.0 + 3.0 * 2.0 * 3.0 + 1.0);
    let other = [&texts[..], &[int(1), Value::Count(0)]].concat();
    assert_eq!(error(&a, &other), 100.0);
}

#[test]
fn numbers_from_others() {
    assert!(valid_count(0, 100) && valid_count(100, 100));
    assert!(!valid_count(101, 100) && !valid_count(-1, 100) && !valid_count(i32::MIN, 100));

    assert!(mul_fits_int(1000, 16) && mul_fits_int(0, 16) && mul_fits_int(i32::MAX / 4, 4));
    assert!(!mul_fits_int(i32::MAX, 16) && !mul_fits_int(i32::MAX / 4 + 1, 4));
    assert!(!mul_fits_int(-1, 16) && !mul_fits_int(10, 0));

    assert!(range_in_bounds(0, 10, 10) && range_in_bounds(5, 5, 10));
    assert!(!range_in_bounds(6, 5, 10) && !range_in_bounds(-1, 5, 10));
    assert!(!range_in_bounds(0, -1, 10) && !range_in_bounds(i32::MAX, i32::MAX, 10));

    assert_eq!(trailing_element_count(20, 8, 4), 3);
    assert_eq!(trailing_element_count(4, 8, 4), 0);
    assert!(serial_within_span(3, u32::MAX, 1, 2) && !serial_within_span(4, u32::MAX, 1, 2));
    assert!(segment_in_bounds(100, 2, 1, 50, 50) && !segment_in_bounds(100, 2, 2, 50, 50));
}

#[test]
fn identifiers() {
    for name in ["myVar", "_x", "a1_b2", "A"] {
        assert!(valid_identifier(name.as_bytes(), 256));
    }
    for name in ["", "1abc", "a b", "a;drop", "a.b"] {
        assert!(!valid_identifier(name.as_bytes(), 256));
    }
    assert!(!valid_identifier(b"abcdefghij", 8) && valid_identifier(b"abcdefgh", 8));
}
