//! Shared foundation for the Rust port of the Poseidon engine.
//!
//! Everything here reproduces the observable behaviour of the C++ it replaces, including
//! behaviour that looks like a bug. Deliberate differences are marked `DIVERGENCE:`.
//! See `engine/PoseidonRs/PORTING.md`.

pub mod addon;
pub mod file_cache;
pub mod lock_cache;
pub mod lzss;
pub mod math;
pub mod out_stream;
pub mod path;
pub mod random;
pub mod reader;
pub mod serialize;
pub mod sort;
pub mod stream;
pub mod string_map;
pub mod text;

pub use out_stream::OutStream;
pub use reader::{BinaryReader, ReadError, Wire};
pub use serialize::{save_binary, BinLoader, SerializeError};
pub use stream::{InStream, SeekDir};
pub use string_map::{Keyed, StringMap};
