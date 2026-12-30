//! The C-style preprocessor for configs and scripts: `engine/Poseidon/IO/PreprocC/`, and the
//! `FilePreprocessor` behind the script command `preprocessFile`
//! (`Game/Commands/GameStateExtWorldConfig.cpp`).
//!
//! It knows `#include`, `#define`, `#undef`, `#ifdef`, `#ifndef`, `#else` and `#endif`; any other
//! directive is an error, `#if` included. It is not a C preprocessor, and texts depend on where it
//! differs:
//!
//! * A line end is written before each line, the first line of every file included, but not before
//!   a directive. Directives and the line ends in block comments are missing from the output, so
//!   its lines do not match those of the source.
//! * Conditionals inside a skipped part are not counted, so the first `#endif` ends it. An
//!   `#endif` in an included file closes a conditional of the including file and drops the rest of
//!   the included one.
//! * Commas inside nested brackets or quotes of a macro argument are lost, and a macro without
//!   parameters cannot be called with `()`.
//! * A bad macro call is not an error: the output just continues with what follows it.
//! * `#undef` can stop another macro from expanding (see `MacroTable::undef`).
//!
//! Left out: finding and opening files, which is the caller's [`Source`]; the fallback
//! `PreprocessorFunctions` of `IPreproc.hpp`, which copies the file unchanged; and
//! `ParamFileUsePreprocC.cpp`, which only makes this preprocessor the default one.

mod lexer;
mod macros;

use std::collections::HashMap;
use std::rc::Rc;

use poseidon_core::{text, InStream};

use lexer::{next_token, scan_string, skip_blanks, skip_block_comment, skip_line_comment, Token};
use macros::{Macro, MacroTable};

/// Gives the bytes of an included file, or `None` if it does not exist.
///
/// Names arrive as this module resolved them, with their separators and case unchanged:
/// `QIFStreamB` accepts both slashes and ignores case, so a source should too. It may be asked for
/// a second name when the first does not exist. A file that exists but cannot be read is an empty
/// one to C++.
pub type Source<'s> = dyn FnMut(&[u8]) -> Option<Vec<u8>> + 's;

/// C++ sets a limit of 20 but never checks it. On Linux it runs out of file handles after about
/// this many.
const MAX_INCLUDE_DEPTH: usize = 1000;
/// C++ runs out of stack after about 30000 levels with the 8 MB of Linux. Large configs can get
/// deep without any mistake, by defining each number as the one before plus one.
const MAX_MACRO_DEPTH: usize = 20_000;
/// Bytes read and written, plus [`TOKEN_WORK`] for each token.
const MAX_WORK: usize = 1 << 28;
const TOKEN_WORK: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    IncludeNotFound,
    IncludeSyntax,
    IncludeDepth,
    DefineSyntax,
    /// `#else` or `#endif` without a conditional.
    StrayConditional,
    UnknownDirective,
    /// `#ifdef`, `#ifndef` or `#undef` without a name.
    NameExpected,
    /// The conditional ended with a second `#else`, or with the file.
    MissingEndIf,
    /// The conditional ended with the file. C++ reports failure without a reason here.
    UnterminatedConditional,
    /// Also an unterminated conditional. A bad macro call does not stop anything, but C++ then
    /// reports the last one: here, too many arguments, or any for a macro without parameters.
    TooManyArguments,
    /// Like [`ErrorKind::TooManyArguments`].
    TooFewArguments,
    /// Like [`ErrorKind::TooManyArguments`], with a call that the end of the file cut off.
    UnexpectedEnd,
    /// Macros nested too deeply. This and the next one do not exist in C++.
    MacroDepth,
    TooMuchWork,
}

impl ErrorKind {
    /// `PreprocessError`, which C++ shows to the user. `None` for errors C++ does not have.
    pub const fn code(self) -> Option<i32> {
        Some(match self {
            Self::UnterminatedConditional => 0,
            Self::IncludeNotFound => 1,
            Self::IncludeSyntax => 2,
            Self::IncludeDepth => 3,
            Self::DefineSyntax => 4,
            Self::StrayConditional => 6,
            Self::UnknownDirective => 7,
            Self::UnexpectedEnd => 8,
            Self::TooManyArguments => 9,
            Self::TooFewArguments => 10,
            Self::NameExpected => 11,
            Self::MissingEndIf => 12,
            Self::MacroDepth | Self::TooMuchWork => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    /// As written in the `#include`, or the name given to [`preprocess`]. For
    /// [`ErrorKind::IncludeNotFound`] this is the missing file.
    pub file: Vec<u8>,
    /// Line ends passed in `file` so far. As in C++ it can be off after an include, and by one at
    /// the end of a file.
    pub line: u32,
    /// What had been written before the error.
    pub output: Vec<u8>,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self.kind {
            ErrorKind::IncludeNotFound => "file not found",
            ErrorKind::IncludeSyntax => "bad #include",
            ErrorKind::IncludeDepth => "too many nested includes",
            ErrorKind::DefineSyntax => "bad #define",
            ErrorKind::StrayConditional => "#else or #endif without #ifdef",
            ErrorKind::UnknownDirective => "unknown directive",
            ErrorKind::NameExpected => "directive needs a name",
            ErrorKind::MissingEndIf | ErrorKind::UnterminatedConditional => "missing #endif",
            ErrorKind::TooManyArguments => "missing #endif, after a macro with too many arguments",
            ErrorKind::TooFewArguments => "missing #endif, after a macro with too few arguments",
            ErrorKind::UnexpectedEnd => "missing #endif, after an unfinished macro call",
            ErrorKind::MacroDepth => "macros nested too deeply",
            ErrorKind::TooMuchWork => "too much text after expansion",
        };
        write!(f, "{} line {}: {what}", text::display(&self.file), self.line)
    }
}

impl std::error::Error for Error {}

/// `CPreprocessorFunctions`, used for configs. `name` is the name `data` was opened with; if the
/// file does not exist, C++ fails before it gets here.
///
/// An include name is tried as written first, then relative to the including file.
///
/// ```
/// let mut source = |name: &[u8]| (name == b"cfg/a.hpp").then(|| b"#define A 1".to_vec());
/// let text = b"#include \"a.hpp\"\nx = A;";
/// let output = poseidon_formats::preproc::preprocess(b"cfg/main.cpp", text, &mut source);
/// assert_eq!(output.unwrap(), b"\nx = 1;");
/// ```
pub fn preprocess(name: &[u8], data: &[u8], source: &mut Source<'_>) -> Result<Vec<u8>, Error> {
    run(name, data, source, true)
}

/// `FilePreprocessor`, used for scripts: include names are only tried as written. On an error the
/// script command returns an empty string.
pub fn preprocess_script(
    name: &[u8],
    data: &[u8],
    source: &mut Source<'_>,
) -> Result<Vec<u8>, Error> {
    run(name, data, source, false)
}

fn run(
    name: &[u8],
    data: &[u8],
    source: &mut Source<'_>,
    relative_includes: bool,
) -> Result<Vec<u8>, Error> {
    let mut preprocessor = Preprocessor {
        source,
        relative_includes,
        open_files: Vec::new(),
        macros: MacroTable::new(),
        arguments: Vec::new(),
        token: Token::NewLine,
        text: Vec::new(),
        file: Vec::new(),
        line: 0,
        error: None,
        macro_depth: 0,
        work: 0,
    };
    let mut output = Vec::new();
    preprocessor.start_file(text::until_nul(name));
    let kind = match preprocessor.scan(text::until_nul(name).to_vec(), data, &mut output) {
        Ok(true) => return Ok(output),
        Ok(false) => preprocessor.error.unwrap_or(ErrorKind::UnterminatedConditional),
        Err(limit) => limit,
    };
    let Preprocessor { file, line, .. } = preprocessor;
    Err(Error { kind, file, line, output })
}

/// Where to look for `name` if it does not exist as written.
///
/// The folder ends at the last slash; only a parent without any slash is split at a backslash.
fn beside(parent: &[u8], name: &[u8]) -> Option<Vec<u8>> {
    let last = |separator| parent.iter().rposition(|&byte| byte == separator);
    let folder = &parent[..last(b'/').or_else(|| last(b'\\'))?];
    (!folder.is_empty()).then(|| [folder, b"/", name].concat())
}

/// A conditional in the file being read.
struct Conditional {
    /// Whether the first part is copied.
    first: bool,
    in_else: bool,
}

/// A macro ready to expand.
struct Call {
    name: Vec<u8>,
    value: Rc<[u8]>,
    /// `None` when used without brackets; parameters then stay as they are.
    arguments: Option<Arguments>,
}

type Arguments = HashMap<Rc<[u8]>, Vec<u8>>;

/// Continue on a new piece of stack if little is left. Threads have between 1 and 8 MB, which is
/// not enough for the limits above.
fn with_stack<T>(f: impl FnOnce() -> T) -> T {
    stacker::maybe_grow(64 << 10, 1 << 20, f)
}

/// `Err` is a limit C++ does not have; all other errors are `false`, as in C++.
///
/// DIVERGENCE: C++ overflows its stack on deep macro calls. On macros that keep doubling their text it crashes when a text reaches 256 MB, or runs for
/// ever. With endless includes it goes on until it runs out of stack or file handles; in the
/// second case the last file counts as empty and the call succeeds with all the text so far. Rust
/// stops a little earlier, with [`ErrorKind::MacroDepth`], [`ErrorKind::TooMuchWork`] or
/// [`ErrorKind::IncludeDepth`].
type Limited<T> = Result<T, ErrorKind>;

struct Preprocessor<'a, 's> {
    source: &'a mut Source<'s>,
    relative_includes: bool,
    /// Resolved names of the files being read.
    open_files: Vec<Vec<u8>>,
    macros: MacroTable,
    /// Arguments of the macros being expanded, innermost last. Inner macros see the outer ones.
    arguments: Vec<Arguments>,
    /// The current token. It is shared by all inputs, and `text` survives the end of an input.
    token: Token,
    text: Vec<u8>,
    file: Vec<u8>,
    line: u32,
    /// The last error, even if it did not stop anything.
    error: Option<ErrorKind>,
    /// Macros being expanded or having their arguments read.
    macro_depth: usize,
    work: usize,
}

impl Preprocessor<'_, '_> {
    fn spend(&mut self, work: usize) -> Limited<()> {
        self.work += work;
        if self.work > MAX_WORK {
            return Err(ErrorKind::TooMuchWork);
        }
        Ok(())
    }

    fn read(&mut self, input: &mut InStream<'_>) -> Limited<()> {
        self.token = next_token(input, &mut self.text);
        // Also at the end of the input, where `text` is the previous one.
        self.line += u32::from(self.text.contains(&b'\n'));
        self.spend(TOKEN_WORK)
    }

    fn write_text(&mut self, output: &mut Vec<u8>) -> Limited<()> {
        output.extend_from_slice(&self.text);
        self.spend(self.text.len())
    }

    fn fail(&mut self, error: ErrorKind) -> Limited<bool> {
        self.error = Some(error);
        Ok(false)
    }

    /// The part of `Process` before the file is opened.
    ///
    /// DIVERGENCE: at the start `text` is uninitialised in C++, which can put the line number of an
    /// empty file off by one. Here it is empty.
    fn start_file(&mut self, name: &[u8]) {
        self.line = 0;
        self.error = None;
        self.file = name.to_vec();
        self.token = Token::NewLine;
    }

    /// `GlobalScan` for one file. False means `error` is set, or that the file ended inside a
    /// conditional.
    fn scan(&mut self, name: Vec<u8>, data: &[u8], output: &mut Vec<u8>) -> Limited<bool> {
        self.spend(data.len())?;
        self.open_files.push(name);
        let done = self.scan_blocks(&mut InStream::new(data), output);
        self.open_files.pop();
        done
    }

    fn scan_blocks(&mut self, input: &mut InStream<'_>, output: &mut Vec<u8>) -> Limited<bool> {
        // C++ recurses for each conditional. Only the innermost one can be skipped, because
        // conditionals are not recognised while skipping.
        let mut open = Vec::<Conditional>::new();
        let mut copying = true;
        let mut quoted = false;
        loop {
            match self.token {
                Token::End => return Ok(self.finish_file(open.is_empty())),
                Token::Quote => quoted = !quoted,
                _ => {}
            }
            match self.token {
                Token::NewLine if !quoted => {
                    skip_blanks(input);
                    self.read(input)?;
                    if self.token != Token::Hash {
                        if copying {
                            output.push(b'\n');
                        }
                        continue;
                    }
                    self.read(input)?;
                    skip_blanks(input);
                    let done = match self.token {
                        Token::IfDef | Token::IfNDef if copying => {
                            let when_defined = self.token == Token::IfDef;
                            self.read(input)?;
                            if self.token != Token::Name {
                                return self.fail(ErrorKind::NameExpected);
                            }
                            copying = self.is_defined()? == when_defined;
                            open.push(Conditional { first: copying, in_else: false });
                            self.read(input)?;
                            true
                        }
                        Token::Else | Token::EndIf => self.fail(ErrorKind::StrayConditional)?,
                        _ => self.directive(input, copying, output)?,
                    };
                    if done {
                        continue;
                    }
                    if self.error != Some(ErrorKind::StrayConditional) {
                        return Ok(false);
                    }
                    // An #else or #endif, of this file or of an included one.
                    let Some(conditional) = open.last_mut() else { return Ok(false) };
                    if self.token == Token::EndIf {
                        open.pop();
                        copying = true;
                    } else if conditional.in_else {
                        return self.fail(ErrorKind::MissingEndIf);
                    } else {
                        conditional.in_else = true;
                        copying = !conditional.first;
                    }
                    self.read(input)?;
                }
                Token::BlockComment if !quoted => {
                    self.line += skip_block_comment(input);
                    self.read(input)?;
                }
                Token::LineComment if !quoted => {
                    skip_line_comment(input);
                    self.read(input)?;
                }
                Token::Name if !quoted && copying => {
                    self.expand(input, output)?;
                }
                _ => {
                    if copying {
                        self.write_text(output)?;
                    }
                    self.read(input)?;
                }
            }
        }
    }

    fn finish_file(&mut self, closed: bool) -> bool {
        // C++ looks at `error` to see how a block ended, and an earlier #else or #endif leaves
        // its mark there.
        if !closed && self.error == Some(ErrorKind::StrayConditional) {
            self.error = Some(ErrorKind::MissingEndIf);
        }
        closed
    }

    /// The directives that do not depend on conditionals.
    fn directive(
        &mut self,
        input: &mut InStream<'_>,
        copying: bool,
        output: &mut Vec<u8>,
    ) -> Limited<bool> {
        let directive = self.token;
        match directive {
            Token::Include | Token::Define | Token::Undef | Token::IfDef | Token::IfNDef => {}
            _ => return self.fail(ErrorKind::UnknownDirective),
        }
        if !copying {
            return Ok(true);
        }
        self.read(input)?;
        match directive {
            Token::Include => self.include(input, output),
            Token::Define => self.define(input),
            _ => self.undef(input),
        }
    }

    fn is_defined(&mut self) -> Limited<bool> {
        self.spend(self.macros.lookup_cost(&self.text))?;
        Ok(self.macros.get(&self.text).is_some())
    }

    fn include(&mut self, input: &mut InStream<'_>, output: &mut Vec<u8>) -> Limited<bool> {
        let end = match self.token {
            Token::Quote => b'"',
            Token::Less => b'>',
            _ => return self.fail(ErrorKind::IncludeSyntax),
        };
        self.text = scan_string(input, end);
        let line = self.line;
        let file = self.file.clone();

        let written = self.text.clone();
        self.start_file(&written);
        let mut found = (self.source)(&written).map(|data| (written.clone(), data));
        if found.is_none() && self.relative_includes {
            let parent = self.open_files.last();
            if let Some(resolved) = parent.and_then(|parent| beside(parent, &written)) {
                found = (self.source)(&resolved).map(|data| (resolved, data));
            }
        }
        let Some((resolved, data)) = found else { return self.fail(ErrorKind::IncludeNotFound) };
        if self.open_files.len() >= MAX_INCLUDE_DEPTH {
            return Err(ErrorKind::IncludeDepth);
        }
        if !with_stack(|| self.scan(resolved, &data, output))? {
            return Ok(false);
        }

        // The closing quote, or more of a name that was too long.
        self.read(input)?;
        self.line = line;
        self.file = file;
        self.read(input)?;
        Ok(true)
    }

    /// The token after `#define` becomes the name, whatever it is.
    fn define(&mut self, input: &mut InStream<'_>) -> Limited<bool> {
        let name = self.text.clone();
        self.spend(self.macros.lookup_cost(&name))?;
        self.read(input)?;
        let mut params = Vec::new();
        if self.token == Token::Left {
            skip_blanks(input);
            self.read(input)?;
            while self.token == Token::Name {
                params.push(self.text.as_slice().into());
                skip_blanks(input);
                self.read(input)?;
                if self.token == Token::Comma {
                    skip_blanks(input);
                    self.read(input)?;
                }
            }
            if self.token != Token::Right {
                return self.fail(ErrorKind::DefineSyntax);
            }
            skip_blanks(input);
            self.read(input)?;
        }
        if self.text.first() == Some(&b' ') {
            skip_blanks(input);
            self.read(input)?;
        }
        let mut value = Vec::new();
        loop {
            match self.token {
                Token::NewLine | Token::End => break,
                Token::LineComment => skip_line_comment(input),
                Token::BlockComment => self.line += skip_block_comment(input),
                Token::LineBreak => {}
                _ => self.write_text(&mut value)?,
            }
            self.read(input)?;
        }
        let (params, value) = (params.into(), value.into());
        self.macros.define(Macro { name, params, value, blocked: false });
        Ok(true)
    }

    fn undef(&mut self, input: &mut InStream<'_>) -> Limited<bool> {
        if self.token != Token::Name {
            return self.fail(ErrorKind::NameExpected);
        }
        self.spend(self.macros.lookup_cost(&self.text))?;
        self.macros.undef(&self.text);
        self.read(input)?;
        Ok(true)
    }

    /// `TryExpandMacro`: write the current name, or what it stands for, and read on. False if
    /// there is an error, but only macro arguments care.
    fn expand(&mut self, input: &mut InStream<'_>, output: &mut Vec<u8>) -> Limited<bool> {
        if self.macro_depth == MAX_MACRO_DEPTH {
            return Err(ErrorKind::MacroDepth);
        }
        self.macro_depth += 1;
        let done = with_stack(|| self.expand_name(input, output));
        self.macro_depth -= 1;
        done
    }

    fn expand_name(&mut self, input: &mut InStream<'_>, output: &mut Vec<u8>) -> Limited<bool> {
        self.spend(self.arguments.len())?;
        let argument = self.arguments.iter().rev().find_map(|scope| scope.get(&self.text[..]));
        if let Some(argument) = argument {
            output.extend_from_slice(argument);
            let written = argument.len();
            self.spend(written)?;
            self.read(input)?;
            return Ok(true);
        }
        let Some(Call { name, value, arguments }) = self.call(input)? else {
            // After a bad call this is the token that follows it.
            self.write_text(output)?;
            self.read(input)?;
            return Ok(self.error.is_none());
        };
        let has_arguments = arguments.is_some();
        self.arguments.extend(arguments);
        self.set_blocked(&name, true);
        let after = (self.token, self.text.clone());

        let mut value = InStream::new(&value);
        let mut quoted = false;
        let mut last = Token::Other;
        self.read(&mut value)?;
        while self.token != Token::End {
            if self.token == Token::Quote {
                quoted = !quoted;
            }
            if quoted {
                self.write_text(output)?;
                self.read(&mut value)?;
            } else if self.token == Token::Name {
                let stringify = last == Token::Hash;
                output.extend(stringify.then_some(b'"'));
                self.expand(&mut value, output)?;
                output.extend(stringify.then_some(b'"'));
                last = Token::Name;
            } else {
                if !matches!(self.token, Token::Hash | Token::HashHash) {
                    self.write_text(output)?;
                }
                last = self.token;
                self.read(&mut value)?;
            }
        }

        (self.token, self.text) = after;
        self.set_blocked(&name, false);
        if has_arguments {
            self.arguments.pop();
        }
        Ok(self.error.is_none())
    }

    fn set_blocked(&mut self, name: &[u8], blocked: bool) {
        if let Some(item) = self.macros.get_mut(name) {
            item.blocked = blocked;
        }
    }

    /// `CreateExpandMacro`: look up the current name and read its arguments, if there are any.
    /// `None` if it is no macro or the call is wrong.
    fn call(&mut self, input: &mut InStream<'_>) -> Limited<Option<Call>> {
        self.spend(self.macros.lookup_cost(&self.text))?;
        let Some(found) = self.macros.get(&self.text).filter(|found| !found.blocked) else {
            return Ok(None);
        };
        let Macro { name, params, value, .. } = found.clone();
        self.read(input)?;
        if self.token != Token::Left {
            return Ok(Some(Call { name, value, arguments: None }));
        }
        self.read(input)?;
        let mut arguments = Arguments::new();
        // An argument that cannot be read repeats the previous one.
        let mut argument = Vec::new();
        let mut count = 0;
        loop {
            let more = self.argument(input, &mut argument)?;
            let Some(param) = params.get(count) else {
                self.error = Some(ErrorKind::TooManyArguments);
                return Ok(None);
            };
            arguments.insert(param.clone(), argument.clone());
            count += 1;
            if !more {
                break;
            }
        }
        if count < params.len() {
            self.error = Some(ErrorKind::TooFewArguments);
            return Ok(None);
        }
        Ok(Some(Call { name, value, arguments: Some(arguments) }))
    }

    /// `LoadMacroParam`: read and expand one argument. True if another one follows; false at the
    /// closing bracket or an error, which leaves `argument` as it was.
    fn argument(&mut self, input: &mut InStream<'_>, argument: &mut Vec<u8>) -> Limited<bool> {
        self.error = None;
        let mut nesting = 0usize;
        let mut quoted = false;
        let mut output = Vec::new();
        loop {
            match self.token {
                Token::Left if !quoted => nesting += 1,
                Token::Right if !quoted && nesting == 0 => {
                    self.read(input)?;
                    *argument = output;
                    return Ok(false);
                }
                Token::Right if !quoted => nesting -= 1,
                Token::Quote => quoted = !quoted,
                Token::Comma if !quoted && nesting == 0 => {
                    self.read(input)?;
                    *argument = output;
                    return Ok(true);
                }
                Token::Comma => {
                    self.read(input)?;
                    continue;
                }
                Token::End => return self.fail(ErrorKind::UnexpectedEnd),
                Token::Name if !quoted => {
                    if !self.expand(input, &mut output)? {
                        return Ok(false);
                    }
                    continue;
                }
                _ => {}
            }
            self.write_text(&mut output)?;
            self.read(input)?;
        }
    }
}

#[cfg(test)]
mod tests;
