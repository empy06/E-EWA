//! `GameState`: runs expressions and scripts, and keeps their variables and errors.

use std::sync::Arc;

use poseidon_core::text::{to_lower, truncate_to_buf, until_nul};

use crate::commands::Commands;
use crate::error::{Detail, Error};
use crate::host::Host;
use crate::parser::Parser;
use crate::text::{in_name, starts_name, Text};
use crate::types::Type;
use crate::value::Value;
use crate::vars::{Globals, VarSpace, Variable};

/// `MaxContexts`, with the one that is always there.
const MAX_CONTEXTS: usize = 64;

/// How many evaluations may run inside each other in one context.
///
/// DIVERGENCE: C++ has no limit and runs out of stack a little earlier than this, with the 8 MB
/// that Linux gives it. Here all scripts that are running then end with [`Error::Generic`].
const MAX_DEPTH: usize = 1000;

/// `GameEvaluator`: one level of `BeginContext`.
#[derive(Default)]
struct Context {
    /// `None`: no local variables here, and those outside cannot be seen.
    vars: Option<VarSpace>,
    /// Whether the local variables of the context outside can be seen as well.
    inherits: bool,
    check_only: bool,
    /// Where the evaluator is in the text. 0 while nothing is evaluated.
    pos: usize,
    depth: usize,
    error: Option<Error>,
    detail: Detail,
    error_pos: usize,
}

/// Runs scripts. `H` is the program around it, which every call gets, so that commands can use
/// it. See [`Host`].
///
/// A command may call every method here, also to run more script code while a script is running
/// (C++ `VyhodFrameGuard`). Such a call replaces the error state, as in C++.
pub struct Evaluator<H> {
    commands: Arc<Commands<H>>,
    globals: Globals,
    /// Never empty.
    contexts: Vec<Context>,
    /// `tls_exitWithValue`
    pub(crate) exit_value: Value,
    /// Evaluations inside each other, in all contexts.
    running: usize,
    /// They went too deep, so all of them end.
    stopping: bool,
}

impl<H: Host> Evaluator<H> {
    pub fn new(commands: Arc<Commands<H>>) -> Self {
        Self::with_globals(commands, Globals::new())
    }

    /// An evaluator that uses the same variables as another one.
    pub fn with_globals(commands: Arc<Commands<H>>, globals: Globals) -> Self {
        Self {
            commands,
            globals,
            contexts: vec![Context::default()],
            exit_value: Value::Null,
            running: 0,
            stopping: false,
        }
    }

    pub const fn commands(&self) -> &Arc<Commands<H>> {
        &self.commands
    }

    /// `GetVariables`
    pub const fn globals(&self) -> &Globals {
        &self.globals
    }

    fn context(&self) -> &Context {
        self.contexts.last().expect("there is always one")
    }

    fn context_mut(&mut self) -> &mut Context {
        self.contexts.last_mut().expect("there is always one")
    }

    // Contexts

    /// Run `body` with new local variables that go away afterwards. It sees the local variables
    /// that exist now, and errors in it do not show outside.
    ///
    /// This is `GameVarSpace local(state->GetContext()); BeginContext(&local); ...; EndContext()`.
    ///
    /// There can be 63 of these inside each other. After that `body` does not run, and all
    /// scripts that are running now end with [`Error::Generic`]. If only the innermost did, a
    /// function that calls itself twice would go on for ever.
    pub fn nested<R: Default>(&mut self, body: impl FnOnce(&mut Self) -> R) -> R {
        self.begin(VarSpace::new(), true, body).0
    }

    /// Run `body` with these local variables and no others. For scripts that keep their
    /// variables while they wait.
    pub fn with_vars<R: Default>(
        &mut self,
        vars: &mut VarSpace,
        body: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let (result, new) = self.begin(std::mem::take(vars), false, body);
        *vars = new;
        result
    }

    fn begin<R: Default>(
        &mut self,
        vars: VarSpace,
        inherits: bool,
        body: impl FnOnce(&mut Self) -> R,
    ) -> (R, VarSpace) {
        if self.stopping || self.contexts.len() >= MAX_CONTEXTS {
            self.set_error(Error::Generic);
            self.stopping = self.running > 0;
            return (R::default(), vars);
        }
        self.contexts.push(Context { vars: Some(vars), inherits, ..Context::default() });
        let result = stacker::maybe_grow(128 << 10, 1 << 20, || body(self));
        let context = self.contexts.pop().expect("pushed above");
        if self.stopping {
            self.set_error(Error::Generic);
        }
        (result, context.vars.unwrap_or_default())
    }

    /// The local variables of all scripts that are running now, the outermost first: one
    /// [`VarSpace`] for each [`Self::with_vars`] that has not returned.
    ///
    /// C++ leaves the variables where the script keeps them, but here they are with the
    /// evaluator in the meantime. A command that saves the game needs them from here.
    pub fn running_vars(&self) -> impl Iterator<Item = &VarSpace> {
        let scripts = self.contexts.iter().filter(|context| !context.inherits);
        scripts.filter_map(|context| context.vars.as_ref())
    }

    // Variables

    /// The local variables that can be seen, innermost first.
    fn scopes(&self) -> impl Iterator<Item = &VarSpace> {
        let mut visible = true;
        self.contexts.iter().rev().map_while(move |context| {
            let vars = context.vars.as_ref().filter(|_| visible);
            visible = context.inherits;
            vars
        })
    }

    /// Whether there can be local variables: `GetContext() != nullptr`.
    pub fn has_locals(&self) -> bool {
        self.context().vars.is_some()
    }

    /// `VarGet`: the value of a local or global variable, nil if it does not exist. Case does
    /// not matter.
    pub fn get(&mut self, name: &[u8]) -> Value {
        let name = to_lower(until_nul(name));
        if let Some(variable) = self.scopes().find_map(|vars| vars.get(&name)) {
            return variable.value.clone();
        }
        if !self.has_locals() && name.first() == Some(&b'_') {
            self.set_error(Error::Namespace);
            return Value::Nil(Type::VOID);
        }
        self.globals.get(&name).map_or(Value::Nil(Type::VOID), |variable| variable.value)
    }

    /// The value of a variable in the local scopes, nil if there is none.
    pub(crate) fn get_local(&self, name: &[u8]) -> Value {
        let variable = self.scopes().find_map(|vars| vars.get(name));
        variable.map_or(Value::Nil(Type::VOID), |variable| variable.value.clone())
    }

    /// `VarSet`: assign to a local variable if the name starts with `_`, else to a global one.
    /// Assigning nil deletes a variable, unless `read_only` is set.
    pub fn set(&mut self, name: &[u8], value: Value, read_only: bool) {
        self.assign(name, value, read_only, false);
    }

    /// `VarSet` with `forceLocal`: the name of a local variable does not need the `_`.
    pub fn set_as_local(&mut self, name: &[u8], value: Value, read_only: bool) {
        self.assign(name, value, read_only, true);
    }

    fn assign(&mut self, name: &[u8], value: Value, read_only: bool, force_local: bool) {
        let name = to_lower(until_nul(name));
        if force_local || name.first() == Some(&b'_') {
            if self.has_locals() {
                self.assign_local(&name, value, read_only);
            } else {
                self.set_error(Error::Namespace);
            }
            return;
        }
        let old = self.globals.with(|vars| {
            if value.is_nil() && !read_only {
                return vars.remove(&name);
            }
            let new = Variable::new(&*name, value, read_only);
            match vars.get_mut(&name) {
                Some(variable) => Some(std::mem::replace(variable, new)),
                None => {
                    vars.insert(new);
                    None
                }
            }
        });
        drop(old); // without the lock
    }

    /// `GameVarSpace::VarSet`
    fn assign_local(&mut self, name: &[u8], value: Value, read_only: bool) {
        let place = self.scopes().position(|vars| vars.get(name).is_some());
        let outside = place.unwrap_or_default();
        // C++: "we may destroy variables only in the outermost scope". But it also does so when
        // the variable does not exist, and it always looks for it in the innermost scope.
        let destroy = !read_only
            && value.is_nil()
            && place.map_or(true, |depth| self.scopes().nth(depth + 1).is_none());
        let depth = if destroy { 0 } else { outside };
        let index = self.contexts.len() - 1 - depth;
        let vars = self.contexts[index].vars.as_mut().expect("the caller checked");
        if destroy {
            vars.remove(name);
        } else if let Some(variable) = vars.get_mut(name) {
            variable.value = value;
            variable.read_only = read_only;
        } else {
            vars.insert(Variable::new(name, value, read_only));
        }
    }

    /// `VarSetLocal`: assign to a variable of the innermost scope, whatever exists outside.
    pub fn set_local(&mut self, name: &[u8], value: Value, read_only: bool) {
        let name = to_lower(until_nul(name));
        if name.first() == Some(&b'_') {
            self.set_innermost(&name, value, read_only);
        } else {
            self.set_error(Error::BadVariable);
        }
    }

    /// `VarSetLocal` with `forceLocal`: the name does not need the `_`.
    pub fn set_local_as(&mut self, name: &[u8], value: Value, read_only: bool) {
        self.set_innermost(&to_lower(until_nul(name)), value, read_only);
    }

    fn set_innermost(&mut self, name: &[u8], value: Value, read_only: bool) {
        self.declare_local(name);
        if self.has_locals() {
            self.assign_local(name, value, read_only);
        }
    }

    /// `VarLocal`: create a variable in the innermost scope, with the value nil.
    pub fn declare_local(&mut self, name: &[u8]) {
        let name = to_lower(until_nul(name));
        match &mut self.context_mut().vars {
            Some(vars) => vars.declare(&name),
            None => self.set_error(Error::Namespace),
        }
    }

    /// `VarDelete`. Case matters here: the name must be in lower case.
    pub fn delete(&mut self, name: &[u8]) {
        let name = until_nul(name);
        if name.first() != Some(&b'_') {
            let old = self.globals.with(|vars| vars.remove(name));
            drop(old); // without the lock
        } else if let Some(vars) = &mut self.context_mut().vars {
            vars.remove(name);
        } else {
            self.set_error(Error::Namespace);
        }
    }

    /// `VarReadOnly`: whether scripts may not assign to a global variable. The name must be in
    /// lower case.
    pub fn is_read_only(&self, name: &[u8]) -> bool {
        if self.context().check_only {
            // C++ has a list with "this" and "player", but only ever compares the first.
            return name == b"this";
        }
        self.globals.with(|vars| vars.get(name).is_some_and(|variable| variable.read_only))
    }

    // Errors

    /// `SetError`. See also [`Evaluator::type_error`] and [`Evaluator::size_error`].
    pub fn set_error(&mut self, error: Error) {
        self.set_error_with(error, Detail::None);
    }

    pub(crate) fn set_error_with(&mut self, error: Error, detail: Detail) {
        let context = self.context_mut();
        context.error = Some(error);
        context.detail = detail;
        context.error_pos = context.pos;
    }

    /// `SetError(EvalOK)`. The position of the last error stays.
    pub fn clear_error(&mut self) {
        let context = self.context_mut();
        context.error = None;
        context.detail = Detail::None;
    }

    /// `TypeError`
    pub fn type_error(&mut self, expected: Type, found: Type) {
        self.set_error_with(Error::Type, Detail::Types { expected, found, operator: None });
    }

    /// `TypeError` with the name of the command, which the text of the error then starts with.
    pub fn type_error_in(&mut self, command: &[u8], expected: Type, found: Type) {
        self.set_error_with(Error::Type, operator_detail(expected, found, command));
    }

    /// `SetError(EvalDim, found, expected)`: an array has the wrong number of items.
    pub fn size_error(&mut self, found: usize, expected: usize) {
        self.set_error_with(
            Error::Dimension,
            Detail::Sizes { found: found as i32, expected: expected as i32 },
        );
    }

    /// `GetLastError`: the error of the last evaluation in this context, or of a command.
    pub fn last_error(&self) -> Option<Error> {
        self.context().error
    }

    /// `GetLastErrorPos`: where the evaluator was in the text when the last error happened, even
    /// if there is no error now.
    pub fn last_error_pos(&self) -> usize {
        self.context().error_pos
    }

    /// `GetLastErrorText`, in the language of the player. Empty if there is no error.
    pub fn last_error_text(&self, host: &H) -> Vec<u8> {
        let context = self.context();
        let Some(error) = context.error else { return Vec::new() };
        let type_name = |ty| {
            let name = self.commands.type_text(ty, host);
            truncate_to_buf(&name, 512).to_vec()
        };
        let arguments = match &context.detail {
            Detail::None => Vec::new(),
            Detail::Name(name) => vec![name.clone()],
            Detail::Types { expected, found, .. } => vec![type_name(*found), type_name(*expected)],
            Detail::Sizes { found, expected } => {
                vec![found.to_string().into_bytes(), expected.to_string().into_bytes()]
            }
        };
        let text = fill_in(&host.error_text(error), &arguments);
        match &context.detail {
            Detail::Types { operator: Some(name), .. } => [&**name, b": ", &text].concat(),
            _ => text,
        }
    }

    // Evaluation

    /// `Evaluate`: the value of the expression that `text` starts with. An empty text is 0.
    /// See [`Evaluator::last_error`] for whether it worked.
    pub fn evaluate(&mut self, host: &mut H, text: &[u8]) -> Value {
        self.parse(host, text, |parser| parser.evaluate())
    }

    /// `EvaluateMultiple`: run the statements in `text`, and return the value of the last one.
    pub fn run(&mut self, host: &mut H, text: &[u8]) -> Value {
        self.parse(host, text, |parser| parser.run(false, false))
    }

    /// `EvaluateMultiple` with `localOnly`: assignments create local variables. For names
    /// without `_` this is an error, but they change the global variable all the same.
    pub fn run_local(&mut self, host: &mut H, text: &[u8]) -> Value {
        self.parse(host, text, |parser| parser.run(true, false))
    }

    /// `Execute`: like [`Evaluator::run`], without the value.
    pub fn execute(&mut self, host: &mut H, text: &[u8]) {
        self.parse(host, text, |parser| parser.run(false, true));
    }

    /// `EvaluateBool`: like [`Evaluator::run`], but any value other than a bool is an error.
    pub fn run_bool(&mut self, host: &mut H, text: &[u8]) -> bool {
        let value = self.run(host, text);
        self.expect_bool(&value)
    }

    /// `EvaluateMultipleBool` with `localOnly`
    pub fn run_bool_local(&mut self, host: &mut H, text: &[u8]) -> bool {
        let value = self.run_local(host, text);
        self.expect_bool(&value)
    }

    /// Whether `value` is true. An error if it cannot be a bool. This replaces an earlier error.
    fn expect_bool(&mut self, value: &Value) -> bool {
        if value.game_type().overlaps(Type::BOOL) {
            return value.as_bool();
        }
        self.type_error(Type::BOOL, value.game_type());
        false
    }

    /// `CheckEvaluate`: whether [`Evaluator::evaluate`] could work. No command runs, so only the
    /// syntax and the types that commands promise are checked. C++ also shows the error.
    pub fn check_evaluate(&mut self, host: &mut H, text: &[u8]) -> bool {
        self.check(|state| {
            state.evaluate(host, text);
        })
    }

    /// `CheckEvaluateBool`
    pub fn check_run_bool(&mut self, host: &mut H, text: &[u8]) -> bool {
        self.check(|state| {
            state.run_bool(host, text);
        })
    }

    /// `CheckExecute`. Each statement must be an assignment or a command without a result.
    pub fn check_execute(&mut self, host: &mut H, text: &[u8]) -> bool {
        self.check(|state| state.execute(host, text))
    }

    fn check(&mut self, body: impl FnOnce(&mut Self)) -> bool {
        self.context_mut().check_only = true;
        body(self);
        self.context_mut().check_only = false;
        self.last_error().is_none()
    }

    pub(crate) fn is_checking(&self) -> bool {
        self.context().check_only
    }

    /// The parser keeps this up to date, because errors are reported at this position.
    pub(crate) fn set_pos(&mut self, pos: usize) {
        self.context_mut().pos = pos;
    }

    fn parse<R: Default>(
        &mut self,
        host: &mut H,
        text: &[u8],
        body: impl FnOnce(&mut Parser<'_, H>) -> R,
    ) -> R {
        if self.stopping || self.context().depth >= MAX_DEPTH {
            self.set_error(Error::Generic);
            self.stopping = self.running > 0;
            return R::default();
        }
        self.running += 1;
        self.context_mut().depth += 1;
        let pos = self.context().pos;
        let commands = Arc::clone(&self.commands);
        let result = stacker::maybe_grow(128 << 10, 1 << 20, || {
            body(&mut Parser::new(self, host, &commands, until_nul(text)))
        });
        let context = self.context_mut();
        context.pos = pos;
        context.depth -= 1;
        self.running -= 1;
        self.stopping &= self.running > 0;
        result
    }
}

/// `IdtfGoodName`: whether scripts can use this as the name of a variable.
pub fn is_variable_name(name: &[u8]) -> bool {
    name.first().is_some_and(|&c| starts_name(c)) && name.iter().all(|&c| in_name(c))
}

/// `sprintf` for templates with `%s`, `%d` and `%%`.
///
/// DIVERGENCE: C++ reads garbage where the template wants more arguments than there are, and
/// writes past the end of a buffer of 1024 bytes. Here a missing argument is empty.
fn fill_in(template: &[u8], arguments: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut arguments = arguments.iter();
    let mut rest = until_nul(template);
    while let Some((&c, tail)) = rest.split_first() {
        rest = tail;
        match (c, tail.first()) {
            (b'%', Some(b'%')) => out.push(b'%'),
            (b'%', Some(b's' | b'd')) => {
                out.extend(arguments.next().map(Vec::as_slice).unwrap_or_default());
            }
            _ => {
                out.push(c);
                continue;
            }
        }
        rest = &tail[1..];
    }
    out
}

/// The name of a command or variable, for errors.
pub(crate) fn operator_detail(expected: Type, found: Type, name: &[u8]) -> Detail {
    Detail::Types { expected, found, operator: Some(Text::new(name)) }
}
