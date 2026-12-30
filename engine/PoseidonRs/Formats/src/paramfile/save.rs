//! Writing configs as text (`Save`).

use super::number::{atof, format_f, format_g, is_number};
use super::tree::{Class, Entry, ParamFile};
use super::value::{Value, ValueRef};

const LINE: &[u8] = b"\r\n";

impl ParamFile {
    /// `Save(QOStream&, int)`
    pub fn to_text(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.root().entries().for_each(|entry| save_entry(entry, 0, &mut out));
        out
    }
}

impl Class<'_> {
    /// `ParamClass::Save`: this class as text, with `indent` tabs in front.
    pub fn save(self, indent: usize, out: &mut Vec<u8>) {
        tabs(indent, out);
        out.extend(b"class ");
        out.extend(self.name());
        if let Some(base) = self.base() {
            out.extend(b": ");
            out.extend(base.name());
        }
        out.extend(LINE);
        tabs(indent, out);
        out.extend(b"{\r\n");
        self.entries().for_each(|entry| save_entry(entry, indent + 1, out));
        tabs(indent, out);
        out.extend(b"};\r\n");
    }
}

fn tabs(count: usize, out: &mut Vec<u8>) {
    out.resize(out.len() + count, b'\t');
}

fn save_entry(entry: Entry<'_>, indent: usize, out: &mut Vec<u8>) {
    if let Some(class) = entry.as_class() {
        class.save(indent, out);
    } else if let Some(value) = entry.as_value() {
        tabs(indent, out);
        out.extend(entry.name());
        out.extend(if entry.is_array() { &b"[]="[..] } else { b"=" });
        save_value(value, indent, out);
        out.extend(b";\r\n");
    }
}

fn save_value(value: ValueRef<'_>, indent: usize, out: &mut Vec<u8>) {
    match value.value() {
        // The parser does not know any other escapes.
        Value::Text(text) => {
            out.push(b'"');
            for &c in text.as_bytes() {
                out.extend(if c == b'"' { &b"\"\""[..] } else { std::slice::from_ref(&c) });
            }
            out.push(b'"');
        }
        Value::Float(value) => out.extend(float(*value).as_bytes()),
        Value::Int(value) => out.extend(value.to_string().as_bytes()),
        Value::Array(_) => save_array(value, indent, out),
    }
}

/// `%f` if that is exact, or else enough digits to be exact.
fn float(value: f32) -> String {
    let text = format_f(value);
    if atof(text.as_bytes()) as f32 == value {
        return text;
    }
    let mut text = format_g(value, 9);
    if !text.contains(['.', 'e', 'E', 'n', 'N']) {
        text.push_str(".0"); // stay a float
    }
    text
}

/// Numbers go on one line. If there is anything else, every element gets its own line; those
/// of nested arrays are not indented further.
fn save_array(array: ValueRef<'_>, indent: usize, out: &mut Vec<u8>) {
    let is_plain =
        |item: ValueRef<'_>| !matches!(item.value(), Value::Array(_)) && is_number(&item.text());
    let lines = !array.items().all(is_plain);
    if lines {
        out.extend(LINE);
        tabs(indent, out);
    }
    out.push(b'{');
    if lines {
        out.extend(LINE);
    }
    let last = array.len().saturating_sub(1);
    for (i, item) in array.items().enumerate() {
        if lines {
            tabs(indent + 1, out);
        }
        save_value(item, indent, out);
        if i < last {
            out.push(b',');
        }
        if lines {
            out.extend(LINE);
        }
    }
    if lines {
        tabs(indent, out);
    }
    out.push(b'}');
}
