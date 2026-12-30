//! Loading configs. Their classes live in C++ until all that reads them has been ported.

use std::collections::HashMap;
use std::ffi::{c_char, c_void};

use poseidon_core::serialize::{BinLoader, SerializeError};
use poseidon_formats::paramfile::{
    AccessMode, Class, ClassId, Evaluator, NoStringtable, ParamError, ParamFile, Value,
};

use crate::fs::text;
use crate::{append, Reply, Stream, WriteFn};

/// The expression evaluator of C++, which keeps the variables of the file itself.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvaluatorFns {
    pub(crate) evaluate_float: unsafe extern "C" fn(expression: *const u8, size: usize) -> f32,
    pub(crate) evaluate_string: unsafe extern "C" fn(*const u8, usize, WriteFn, *mut c_void),
    pub(crate) execute: unsafe extern "C" fn(statement: *const u8, size: usize),
    pub(crate) set_constant: unsafe extern "C" fn(name: *const u8, size: usize, value: f32),
}

impl Evaluator for EvaluatorFns {
    fn evaluate_float(&self, expression: &[u8]) -> f32 {
        // SAFETY: whoever passes the functions promises that they can be called.
        unsafe { (self.evaluate_float)(expression.as_ptr(), expression.len()) }
    }

    fn evaluate_string(&self, expression: &[u8]) -> Vec<u8> {
        let mut result: Vec<u8> = Vec::new();
        let context = (&raw mut result).cast();
        // SAFETY: as above; `result` outlives the call.
        unsafe { (self.evaluate_string)(expression.as_ptr(), expression.len(), append, context) };
        result
    }

    fn execute(&mut self, statement: &[u8]) {
        // SAFETY: as above.
        unsafe { (self.execute)(statement.as_ptr(), statement.len()) };
    }

    fn set_constant(&mut self, name: &[u8], value: f32) {
        // SAFETY: as above.
        unsafe { (self.set_constant)(name.as_ptr(), name.len(), value) };
    }
}

fn put_value(reply: &mut Reply, value: &Value) {
    match value {
        Value::Int(value) => {
            reply.u32(1);
            reply.i32(*value);
        }
        Value::Float(value) => {
            reply.u32(2);
            reply.floats(&[*value]);
        }
        Value::Text(value) => {
            reply.u32(3);
            reply.bytes(value.as_bytes());
        }
        Value::Array(items) => {
            reply.u32(4);
            reply.list(items, put_value);
        }
    }
}

/// Classes are numbered in the order in which they are sent, from 1. A base comes before what is
/// derived from it.
fn put_class(reply: &mut Reply, class: Class<'_>, numbers: &mut HashMap<ClassId, usize>) {
    numbers.insert(class.id(), numbers.len() + 1);
    reply.i32(class.access().0);
    reply.count(class.base().and_then(|base| numbers.get(&base.id()).copied()).unwrap_or(0));
    reply.count(class.len());
    for entry in class.entries() {
        reply.bytes(entry.name());
        if let Some(value) = entry.as_value() {
            put_value(reply, value.value());
        } else if let Some(class) = entry.as_class() {
            reply.u32(0);
            put_class(reply, class, numbers);
        }
    }
}

fn put_messages(reply: &mut Reply, messages: &[String]) {
    reply.list(messages, |reply, message| reply.bytes(message.as_bytes()));
}

fn put_file(reply: &mut Reply, file: &ParamFile) {
    put_class(reply, file.root(), &mut HashMap::new());
}

/// # Safety
/// `stream` and `evaluator` must be valid, `name` null or null-terminated, and `write` callable
/// with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_config_parse(
    stream: *mut Stream,
    name: *const c_char,
    access: i32,
    evaluator: *const EvaluatorFns,
    write: WriteFn,
    context: *mut c_void,
) {
    // SAFETY: promised by the caller.
    let (name, evaluator) = unsafe { (text(name), *evaluator) };
    let mut file = ParamFile::with(Box::new(evaluator), std::sync::Arc::new(NoStringtable));
    file.set_name(name);
    file.root_mut().set_access(AccessMode(access));
    // SAFETY: promised by the caller.
    let result = unsafe { (*stream).with(|stream| file.parse_from(stream)) };
    let messages = result.unwrap_or_else(|error| vec![error.to_string()]);
    let mut reply = Reply::default();
    put_messages(&mut reply, &messages);
    put_file(&mut reply, &file);
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
}

/// # Safety
/// `stream` must be valid, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_config_parse_plain(
    stream: *mut Stream,
    write: WriteFn,
    context: *mut c_void,
) {
    let mut file = ParamFile::new();
    // SAFETY: promised by the caller.
    let messages = unsafe { (*stream).with(|stream| file.parse_plain_from(stream)) };
    let mut reply = Reply::default();
    put_messages(&mut reply, &messages);
    put_file(&mut reply, &file);
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
}

/// # Safety
/// `stream` must be valid, `name` null or null-terminated, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_config_load(
    stream: *mut Stream,
    name: *const c_char,
    access: i32,
    write: WriteFn,
    context: *mut c_void,
) -> i32 {
    let mut file = ParamFile::new();
    // SAFETY: promised by the caller.
    file.set_name(unsafe { text(name) });
    file.root_mut().set_access(AccessMode(access));
    // SAFETY: promised by the caller.
    let result = unsafe {
        (*stream).with(|stream| {
            let mut loader = BinLoader::new(stream.clone());
            let result = file.load_classes(&mut loader);
            *stream = loader.stream;
            result
        })
    };
    let mut reply = Reply::default();
    reply.bytes(file.name());
    put_file(&mut reply, &file);
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
    match result {
        Ok(()) => 0,
        Err(ParamError::Binary(SerializeError::BadFileType)) => 1,
        Err(ParamError::Binary(SerializeError::BadVersion)) => 2,
        Err(ParamError::Binary(SerializeError::Generic)) => 4,
        Err(_) => 3,
    }
}
