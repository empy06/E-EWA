//! The text parser (`ParamClass::Parse`, `ParamRawArray::Parse`, `ParamFile::ParsePlainText`).
//!
//! There are no syntax errors that a caller of the C++ would notice. After one, the parser
//! drops the rest of the innermost class (or the array) and carries on in the class around it
//! from wherever the input is, which usually means that it soon hits the next error. What was
//! read up to then stays.

use poseidon_core::text::{truncate_to_buf, until_nul};
use poseidon_core::InStream;

use super::hooks::Files;
use super::number::{is_space, to_int};
use super::tree::{AccessMode, ClassId, Node, ParamFile};
use super::value::Value;
use super::{Messages, ParamError, MAX_DEPTH};

/// `WordBuf`: longer words are cut to 2047 bytes.
const WORD: usize = 2048;
const MAX_MESSAGES: usize = 100;

struct Word {
    text: Vec<u8>,
    quoted: bool,
    /// The return value of `GetWord`.
    found: bool,
}

/// What to do after one entry of a class.
enum Next {
    Entry,
    /// A nested class starts.
    Open(ClassId),
    /// The class ended with `}`.
    Close,
    /// C++ returns from the middle of `ParamClass::Parse`: end of input, or an error.
    Abandon,
}

struct Parser<'a, 'f> {
    input: &'f mut InStream<'a>,
    file: &'f mut ParamFile,
    messages: Messages,
}

impl ParamFile {
    /// `Parse(const char*)`: replace the entries with those of a text file. A file that does not
    /// exist is no error, and leaves the old entries.
    pub fn parse_file(&mut self, name: &[u8], files: &dyn Files) -> Result<Messages, ParamError> {
        self.set_name(name);
        if !files.exists(name) {
            return Ok(Messages::new());
        }
        self.parse(&files.preprocess(name).ok_or(ParamError::Preprocess)?)
    }

    /// `Parse(QIStream&)`: replace the entries with those in `text`, which must already be
    /// preprocessed. The name of the file and the access mode of the root stay.
    ///
    /// Bad input is not an error; see the messages. On [`ParamError::TooDeep`] nothing is left.
    pub fn parse(&mut self, text: &[u8]) -> Result<Messages, ParamError> {
        self.parse_from(&mut InStream::new(text))
    }

    /// Like [`Self::parse`], but from a stream. A `}` too many ends the config, and the stream
    /// stays behind it.
    pub fn parse_from(&mut self, input: &mut InStream<'_>) -> Result<Messages, ParamError> {
        self.clear_entries();
        self.evaluator.reset();
        let mut parser = Parser { input, file: self, messages: Messages::new() };
        let result = parser.classes();
        if !parser.input.eof() {
            parser.message("some input after the end of the config".into());
        }
        let messages = parser.messages;
        self.bind();
        if let Err(e) = result {
            self.clear_entries();
            return Err(e);
        }
        Ok(messages)
    }

    /// `ParsePlainText(const char*)`; see [`Self::parse_file`] and [`Self::parse_plain`].
    pub fn parse_plain_file(&mut self, name: &[u8], files: &dyn Files) -> Result<(), ParamError> {
        self.set_name(name);
        if files.exists(name) {
            self.parse_plain(&files.preprocess(name).ok_or(ParamError::Preprocess)?);
        }
        Ok(())
    }

    /// `ParsePlainText(QIStream&)`: add the words of a text as entries `Line1`, `Line2` and so
    /// on. White space ends a word, unless it is in quotes. Does not remove old entries, which
    /// take precedence.
    pub fn parse_plain(&mut self, text: &[u8]) -> Messages {
        self.parse_plain_from(&mut InStream::new(text))
    }

    /// Like [`Self::parse_plain`], but from a stream.
    pub fn parse_plain_from(&mut self, input: &mut InStream<'_>) -> Messages {
        let mut parser = Parser { input, file: self, messages: Messages::new() };
        for number in 1.. {
            if parser.skip_space().is_none() {
                break;
            }
            parser.input.unget();
            let word = parser.word(b" \t\r\n", WORD);
            parser.input.get();
            let node = Node::value(format!("Line{number}").into_bytes(), Value::text(&word.text));
            parser.add(ClassId::ROOT, node);
        }
        parser.messages
    }

    /// `Reload`: parse the file again under its old name and merge the result in.
    pub fn reload(&mut self, files: &dyn Files) -> Result<Messages, ParamError> {
        let name = self.name().to_vec();
        self.evaluator.reset();
        let mut source = Self::new();
        std::mem::swap(&mut source.evaluator, &mut self.evaluator);
        let result = source.parse_file(&name, files);
        std::mem::swap(&mut source.evaluator, &mut self.evaluator);
        let mut messages = result?;
        messages.extend(self.root_mut().update(source.root()));
        self.bind();
        Ok(messages)
    }
}

impl Parser<'_, '_> {
    fn message(&mut self, text: String) {
        if self.messages.len() < MAX_MESSAGES {
            self.messages.push(text);
        }
    }

    /// Report `found` in place of `wanted` inside `class`.
    fn unexpected(&mut self, class: ClassId, found: Option<u8>, wanted: &str) {
        let place = self.file.class(class).context(None);
        let found = found.map_or("end of file".into(), |c| format!("'{}'", char::from(c)));
        self.message(format!("{}: {found} instead of {wanted}", String::from_utf8_lossy(&place)));
    }

    /// The next byte that is not white space.
    fn skip_space(&mut self) -> Option<u8> {
        self.skip(is_space)
    }

    fn skip(&mut self, skip: impl Fn(u8) -> bool) -> Option<u8> {
        loop {
            match self.input.get() {
                Some(c) if skip(c) => {}
                c => return c,
            }
        }
    }

    /// Skip white space and semicolons.
    fn skip_end(&mut self) {
        self.skip(|c| is_space(c) || c == b';');
        self.input.unget();
    }

    /// `GetWord`. `ends` are the characters that end an unquoted word; so does a line end, and,
    /// because C++ uses `strchr`, a NUL.
    fn word(&mut self, ends: &[u8], size: usize) -> Word {
        let is_end = |c: u8| c == 0 || ends.contains(&c);
        let mut text = Vec::new();
        let mut c = self.skip_space();
        let quoted = c == Some(b'"');
        let mut closed = false;
        if quoted {
            loop {
                c = self.input.get();
                if c == Some(b'"') {
                    c = self.input.get();
                    if c != Some(b'"') {
                        self.input.unget();
                        closed = true;
                        break;
                    }
                }
                let Some(c) = c else {
                    self.message("end of file inside a string".into());
                    break;
                };
                if c == b'\n' || c == b'\r' {
                    self.message("end of line inside a string".into());
                }
                if text.len() < size - 1 {
                    text.push(c);
                }
            }
        } else {
            while let Some(byte) = c.filter(|&c| !is_end(c)) {
                if byte == b'\n' || byte == b'\r' {
                    // Only the end character may follow on a later line. Anything else is lost.
                    c = self.skip_space();
                    if !c.is_some_and(is_end) {
                        self.message("text after the end of a line".into());
                        c = None;
                    }
                    break;
                }
                if text.len() < size - 1 {
                    text.push(byte);
                }
                c = self.input.get();
            }
            if c.is_some() {
                self.input.unget();
            }
            let length = text.iter().rposition(|&c| !is_space(c)).map_or(0, |last| last + 1);
            text.truncate(length);
        }
        let found = closed || !text.is_empty();
        text.truncate(until_nul(&text).len());
        Word { text, quoted, found }
    }

    /// `GetAlphaWord`: letters, digits and underscores; may be empty.
    ///
    /// DIVERGENCE: C++ writes the end of a word of 2048 bytes or more behind its buffer. This
    /// keeps the first 2048 bytes, which is what C++ does if that causes no damage.
    fn name(&mut self) -> Vec<u8> {
        let mut name = Vec::new();
        let mut c = self.skip_space();
        while let Some(byte) = c.filter(|c| c.is_ascii_alphanumeric() || *c == b'_') {
            if name.len() < WORD {
                name.push(byte);
            }
            c = self.input.get();
        }
        self.input.unget();
        name
    }

    /// Skip to `wanted`. False, with the offending character lost, if something else comes first.
    fn expect(&mut self, class: ClassId, wanted: u8) -> bool {
        let c = self.skip_space();
        if c != Some(wanted) {
            self.unexpected(class, c, char::from(wanted).encode_utf8(&mut [0; 4]));
        }
        c == Some(wanted)
    }

    /// `ParamClass::Parse` of the root and, instead of recursion, of all classes in it.
    fn classes(&mut self) -> Result<(), ParamError> {
        let mut open = vec![ClassId::ROOT];
        while let Some(&class) = open.last() {
            match self.entry(class, open.len())? {
                Next::Entry => {}
                Next::Open(inner) if open.len() >= MAX_DEPTH => {
                    self.file.discard_from(inner);
                    return Err(ParamError::TooDeep);
                }
                Next::Open(inner) => open.push(inner),
                next @ (Next::Close | Next::Abandon) => {
                    if matches!(next, Next::Close) {
                        self.file.class_mut(class).check_inherited_access();
                    }
                    open.pop();
                    if let Some(&outer) = open.last() {
                        if !self.add(outer, Node::Class(class)) {
                            self.file.discard_from(class);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Add a parsed entry, unless the class already has one of that name. An entry called
    /// `access`, in this very spelling, sets the access mode: to 0 if it is not a value.
    fn add(&mut self, class: ClassId, mut node: Node) -> bool {
        let name = self.file.node_name(&node);
        if self.file.index_of(class, name).is_some() {
            let name = self.file.class(class).context(Some(name));
            self.message(format!("{}: already defined", String::from_utf8_lossy(&name)));
            return false;
        }
        if name == b"access" {
            self.file.node_mut(class).access = AccessMode(match &mut node {
                Node::Value { value, .. } => {
                    value.bind();
                    value.int(self.file)
                }
                Node::Class(_) => 0,
            });
        }
        self.file.node_mut(class).entries.push(node);
        true
    }

    /// One round of the loop in `ParamClass::Parse`.
    fn entry(&mut self, class: ClassId, depth: usize) -> Result<Next, ParamError> {
        match self.skip_space() {
            None => return Ok(Next::Abandon),
            Some(b'}') => {
                self.skip_end();
                return Ok(Next::Close);
            }
            Some(_) => self.input.unget(),
        }
        let name = self.name();
        let done = match name.as_slice() {
            b"class" => return Ok(self.class_header(class).map_or(Next::Abandon, Next::Open)),
            b"enum" => self.enumeration(class),
            b"__EXEC" => self.exec(class),
            // No white space is allowed in front of the bracket.
            _ => match self.input.get() {
                Some(b'[') => self.array(class, name, depth)?,
                c => self.value(class, name, c),
            },
        };
        Ok(done.map_or(Next::Abandon, |()| Next::Entry))
    }

    /// `class Name: Base {`
    fn class_header(&mut self, outer: ClassId) -> Option<ClassId> {
        let name = self.name();
        let mut c = self.skip_space();
        let mut base = None;
        if c == Some(b':') {
            let base_name = self.name();
            // The new class is not a member yet, so it can inherit from an outer class of the
            // same name.
            let found = self.file.find(outer, &base_name, true, true, None);
            base = found.and_then(|at| self.file.class_at(at));
            if base.is_none() {
                let class = self.file.class(outer).context(Some(&name));
                self.message(format!(
                    "{}: base class '{}' is not defined",
                    String::from_utf8_lossy(&class),
                    String::from_utf8_lossy(&base_name)
                ));
                return None;
            }
            c = self.skip_space();
        }
        if c != Some(b'{') {
            self.unexpected(outer, c, "{");
            return None;
        }
        let id = self.file.new_class(&name, Some(outer));
        self.file.node_mut(id).base = base;
        Some(id)
    }

    /// `enum Name { A, B };`. An enum with a value (`A = 5`) is an error, though clearly not by
    /// intention: C++ looks for the comma after the value in a variable that still holds the
    /// first character of the value. The constant itself is defined all the same.
    fn enumeration(&mut self, class: ClassId) -> Option<()> {
        self.name();
        if !self.expect(class, b'{') {
            return None;
        }
        let mut value = 0i32;
        loop {
            let name = self.name();
            let mut c = self.skip_space();
            if c == Some(b'=') {
                c = self.skip_space();
                self.input.unget();
                let word = self.word(b",}", WORD);
                value = to_int(self.file.evaluator.evaluate_float(&word.text));
            }
            self.file.evaluator.set_constant(&name, value as f32);
            value = value.wrapping_add(1);
            match c {
                Some(b',') => {}
                Some(b'}') => break,
                _ => {
                    self.unexpected(class, c, "}");
                    return None;
                }
            }
        }
        self.skip_end();
        Some(())
    }

    /// `__EXEC(statement)`
    fn exec(&mut self, class: ClassId) -> Option<()> {
        if !self.expect(class, b'(') {
            return None;
        }
        let word = self.word(b")", WORD);
        let c = self.input.get();
        if c != Some(b')') {
            self.unexpected(class, c, ")");
            return None;
        }
        self.skip_end();
        self.file.evaluator.execute(&word.text);
        Some(())
    }

    /// `name = value;` after the name; `c` is the character that follows it.
    fn value(&mut self, class: ClassId, name: Vec<u8>, c: Option<u8>) -> Option<()> {
        let c = if c.is_some_and(is_space) { self.skip_space() } else { c };
        if c != Some(b'=') {
            // C++ reads on to the end of the line to show it in the message.
            self.word(b"\n", 1024);
            self.unexpected(class, c, "=");
            return None;
        }
        let mut word = self.word(b";\n\r", WORD);
        let c = self.input.get();
        if !matches!(c, Some(b';' | b'\n' | b'\r')) {
            self.unexpected(class, c, ";");
            return None;
        }
        self.evaluate(&mut word, true);
        let number = if word.quoted { None } else { Value::number(&word.text) };
        let value = number.unwrap_or_else(|| Value::text(&word.text));
        self.add(class, Node::value(name, value));
        Some(())
    }

    /// Replace `__EVAL...` and `(...)` by their result. In quotes only `__EVAL` counts, but in
    /// arrays (`quotes_matter` is false) quotes make no difference.
    ///
    /// DIVERGENCE: C++ copies a result longer than 2047 bytes over the end of its buffer. Here
    /// it is cut off.
    fn evaluate(&self, word: &mut Word, quotes_matter: bool) {
        let expression = match word.text.strip_prefix(b"__EVAL") {
            Some(expression) => expression,
            None if word.text.starts_with(b"(") && !(quotes_matter && word.quoted) => &word.text,
            None => return,
        };
        let result = self.file.evaluator.evaluate_string(expression);
        word.text = truncate_to_buf(&result, WORD).to_vec();
    }

    /// `name[] = {...};` after the opening bracket.
    fn array(
        &mut self,
        class: ClassId,
        name: Vec<u8>,
        depth: usize,
    ) -> Result<Option<()>, ParamError> {
        if !self.expect(class, b']') || !self.expect(class, b'=') {
            return Ok(None);
        }
        let items = self.items(depth + 1)?;
        if !self.expect(class, b';') {
            return Ok(None);
        }
        self.add(class, Node::value(name, Value::Array(items)));
        Ok(Some(()))
    }

    /// `ParamRawArray::Parse`. An error ends the array but keeps its elements.
    fn items(&mut self, depth: usize) -> Result<Vec<Value>, ParamError> {
        if depth > MAX_DEPTH {
            return Err(ParamError::TooDeep);
        }
        let mut items = Vec::new();
        let c = self.skip_space();
        if c != Some(b'{') {
            self.message("array without '{'".into());
            return Ok(items);
        }
        loop {
            let first = self.skip_space();
            self.input.unget();
            if first == Some(b'{') {
                items.push(Value::Array(self.items(depth + 1)?));
            } else {
                let mut word = self.word(b",;}", WORD);
                let c = self.input.get();
                self.input.unget();
                if word.found || matches!(c, Some(b',' | b';')) {
                    self.evaluate(&mut word, false);
                    items.push(Value::detect(&word.text));
                }
            }
            match self.skip_space() {
                Some(b',' | b';') => {}
                Some(b'}') => break,
                c => {
                    let found = c.map_or("end of file".into(), |c| char::from(c).to_string());
                    self.message(format!("{found} instead of ',' in an array"));
                    return Ok(items);
                }
            }
        }
        self.skip_space();
        self.input.unget();
        Ok(items)
    }
}
