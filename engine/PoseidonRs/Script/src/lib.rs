//! The script language of the Poseidon engine: SQF expressions and SQS scripts.
//!
//! Replaces `engine/Evaluator/`: `express`, `EvalState`, `MockObjects`, `SqsRunner`, `Validate`
//! and `EvaluatorHost`.
//!
//! ```
//! use std::sync::Arc;
//! use poseidon_script::{Commands, Evaluator, Host, Type, Value};
//!
//! /// Whatever commands need to do their work. For the game, this is the world.
//! struct World { day: f32 }
//!
//! impl Host for World {
//!     fn random(&mut self) -> f32 { 0.5 }
//! }
//!
//! let mut commands = Commands::new(); // with the commands of the language itself
//! commands.nular(Type::SCALAR, "dayTime", |_, world: &mut World| world.day.into());
//! commands.function(Type::NOTHING, "skipTime", |_, world, hours| {
//!     world.day += hours.as_scalar();
//!     Value::Null
//! }, Type::SCALAR);
//!
//! let mut state = Evaluator::new(Arc::new(commands));
//! let mut world = World { day: 8.0 };
//! let value = state.run(&mut world, b"skipTime 1.5; {_x > 9} count [dayTime, 7, 10]");
//! assert_eq!(value.as_scalar(), 2.0);
//! assert_eq!(state.last_error(), None);
//! ```
//!
//! # The parts
//!
//! * [`Commands`]: the types and commands. Build it once, in any number of crates, and share it.
//! * [`Evaluator`]: runs scripts. Owns local variables and the error state, and shares the
//!   global variables, which are [`Globals`].
//! * [`Host`]: the program around it. Every call gets it as `&mut H` and passes it on to the
//!   commands, together with the evaluator, so a command can run more script code. There are no
//!   global variables in this crate.
//! * [`Value`]: cheap to clone. An [`Array`] is shared by reference, so that `set` changes it
//!   everywhere, and an [`Object`] holds a value of a type that belongs to the game.
//! * [`mock`], [`tool`] and [`validate`]: a stand-in for the game, for tests and the evaluator
//!   tool.
//!
//! A script that waits keeps its [`VarSpace`], and goes on with [`Evaluator::with_vars`]. If the
//! game is saved while it runs, its variables are in [`Evaluator::running_vars`].
//!
//! # Left out
//!
//! * `ShowDebug`: call the host. `ArchiveFunctions`: see [`SaveClass`].
//! * `VarGoodName`, which is always true, and `IsVisible`, which is [`Variable::read_only`].
//! * `SqsRunner::_realtime`, which nothing sets.
//! * `EvaluatorHost`: reading the files, the `verbose` output, `IsSqsFile`,
//!   `FormatValidationSummary` and `WriteValidateReport`. They belong to the program.
//! * The log lines (`RptF`) for errors, which repeat [`Host::show_error`], and for loops that
//!   run too long.

mod builtins;
mod commands;
mod error;
mod evaluator;
mod host;
pub mod mock;
mod parser;
mod save;
pub mod sqs;
mod text;
pub mod tool;
mod types;
pub mod validate;
mod value;
mod vars;

pub use commands::{Commands, FunctionFn, NularFn, OperatorFn, Priority};
pub use error::Error;
pub use evaluator::{is_variable_name, Evaluator};
pub use host::Host;
pub use save::{LoadClass, MissingEntry, SaveClass};
pub use text::{to_int, Text};
pub use types::Type;
pub use value::{Array, ForFrom, ForTo, Object, Value, MAX_LENGTH};
pub use vars::{Globals, VarSpace, Variable};
