//! `GameType`: what kind of value something is, as a set of bits.

use std::ops::BitOr;

/// One type, or several where any of them will do.
///
/// The bits are stored in saves and sent over the network, so they must not change. The game
/// uses `0x100..=0x4000` for its own types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Type(u32);

impl Type {
    pub const SCALAR: Self = Self(1);
    pub const ARRAY: Self = Self(2);
    pub const BOOL: Self = Self(4);
    pub const STRING: Self = Self(8);
    pub const NOTHING: Self = Self(0x10);
    /// The results of `if`, `while` and the parts of `for`. They exist only inside an expression.
    pub const IF: Self = Self(0x100_0000);
    pub const WHILE: Self = Self(0x200_0000);
    pub const FOR: Self = Self(0x400_0000);
    pub const FOR_FROM: Self = Self(0x800_0000);
    pub const FOR_TO: Self = Self(0x1000_0000);
    /// `FakeTypes`
    pub const CONTROL: Self = Self(0x1f00_0000);
    /// `GameVoid`: any value.
    pub const VOID: Self = Self(!(Self::NOTHING.0 | Self::CONTROL.0));
    /// `GameAny`: any value, or nothing.
    pub const ANY: Self = Self(!Self::CONTROL.0);

    pub(crate) const NONE: Self = Self(0);

    pub const fn new(bits: u32) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    /// `|` for constants.
    pub const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether the two have a type in common.
    pub const fn overlaps(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// Whether every type of `other` is one of these.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub(crate) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

impl BitOr for Type {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        self.or(other)
    }
}
