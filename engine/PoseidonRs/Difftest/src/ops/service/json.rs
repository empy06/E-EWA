//! JSON alone, against cJSON.

use std::path::Path;

use poseidon_net::service::json::{parse, Value};

use super::pick;
use crate::dump::Dump;
use crate::mutate::Rng;

/// Pieces of strings: every escape, also damaged ones, and bytes that are special elsewhere.
const PIECES: [&[u8]; 40] = [
    b"a",
    b"A",
    b"token",
    b" ",
    b"[",
    b"}",
    b",",
    b":",
    b"\\\"",
    b"\\\\",
    b"\\/",
    b"\\b",
    b"\\f",
    b"\\n",
    b"\\r",
    b"\\t",
    b"\\u0041",
    b"\\u00e9",
    b"\\u07FF",
    b"\\u0800",
    b"\\u20ac",
    b"\\uffff",
    b"\\ud83d\\ude00",
    b"\\udbff\\udfff",
    b"\\ud800\\udc00",
    b"\\u0000",
    b"\\u0001",
    b"\n",
    b"\x01",
    b"\x7f",
    b"\xff",
    b"\xc3\xa9",
    b"/",
    b"\\u001f",
    b"\\uD7FF",
    b"\\uE000",
    b"x",
    b"y",
    b"1",
    b"-",
];
const DAMAGED: [&[u8]; 14] = [
    b"\\ud83d",
    b"\\ude00",
    b"\\ud83d\\u0041",
    b"\\ud83d\\ud83d",
    b"\\ud83dxxxxxx",
    b"\\u12",
    b"\\uzzzz",
    b"\\u00g0",
    b"\\uabc\\\\",
    b"\\uabc\\\"",
    b"\\x",
    b"\\",
    b"\0",
    b"\\U0041",
];
const NUMBERS: [&str; 54] = [
    "0",
    "-0",
    "1",
    "-1",
    "007",
    "-007",
    "1.",
    "1.e1",
    "-.5",
    "0.1",
    "0.5",
    "1e3",
    "1E+3",
    "1e-3",
    "1e",
    "1e+",
    "-",
    "--1",
    "-e5",
    "1.5.2",
    "1-2",
    "0x10",
    "2147483646",
    "2147483647",
    "2147483648",
    "-2147483647",
    "-2147483648",
    "-2147483649",
    "2147483647.5",
    "9007199254740993",
    "9223372036854774784",
    "9223372036854775807",
    "9223372036854775808",
    "-9223372036854775808",
    "-9223372036854775809",
    "1e999",
    "-1e999",
    "1e-999",
    "4.9e-324",
    "2.2250738585072014e-308",
    "1.7976931348623157e308",
    "0.30000000000000004",
    "2.98023223876953125e-08",
    "1e15",
    "1e14",
    "123456789012345",
    "1234567890123456",
    "999999999999999.9",
    "0.0001",
    "0.00001",
    "0.00012345",
    "100000000000000000000",
    "1e21",
    "3.14159265358979323846264338327950288",
];
const SPACE: [&[u8]; 8] = [b"", b"", b"", b" ", b"\n", b"\t \r\n", b"\x01\x1f", b"\x0b"];

/// `damage`: one in this many pieces is wrong.
pub fn random_string(rng: &mut Rng, damage: usize, out: &mut Vec<u8>) {
    out.push(b'"');
    for _ in 0..rng.below(5) {
        let pieces: &[&[u8]] = if rng.below(damage) == 1 { &DAMAGED } else { &PIECES };
        out.extend(pick(rng, pieces));
    }
    out.push(b'"');
}

fn random_number(rng: &mut Rng) -> String {
    let bits = f64::from_bits(rng.next() << 32 ^ rng.next() << 8 ^ rng.next());
    match rng.below(6) {
        0 | 1 => (*pick(rng, &NUMBERS.each_ref())).into(),
        2 => format!("{}", rng.next() as i32),
        3 if bits.is_finite() => format!("{bits:e}"),
        // Exactly between two decimal numbers, or close to it.
        4 => format!("{:e}", (rng.below(1 << 20) as f64 + 0.5) / f64::from(1u32 << rng.below(31))),
        _ => format!("{}.{}e{}", rng.below(1000), rng.next(), rng.below(40) as i32 - 20),
    }
}

fn random_value(rng: &mut Rng, damage: usize, depth: usize, out: &mut Vec<u8>) {
    let space = |rng: &mut Rng, out: &mut Vec<u8>| out.extend(pick(rng, &SPACE));
    let wrong = |rng: &mut Rng| rng.below(damage * 4) == 1;
    space(rng, out);
    match rng.below(if depth > 5 { 6 } else { 10 }) {
        0 => out.extend(pick(rng, &["null", "true", "false"]).bytes()),
        1 | 2 => random_string(rng, damage, out),
        3..=5 => out.extend(random_number(rng).bytes()),
        kind => {
            let is_object = kind > 7;
            out.push(if is_object { b'{' } else { b'[' });
            for i in 0..rng.below(6) {
                if i > 0 && !wrong(rng) {
                    out.push(b',');
                }
                space(rng, out);
                if is_object {
                    random_string(rng, damage, out);
                    space(rng, out);
                    out.push(if wrong(rng) { b'=' } else { b':' });
                }
                random_value(rng, damage, depth + 1, out);
            }
            space(rng, out);
            if wrong(rng) {
                out.push(b',');
            }
            out.push(if is_object != wrong(rng) { b'}' } else { b']' });
        }
    }
    space(rng, out);
}

pub fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds: Vec<Vec<u8>> = [
        &br#"{"A":1,"a":"x","a":2,"":true,"b":[],"c":{},"d":[[],{}],"token":null}"#[..],
        b"\xef\xbb\xbf[1]",
        b"\xef\xbb\xbf1",
        b"\xef\xbb\xbf",
        b" \xef\xbb\xbf1",
        b"",
        b" ",
        b"[1,2]\0]",
        b"[\"a\0b\"]",
        b"nullx",
        b"[tru]",
        b"[1 2]",
        b"{\"a\" 1}",
        b"{\"a\":1,}",
        b"{1:1}",
        b"\"\\\"",
        b"\"",
        b"\"\\",
        b"\"\\u",
        b"\"\\ud83d\\ude0\"",
    ]
    .map(Into::into)
    .into();
    // Each alone, so that a wrong one does not hide the others.
    seeds.extend(NUMBERS.iter().map(|number| number.as_bytes().to_vec()));
    seeds.push(
        format!("[{}]", (0..4000).map(|i| i.to_string()).collect::<Vec<_>>().join(",")).into(),
    );
    for piece in DAMAGED {
        seeds.push([b"\"", piece, b"\""].concat());
        seeds.push([b"[\"x", piece, b"y\\nz1234567\"]"].concat());
    }
    for depth in [999, 1000, 1001] {
        seeds.push(["[".repeat(depth), "]".repeat(depth)].concat().into());
        seeds.push(["{\"a\":".repeat(depth), "1".into(), "}".repeat(depth)].concat().into());
    }
    seeds.push("[{\"a\":".repeat(20_000).into());
    let mut rng = Rng::new(0x150d);
    for i in 0..60 {
        let mut text = Vec::new();
        random_value(&mut rng, if i % 3 == 0 { 40 } else { usize::MAX / 8 }, 0, &mut text);
        // One that is not only a number.
        let list = [&b"["[..], &text, b"]"].concat();
        seeds.push(list);
    }
    Ok(seeds)
}

fn describe(value: &Value, out: &mut Dump) {
    match value {
        Value::Null => out.int("null", 0),
        Value::Bool(value) => out.int("bool", *value),
        Value::Number(number) => {
            out.int("number", number.to_bits() as i64);
            out.int("int", value.int().unwrap_or_default());
            out.int("int64", value.int64().unwrap_or_default());
        }
        Value::String(text) => out.text("string", text),
        Value::Array(items) => {
            out.int("array", items.len() as i64);
            items.iter().for_each(|item| describe(item, out));
        }
        Value::Object(members) => {
            out.int("object", members.len() as i64);
            for (key, value) in members {
                out.text("key", key);
                describe(value, out);
            }
        }
    }
}

pub fn json(_: &Path, data: &[u8], out: &mut Dump) {
    let root = parse(data);
    out.int("ok", root.is_some());
    let Some(root) = root else { return };
    describe(&root, out);
    for key in ["", "a", "A", "token"] {
        out.text("find", key.as_bytes());
        match root.get(key) {
            Some(value) => describe(value, out),
            None => out.int("none", 0),
        }
    }
    out.text("written", &root.to_text());
}
