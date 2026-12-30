//! What can go wrong in a script.

use std::fmt;

use crate::text::Text;
use crate::types::Type;

/// `EvalError`. A number identifies the message in the game's string table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Error {
    Generic = 1,
    /// Never set by the C++ code, like [`Error::Variable`] and [`Error::Tangent`].
    Exponent,
    Number,
    Variable,
    BadVariable,
    /// Also an index outside an array.
    DivisionByZero,
    Tangent,
    OpeningBracket,
    ClosingBracket,
    EqualsSign,
    Semicolon,
    Operator,
    LineTooLong,
    Type,
    /// A local variable where there is no local scope.
    Namespace,
    Dimension,
    /// Not an error: `exitWith` ends a block with it.
    Break,
}

impl Error {
    pub const fn code(self) -> i32 {
        self as i32
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Generic => "generic error",
            Self::Exponent => "exponent out of range",
            Self::Number => "invalid number or unterminated string",
            Self::Variable => "undefined variable",
            Self::BadVariable => "bad variable name",
            Self::DivisionByZero => "division by zero",
            Self::Tangent => "tangent of 90 degrees",
            Self::OpeningBracket => "missing '('",
            Self::ClosingBracket => "missing ')'",
            Self::EqualsSign => "missing '='",
            Self::Semicolon => "missing ';'",
            Self::Operator => "unknown operator",
            Self::LineTooLong => "expression too long",
            Self::Type => "type mismatch",
            Self::Namespace => "no local variable scope",
            Self::Dimension => "array dimension error",
            Self::Break => "unknown error", // as in the C++ evaluator tool
        })
    }
}

impl std::error::Error for Error {}

/// What the message of an error mentions.
#[derive(Clone, Debug, Default)]
pub(crate) enum Detail {
    #[default]
    None,
    /// The unknown operator.
    Name(Vec<u8>),
    Types {
        expected: Type,
        found: Type,
        operator: Option<Text>,
    },
    Sizes {
        found: i32,
        expected: i32,
    },
}
