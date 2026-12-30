//! Text description of a result; the exact counterpart of `Oracle::Dump`.

use std::fmt::Write;

#[derive(Default)]
pub struct Dump(String);

impl Dump {
    fn line(&mut self, key: &str, value: std::fmt::Arguments<'_>) {
        writeln!(self.0, "{key}={value}").expect("writing to a String");
    }

    pub fn int(&mut self, key: &str, value: impl Into<i64>) {
        self.line(key, format_args!("{}", value.into()));
    }

    #[allow(dead_code)] // for formats with single floats
    pub fn float(&mut self, key: &str, value: f32) {
        self.floats(key, &[value]);
    }

    #[allow(dead_code)]
    pub fn floats(&mut self, key: &str, values: &[f32]) {
        let hex: Vec<_> = values.iter().map(|v| format!("{:08x}", v.to_bits())).collect();
        self.line(key, format_args!("{}", hex.join(" ")));
    }

    pub fn text(&mut self, key: &str, value: &[u8]) {
        let mut text = String::new();
        for &byte in value {
            if (0x20..0x7f).contains(&byte) && byte != b'"' && byte != b'\\' {
                text.push(byte.into());
            } else {
                write!(text, "\\x{byte:02x}").expect("writing to a String");
            }
        }
        self.line(key, format_args!("\"{text}\""));
    }

    pub fn blob(&mut self, key: &str, data: &[u8]) {
        let hash = data.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        self.line(key, format_args!("{} bytes {hash:016x}", data.len()));
    }

    /// Record that C++ would have thrown here. Must be the last call.
    #[allow(dead_code)]
    pub fn exception(&mut self) {
        self.0.push_str("EXCEPTION\n");
    }

    pub fn into_text(self) -> String {
        self.0
    }
}
