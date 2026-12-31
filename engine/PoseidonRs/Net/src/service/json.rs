//! JSON as cJSON 1.7.19 reads and writes it.
//!
//! It is more lenient than the standard: any byte up to 0x20 is white space, control characters
//! and bytes that are not UTF-8 may stand in strings, numbers may start with zeros or end in a
//! point, and a UTF-8 byte order mark may come first. Text ends at the first NUL, also the text
//! in a string, where `\u0000` or `\u` with something else than four hexadecimal digits makes one.

use poseidon_core::text::until_nul;

/// `CJSON_NESTING_LIMIT`
const MAX_DEPTH: usize = 1000;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(Vec<u8>),
    Array(Vec<Value>),
    /// In the order of the text, with keys that occur twice.
    Object(Vec<(Vec<u8>, Value)>),
}

/// `cJSON_Parse`: `None` if anything is wrong. What follows the value does not matter.
pub fn parse(text: &[u8]) -> Option<Value> {
    let text = until_nul(text);
    // On its own the mark is no value either way.
    let mut reader = Reader { rest: text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text) };
    reader.skip_space();
    reader.value()
}

impl Value {
    /// `cJSON_GetObjectItemCaseSensitive`: the first one with this key. `None` if this is not an
    /// object.
    pub fn get(&self, key: &str) -> Option<&Self> {
        let Self::Object(members) = self else { return None };
        members.iter().find(|(name, _)| name == key.as_bytes()).map(|(_, value)| value)
    }

    pub fn array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn string(&self) -> Option<&[u8]> {
        match self {
            Self::String(text) => Some(text),
            _ => None,
        }
    }

    /// `valueint`: cut off, and the nearest limit if it does not fit.
    pub fn int(&self) -> Option<i32> {
        match self {
            Self::Number(number) => Some(*number as i32),
            _ => None,
        }
    }

    /// `static_cast<int64_t>(valuedouble)`
    pub fn int64(&self) -> Option<i64> {
        // DIVERGENCE: undefined in C++ if the number does not fit. x86 gives the smallest number
        // on both sides; so does this.
        const LIMIT: f64 = 9_223_372_036_854_775_808.0;
        match self {
            Self::Number(number) if (-LIMIT..LIMIT).contains(number) => Some(*number as i64),
            Self::Number(_) => Some(i64::MIN),
            _ => None,
        }
    }

    pub fn bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// `cJSON_PrintUnformatted`
    pub fn to_text(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Self::Null => out.extend(b"null"),
            Self::Bool(false) => out.extend(b"false"),
            Self::Bool(true) => out.extend(b"true"),
            Self::Number(number) => out.extend(number_text(*number).bytes()),
            Self::String(text) => write_string(text, out),
            Self::Array(items) => {
                write_list(b"[]", items, out, |item, out| item.write(out));
            }
            Self::Object(members) => write_list(b"{}", members, out, |(key, value), out| {
                write_string(key, out);
                out.push(b':');
                value.write(out);
            }),
        }
    }
}

fn write_list<T>(
    brackets: &[u8; 2],
    items: &[T],
    out: &mut Vec<u8>,
    write: impl Fn(&T, &mut Vec<u8>),
) {
    out.push(brackets[0]);
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(b',');
        }
        write(item, out);
    }
    out.push(brackets[1]);
}

fn write_string(text: &[u8], out: &mut Vec<u8>) {
    out.push(b'"');
    for &byte in until_nul(text) {
        match byte {
            b'"' | b'\\' => out.extend([b'\\', byte]),
            0x08 => out.extend(b"\\b"),
            0x0c => out.extend(b"\\f"),
            b'\n' => out.extend(b"\\n"),
            b'\r' => out.extend(b"\\r"),
            b'\t' => out.extend(b"\\t"),
            0..=0x1f => out.extend(format!("\\u{byte:04x}").bytes()),
            _ => out.push(byte),
        }
    }
    out.push(b'"');
}

/// `print_number`
fn number_text(number: f64) -> String {
    if !number.is_finite() {
        return "null".into();
    }
    let int = number as i32;
    if f64::from(int) == number {
        return int.to_string(); // also for -0
    }
    let short = general(number, 15);
    let again: f64 = short.parse().expect("written by general");
    let largest = number.abs().max(again.abs());
    if (again - number).abs() <= largest * f64::EPSILON {
        short
    } else {
        general(number, 17)
    }
}

/// `%1.*g` of a finite number.
fn general(number: f64, precision: i32) -> String {
    let scientific = format!("{number:.*e}", precision as usize - 1);
    let (digits, exponent) = scientific.split_once('e').expect("LowerExp writes an exponent");
    let exponent: i32 = exponent.parse().expect("LowerExp writes a decimal exponent");
    let trim = |text: &str| match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text.to_owned(),
    };
    if (-4..precision).contains(&exponent) {
        trim(&format!("{number:.*}", (precision - 1 - exponent) as usize))
    } else {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", trim(digits), exponent.abs())
    }
}

/// An array or object of which the end is still to come.
enum Open {
    Array(Vec<Value>),
    /// With the key of the next value.
    Object(Vec<(Vec<u8>, Value)>, Vec<u8>),
}

struct Reader<'a> {
    rest: &'a [u8],
}

impl Reader<'_> {
    fn skip_space(&mut self) {
        self.rest = &self.rest[self.rest.iter().take_while(|&&byte| byte <= b' ').count()..];
    }

    fn take(&mut self, word: &[u8]) -> bool {
        let rest = self.rest.strip_prefix(word);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    /// Without recursion: answers are read in threads, whose stacks may be small.
    fn value(&mut self) -> Option<Value> {
        let mut open: Vec<Open> = Vec::new();
        loop {
            // The start of a value, up to its end if nothing is in it.
            let mut value = match self.rest.first()? {
                b'"' => Value::String(self.string()?),
                b'-' | b'0'..=b'9' => Value::Number(self.number()?),
                bracket @ (b'[' | b'{') => {
                    if open.len() >= MAX_DEPTH {
                        return None;
                    }
                    self.rest = &self.rest[1..];
                    self.skip_space();
                    match bracket {
                        b'[' if self.take(b"]") => Value::Array(Vec::new()),
                        b'{' if self.take(b"}") => Value::Object(Vec::new()),
                        b'[' => {
                            open.push(Open::Array(Vec::new()));
                            continue;
                        }
                        _ => {
                            open.push(Open::Object(Vec::new(), self.key()?));
                            continue;
                        }
                    }
                }
                _ if self.take(b"null") => Value::Null,
                _ if self.take(b"false") => Value::Bool(false),
                _ if self.take(b"true") => Value::Bool(true),
                _ => return None,
            };
            // Put it where it belongs, and close all that ends after it.
            loop {
                let Some(mut parent) = open.pop() else { return Some(value) };
                self.skip_space();
                let more = self.take(b",");
                if more {
                    self.skip_space();
                }
                match &mut parent {
                    Open::Array(items) => items.push(value),
                    Open::Object(members, key) => {
                        let next = if more { self.key()? } else { Vec::new() };
                        members.push((std::mem::replace(key, next), value));
                    }
                }
                if more {
                    open.push(parent);
                    break;
                }
                value = match parent {
                    Open::Array(items) if self.take(b"]") => Value::Array(items),
                    Open::Object(members, _) if self.take(b"}") => Value::Object(members),
                    _ => return None,
                };
            }
        }
    }

    /// Up to the start of the value.
    fn key(&mut self) -> Option<Vec<u8>> {
        let key = self.string()?;
        self.skip_space();
        let has_value = self.take(b":");
        self.skip_space();
        has_value.then_some(key)
    }

    /// As far as `strtod` understands it. What follows is not part of the number.
    fn number(&mut self) -> Option<f64> {
        let text = self.rest;
        let digits = |from: usize| {
            text[from.min(text.len())..].iter().take_while(|byte| byte.is_ascii_digit()).count()
        };
        let whole_at = usize::from(text.first() == Some(&b'-'));
        let whole = digits(whole_at);
        let mut end = whole_at + whole;
        if text.get(end) == Some(&b'.') {
            let fraction = digits(end + 1);
            if whole + fraction == 0 {
                return None;
            }
            end += 1 + fraction;
        } else if whole == 0 {
            return None;
        }
        if let Some(b'e' | b'E') = text.get(end) {
            let sign = usize::from(matches!(text.get(end + 1), Some(b'+' | b'-')));
            let exponent = digits(end + 1 + sign);
            if exponent > 0 {
                end += 1 + sign + exponent;
            }
        }
        self.rest = &text[end..];
        std::str::from_utf8(&text[..end]).ok()?.parse().ok()
    }

    /// `parse_string`. The end is found first, taking a backslash and the byte after it together.
    /// The second pass counts differently after `\u` without four digits, but then the text has
    /// already ended with a NUL; it can only still find that the string is wrong.
    fn string(&mut self) -> Option<Vec<u8>> {
        let text = self.rest.strip_prefix(b"\"")?;
        let mut end = 0;
        while *text.get(end)? != b'"' {
            end += if text[end] == b'\\' { 2 } else { 1 };
        }
        self.rest = &text[end + 1..];

        let mut out = Vec::new();
        let mut at = 0;
        while at < end {
            if text[at] != b'\\' {
                out.push(text[at]);
                at += 1;
                continue;
            }
            // At worst this is the closing quote.
            let escaped = match text[at + 1] {
                b'b' => 0x08,
                b'f' => 0x0c,
                b'n' => b'\n',
                b'r' => b'\r',
                b't' => b'\t',
                byte @ (b'"' | b'\\' | b'/') => byte,
                b'u' => {
                    let (letter, size) = utf16(&text[at..end])?;
                    out.extend(letter.encode_utf8(&mut [0; 4]).bytes());
                    at += size;
                    continue;
                }
                _ => return None,
            };
            out.push(escaped);
            at += 2;
        }
        out.truncate(until_nul(&out).len());
        Some(out)
    }
}

/// `utf16_literal_to_utf8`: `\uXXXX`, or two of them for a surrogate pair, and how long that is.
fn utf16(text: &[u8]) -> Option<(char, usize)> {
    let unit = |at: usize| text.get(at..at + 6).map(|unit| hex4(&unit[2..]));
    let first = unit(0)?;
    if !(0xd800..0xdc00).contains(&first) {
        // A second half alone is no letter.
        return char::from_u32(first).map(|letter| (letter, 6));
    }
    let second = unit(6)?;
    if &text[6..8] != b"\\u" || !(0xdc00..0xe000).contains(&second) {
        return None;
    }
    let letter = 0x10000 + ((first & 0x3ff) << 10 | second & 0x3ff);
    char::from_u32(letter).map(|letter| (letter, 12))
}

/// `parse_hex4`: 0 if there is something else.
fn hex4(digits: &[u8]) -> u32 {
    let digit = |&byte: &u8| char::from(byte).to_digit(16);
    digits.iter().try_fold(0, |value, byte| Some(value << 4 | digit(byte)?)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn again(text: &str) -> Option<String> {
        parse(text.as_bytes()).map(|value| String::from_utf8(value.to_text()).unwrap())
    }

    #[test]
    fn values() {
        for (text, want) in [
            (" [ 1 , true,null , \"a\" ] ", "[1,true,null,\"a\"]"),
            ("{\"a\":{},\"b\":[],\"a\":false}", "{\"a\":{},\"b\":[],\"a\":false}"),
            ("\u{feff}0", "0"),
            ("\x01\x1f1\x02", "1"),
            ("1\0rest", "1"),
            ("nullx", "null"),
            ("[1]]", "[1]"),
            ("1 2", "1"),
        ] {
            assert_eq!(again(text).as_deref(), Some(want), "{text}");
        }
        for text in [
            "",
            " ",
            "\u{feff}",
            "[",
            "]",
            "[1,]",
            "[,1]",
            "{",
            "{\"a\"}",
            "{\"a\":}",
            "{a:1}",
            "{\"a\":1,}",
            "nul",
            "True",
            "+1",
            ".5",
            "-",
            "-e5",
            "\"",
            "\"\\\"",
            "\"\\x\"",
        ] {
            assert_eq!(parse(text.as_bytes()), None, "{text}");
        }
    }

    #[test]
    fn numbers() {
        for (text, want) in [
            ("007", "7"),
            ("-0", "0"),
            ("1.", "1"),
            ("-.5", "-0.5"),
            ("0.1", "0.1"),
            ("1e3", "1000"),
            ("2147483648", "2147483648"),
            ("1e15", "1e+15"),
            ("123456789012345678", "1.2345678901234568e+17"),
            ("0.30000000000000004", "0.3"),
            ("2.98023223876953125e-08", "2.9802322387695312e-08"),
            ("1e400", "null"),
        ] {
            assert_eq!(again(text).as_deref(), Some(want), "{text}");
        }
        for text in ["1e", "1.5.2", "1-2", "0x10"] {
            assert_eq!(parse(format!("[{text}]").as_bytes()), None, "{text}");
        }
        let int = |text: &[u8]| parse(text).unwrap().int().unwrap();
        assert_eq!((int(b"-1.9"), int(b"3e9"), int(b"-1e999")), (-1, i32::MAX, i32::MIN));
        let int64 = |text: &[u8]| parse(text).unwrap().int64().unwrap();
        assert_eq!((int64(b"-1.9"), int64(b"9223372036854774784")), (-1, 9223372036854774784));
        assert_eq!((int64(b"9223372036854775807"), int64(b"-1e999")), (i64::MIN, i64::MIN));
    }

    #[test]
    fn strings() {
        let read = |text: &[u8]| parse(&[b"\"", text, b"\""].concat());
        for (text, want) in [
            (&b"\\\"\\\\\\/\\b\\f\\n\\r\\t"[..], &b"\"\\/\x08\x0c\n\r\t"[..]),
            (b"\\u0041\\u00e9\\u20AC\\ud83d\\ude00", "A\u{e9}\u{20ac}\u{1f600}".as_bytes()),
            (b"\n\xff\xc3", b"\n\xff\xc3"),
            (b"a\\u0000b", b"a"),
            (b"a\\uZZZZb", b"a"),
            // The second pass goes on in the middle of the last escape.
            (b"a\\uabc\\\\", b"a"),
            (b"a\\uabc\\\"n", b"a"),
        ] {
            assert_eq!(read(text), Some(Value::String(want.to_vec())), "{text:?}");
        }
        for text in [
            &b"\\u12"[..],
            b"\\udc00",
            b"\\ud83d",
            b"\\ud83dxxxxxx",
            b"\\ud83d\\u0041",
            b"\\uabc\\\\x",
        ] {
            assert_eq!(read(text), None, "{text:?}");
        }
        let text = Value::String(b"\"\\\x01\x7f\xff\n".to_vec()).to_text();
        assert_eq!(text, b"\"\\\"\\\\\\u0001\x7f\xff\\n\"");
    }

    #[test]
    fn depth() {
        let nested = |depth: usize| ["[".repeat(depth), "]".repeat(depth)].concat();
        assert!(parse(nested(1000).as_bytes()).is_some());
        assert!(parse(nested(1001).as_bytes()).is_none());
        assert!(parse("[".repeat(100_000).as_bytes()).is_none());
        let small_stack = std::thread::Builder::new().stack_size(1 << 18);
        let deep = || {
            let text = ["{\"\":[".repeat(500), "1".into(), "]}".repeat(500)].concat();
            parse(text.as_bytes()).is_some()
        };
        assert!(small_stack.spawn(deep).unwrap().join().unwrap());
    }

    #[test]
    fn lookup() {
        let value = parse(br#"{"A":1,"a":"x","a":2,"":true}"#).unwrap();
        assert_eq!(value.get("a").and_then(Value::string), Some(&b"x"[..]));
        assert_eq!(value.get("A").and_then(Value::int), Some(1));
        assert_eq!(value.get("").and_then(Value::bool), Some(true));
        assert!(value.get("b").is_none());
        assert!(parse(b"[1]").unwrap().get("").is_none());
    }
}
