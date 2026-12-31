//! `SAXParser` (`XML/Xml.cpp`): the XML of squad files.
//!
//! It is far from complete. Comments, declarations and all else that does not start with a letter
//! or digit is skipped up to the next `>`, names of elements end at the first other character, and
//! nothing checks that elements are closed.

use poseidon_core::text::{eq_ignore_case, until_nul};
use poseidon_core::InStream;

use super::atoi;

/// The sizes of the buffers in C++, without the NUL. What is longer is cut off.
const MAX_WORD: usize = 255;
const MAX_TEXT: usize = 2047;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Names and values of attributes, also those that occur twice.
    Start {
        name: Vec<u8>,
        attributes: Vec<(Vec<u8>, Vec<u8>)>,
    },
    End(Vec<u8>),
    /// Text between tags. Never empty.
    Characters(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// None, one, or start and end of an element without content.
    Events(Vec<Event>),
    EndOfDocument,
    /// The stream had failed already, or an attribute has no name.
    Failed,
}

/// Read up to the end of the next tag, or up to the next `<`. Reading a document is calling this
/// until it returns something else than events.
pub fn next(input: &mut InStream) -> Step {
    let first = input.get();
    if input.eof() {
        return Step::EndOfDocument;
    }
    if input.fail() {
        return Step::Failed;
    }
    if first != Some(b'<') {
        input.unget();
        let text = text(input);
        let event = (!text.is_empty()).then_some(Event::Characters(text));
        return Step::Events(event.into_iter().collect());
    }

    let mut events = Vec::new();
    match input.get() {
        Some(b'/') => events.push(Event::End(tag(input))),
        Some(c) if c.is_ascii_alphanumeric() => {
            input.unget();
            let name = tag(input);
            let mut attributes = Vec::new();
            let end = loop {
                skip_spaces(input);
                let end = input.get();
                input.unget();
                if let Some(b'>' | b'/') = end {
                    break end;
                }
                let name = attribute_name(input);
                if name.is_empty() {
                    return Step::Failed;
                }
                attributes.push((name, attribute_value(input)));
            };
            events.push(Event::Start { name: name.clone(), attributes });
            if end == Some(b'/') {
                events.push(Event::End(name));
                input.get();
            }
        }
        // Of "<>" this is the '>', so all up to the next one is skipped.
        _ => {}
    }
    while !matches!(input.get(), None | Some(b'>')) {}
    Step::Events(events)
}

const fn is_space(c: u8) -> bool {
    c <= b' '
}

fn skip_spaces(input: &mut InStream) {
    while input.get().is_some_and(is_space) {}
    input.unget();
}

fn push(word: &mut Vec<u8>, c: u8, max: usize) {
    if word.len() < max {
        word.push(c);
    }
}

/// Bytes up to one that does not belong to it, which is left in the stream.
fn word(input: &mut InStream, belongs: impl Fn(u8) -> bool) -> Vec<u8> {
    let mut word = Vec::new();
    while let Some(c) = input.get().filter(|&c| belongs(c)) {
        push(&mut word, c, MAX_WORD);
    }
    input.unget();
    word
}

fn tag(input: &mut InStream) -> Vec<u8> {
    word(input, |c| c.is_ascii_alphanumeric())
}

fn attribute_name(input: &mut InStream) -> Vec<u8> {
    word(input, |c| !is_space(c) && c != b'=')
}

/// Empty if there is none, or if it has no quotes; then it is read as the next name.
fn attribute_value(input: &mut InStream) -> Vec<u8> {
    skip_spaces(input);
    if input.get() != Some(b'=') {
        input.unget();
        return Vec::new();
    }
    skip_spaces(input);
    let Some(quote @ (b'"' | b'\'')) = input.get() else {
        input.unget();
        return Vec::new();
    };
    let mut value = Vec::new();
    while let Some(mut c) = input.get() {
        if c == b'&' {
            c = entity(input);
        }
        // Also ends at an entity for the quote.
        if input.eof() || c == quote {
            break;
        }
        push(&mut value, c, MAX_WORD);
    }
    until_nul(&value).to_vec()
}

/// What stands for a character, after the `&`: everything up to the next `;`, or to the end.
fn entity(input: &mut InStream) -> u8 {
    let mut name = Vec::new();
    while let Some(c) = input.get().filter(|&c| c != b';') {
        push(&mut name, c, MAX_WORD);
    }
    let name = until_nul(&name);
    if let Some(number) = name.strip_prefix(b"#") {
        return atoi(number) as u8;
    }
    let known: [(&[u8], u8); 5] =
        [(b"amp", b'&'), (b"apos", b'\''), (b"quot", b'"'), (b"lt", b'<'), (b"gt", b'>')];
    known.iter().find(|(known, _)| eq_ignore_case(name, known)).map_or(b'?', |&(_, c)| c)
}

/// Up to the next tag, without white space around it and at the ends of lines.
fn text(input: &mut InStream) -> Vec<u8> {
    skip_spaces(input);
    let mut text = Vec::new();
    while let Some(c) = input.get().filter(|&c| c != b'<') {
        if c == b'\n' {
            while text.last() == Some(&b' ') {
                text.pop();
            }
            if text.is_empty() {
                continue;
            }
        }
        match c {
            b'\r' => {}
            b'&' => push(&mut text, entity(input), MAX_TEXT),
            c if is_space(c) => push(&mut text, b' ', MAX_TEXT),
            c => push(&mut text, c, MAX_TEXT),
        }
    }
    input.unget();
    while text.last().is_some_and(|&c| is_space(c)) {
        text.pop();
    }
    text.truncate(until_nul(&text).len());
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In a short form, with the way it ended.
    fn read(text: &[u8]) -> String {
        let show = |text: &[u8]| String::from_utf8_lossy(text).into_owned();
        let mut input = InStream::new(text);
        let mut out = String::new();
        loop {
            match next(&mut input) {
                Step::EndOfDocument => return out + ".",
                Step::Failed => return out + "!",
                Step::Events(events) => events.into_iter().for_each(|event| match event {
                    Event::Start { name, attributes } => {
                        out += &format!("<{}", show(&name));
                        for (name, value) in attributes {
                            out += &format!(" {}={}", show(&name), show(&value));
                        }
                        out += ">";
                    }
                    Event::End(name) => out += &format!("</{}>", show(&name)),
                    Event::Characters(text) => out += &format!("[{}]", show(&text)),
                }),
            }
        }
    }

    #[test]
    fn squad_file() {
        let text = b"<?xml version=\"1.0\"?>\r\n<!DOCTYPE squad SYSTEM \"squad.dtd\">\r\n\
            <squad nick=\"AB\">\r\n  <name>A &amp; B</name>\r\n  <member id='1' nick = \"x\"/>\r\n\
            </squad>\r\n";
        let want = "<squad nick=AB><name>[A & B]</name><member id=1 nick=x></member></squad>.";
        assert_eq!(read(text), want);
    }

    #[test]
    fn text_and_entities() {
        for (text, want) in [
            ("a  \r\n  b\t c ", "[a   b  c]."),
            ("a&LT;b&#65;&#0321;&nope;", "[a<bAA?]."),
            ("a&#0;b", "[a]."),
            ("a&#32;", "[a]."),
            ("a&amp", "[a&]."),
            ("<a b='1&#39; c='2'>", "<a b=1 c=2>."),
            ("<a b='&quot;&apos;>", "<a b=\">."),
            ("<a b='&apos'>;x", "!"),
        ] {
            assert_eq!(read(text.as_bytes()), want, "{text}");
        }
    }

    #[test]
    fn damaged_tags() {
        for (text, want) in [
            ("", "."),
            ("<", "."),
            ("<>a<b>", "."),
            ("<>a>b", "[b]."),
            ("<a", "!"),
            ("<a b", "!"),
            ("<a b>", "!"),
            ("<a =1>", "!"),
            ("<a b=1 c>", "!"),
            ("<a-b>x", "!"),
            ("<a b=1 >", "<a b= 1=>."),
            ("<a/ b>c", "<a></a>[c]."),
            ("</a b>c", "</a>[c]."),
            ("<-- a > b -->", "[b -->]."),
        ] {
            assert_eq!(read(text.as_bytes()), want, "{text}");
        }
    }

    #[test]
    fn long_words_are_cut() {
        let long = "x".repeat(3000);
        let word = "x".repeat(255);
        let want = format!("<{word} {word}={word}>[{}].", "x".repeat(2047));
        assert_eq!(read(format!("<{long} {long}='{long}'>{long}").as_bytes()), want);
    }

    #[test]
    fn failed_stream() {
        assert_eq!(next(&mut InStream::closed()), Step::EndOfDocument);
        assert_eq!(next(&mut InStream::resume(b"<a>", 0, true, false)), Step::Failed);
    }
}
