//! `Validate`: runs the examples in the documentation of the script language.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::tool::Tool;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Fail,
    Skip,
}

/// `ValidationResult`: one example.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Example {
    /// The file and the line, or the name of the command.
    pub source: Vec<u8>,
    /// Which example of its file this is, from 0.
    pub index: usize,
    pub status: Status,
    /// Why it failed or was skipped.
    pub error: Vec<u8>,
    pub code: Vec<u8>,
}

/// `ValidationSummary`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    /// All examples if `verbose`, else those that did not pass. For a book, skipped ones are
    /// left out too.
    pub examples: Vec<Example>,
}

impl Summary {
    fn add(&mut self, example: Example, show: bool) {
        *match example.status {
            Status::Pass => &mut self.passed,
            Status::Fail => &mut self.failed,
            Status::Skip => &mut self.skipped,
        } += 1;
        if show {
            self.examples.push(example);
        }
    }
}

/// `validateBook`: run the code blocks in all `.md` files of a folder. `Err`: the folder cannot
/// be read, which C++ takes for an empty one.
pub fn validate_book(folder: &Path, tool: &mut Tool, verbose: bool) -> io::Result<Summary> {
    let mut summary = Summary::default();
    for (name, text) in read_files(folder, "md")? {
        for (index, block) in code_blocks(&text).into_iter().enumerate() {
            let source = [&*name, b":", block.line.to_string().as_bytes()].concat();
            let example = run_example(source, index, block.code, block.is_sqs, tool);
            let show = verbose || example.status == Status::Fail;
            summary.add(example, show);
        }
    }
    Ok(summary)
}

/// `validateRef`: run the `examples` in all `.json` files of a folder.
pub fn validate_reference(folder: &Path, tool: &mut Tool, verbose: bool) -> io::Result<Summary> {
    let mut summary = Summary::default();
    for (file, text) in read_files(folder, "json")? {
        let name = json_string(&text, "name").filter(|name| !name.is_empty()).unwrap_or(&file);
        for (index, code) in json_strings(&text, "examples").into_iter().enumerate() {
            let example = run_example(name.to_vec(), index, code, false, tool);
            let show = verbose || example.status != Status::Pass;
            summary.add(example, show);
        }
    }
    Ok(summary)
}

/// Name and contents of the files, sorted by name. Those that cannot be read are left out.
fn read_files(folder: &Path, extension: &str) -> io::Result<Vec<(Vec<u8>, Vec<u8>)>> {
    let suffix = format!(".{extension}");
    let mut files: Vec<(Vec<u8>, PathBuf)> = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().into_encoded_bytes();
        if name.ends_with(suffix.as_bytes()) {
            files.push((name, entry.path()));
        }
    }
    files.sort();
    Ok(files.into_iter().filter_map(|(name, path)| Some((name, fs::read(path).ok()?))).collect())
}

struct CodeBlock {
    code: Vec<u8>,
    is_sqs: bool,
    /// Of the opening fence, from 1.
    line: usize,
}

/// `extractCodeBlocks`: what is between <code>```sqf</code> or <code>```sqs</code> and
/// <code>```</code>. Blocks that are empty or not closed are left out.
fn code_blocks(text: &[u8]) -> Vec<CodeBlock> {
    let mut blocks = Vec::new();
    let mut open: Option<CodeBlock> = None;
    for (index, line) in text.split(|&c| c == b'\n').enumerate() {
        if let Some(mut block) = open.take() {
            if !line.starts_with(b"```") {
                block.code.extend(line);
                block.code.push(b'\n');
                open = Some(block);
            } else if !block.code.is_empty() {
                blocks.push(block);
            }
        } else if line.starts_with(b"```sqf") || line.starts_with(b"```sqs") {
            let is_sqs = line.starts_with(b"```sqs");
            open = Some(CodeBlock { code: Vec::new(), is_sqs, line: index + 1 });
        }
    }
    blocks
}

/// Commands that the mock world does not have.
const NEEDS_GAME: [&str; 47] = [
    "loadFile",
    "addEventHandler",
    "addWaypoint",
    "createTrigger",
    "setTrigger",
    "setWaypointStatements",
    "onMapSingleClick",
    "onEachFrame",
    "playSound",
    "playSoundAt",
    "playMusic",
    "titleText",
    "cutText",
    "titleRsc",
    "cutRsc",
    "createDialog",
    "createDisplay",
    "camCreate",
    "camSetTarget",
    "camSetPos",
    "camCommit",
    "camDestroy",
    "setRain",
    "setFog",
    "setOvercast",
    "setDate",
    "enableRadio",
    "showCommandingMenu",
    "showMap",
    "doMove",
    "doFire",
    "doTarget",
    "commandMove",
    "commandFire",
    "moveInDriver",
    "moveInCargo",
    "moveInGunner",
    "moveInCommander",
    "addMagazine",
    "addWeapon",
    "removeWeapon",
    "removeMagazine",
    "setObjectTexture",
    "setObjectMaterial",
    "forceAddUniform",
    "addVest",
    "addBackpack",
];

/// `tryEval`. The examples share their global variables.
fn run_example(
    source: Vec<u8>,
    index: usize,
    code: Vec<u8>,
    is_sqs: bool,
    tool: &mut Tool,
) -> Example {
    if NEEDS_GAME.iter().any(|name| find(&code, name.as_bytes()).is_some()) {
        let error = b"uses game-object commands".to_vec();
        return Example { source, index, status: Status::Skip, error, code };
    }
    let ascii: Vec<u8> = code.iter().map(|&c| if c.is_ascii() { c } else { b' ' }).collect();
    let ok = if is_sqs { tool.run_sqs(&ascii).ok } else { tool.run_sqf(&ascii).ok };
    let mut error = Vec::new();
    if !ok {
        // As in `Tool`, there is normally no message here.
        error = tool.state.last_error_text(&tool.world);
        if error.is_empty() {
            error = if is_sqs { "SQS execution error" } else { "evaluation error" }.into();
        }
    }
    Example { source, index, status: if ok { Status::Pass } else { Status::Fail }, error, code }
}

fn find(text: &[u8], part: &[u8]) -> Option<usize> {
    text.windows(part.len()).position(|window| window == part)
}

/// What follows the first `"key"`, wherever it is.
fn after_key<'a>(json: &'a [u8], key: &str) -> Option<&'a [u8]> {
    let key = format!("\"{key}\"");
    Some(&json[find(json, key.as_bytes())? + key.len()..])
}

/// `extractJsonString`: the next string after `"key"`. Escapes are not known here.
fn json_string<'a>(json: &'a [u8], key: &str) -> Option<&'a [u8]> {
    let mut parts = after_key(json, key)?.split(|&c| c == b'"').skip(1);
    let string = parts.next()?;
    parts.next().map(|_| string)
}

/// `extractJsonStringArray` and `parseStringArray`: the strings in the array after `"key"`, also
/// those in arrays inside it. Empty if the array does not end.
fn json_strings(json: &[u8], key: &str) -> Vec<Vec<u8>> {
    let Some(rest) = after_key(json, key) else { return Vec::new() };
    let Some(start) = rest.iter().position(|&c| c == b'[') else { return Vec::new() };
    let mut strings = Vec::new();
    let mut string: Option<Vec<u8>> = None;
    let mut depth = 0;
    let mut bytes = rest[start..].iter().copied();
    while let Some(c) = bytes.next() {
        match (&mut string, c) {
            // An escape is just the byte after the `\`, so `\n` is an n.
            (Some(string), b'\\') => string.extend(bytes.next()),
            (Some(_), b'"') => strings.extend(string.take()),
            (Some(string), c) => string.push(c),
            (None, b'"') => string = Some(Vec::new()),
            (None, b'[') => depth += 1,
            (None, b']') => {
                depth -= 1;
                if depth == 0 {
                    return strings;
                }
            }
            (None, _) => {}
        }
    }
    Vec::new()
}
