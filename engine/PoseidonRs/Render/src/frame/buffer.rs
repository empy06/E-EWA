use std::ops::BitOr;

use crate::pass::byte_enum;

byte_enum! {
    BufferUsage {
        /// Written once.
        Static,
        /// Written every frame.
        Dynamic,
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BufferHandle {
    pub id: u32,
    pub usage: BufferUsage,
}

/// A mesh on the graphics card: vertices and indices always go together.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MeshHandle {
    pub vao: u32,
    pub vbo: BufferHandle,
    pub ibo: BufferHandle,
}

/// How a buffer is mapped into memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MapFlags(u32);

impl MapFlags {
    pub const READ: Self = Self(1);
    pub const WRITE: Self = Self(2);
    pub const INVALIDATE_BUFFER: Self = Self(4);
    pub const INVALIDATE_RANGE: Self = Self(8);
    pub const FLUSH_EXPLICIT: Self = Self(16);
    pub const UNSYNCHRONIZED: Self = Self(32);

    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// `MapFlagsValid`. Some drivers move a static buffer out of the memory of the graphics card if
    /// it is mapped like one that changes.
    pub const fn valid_for(self, usage: BufferUsage) -> bool {
        const FOR_DYNAMIC: u32 = MapFlags::INVALIDATE_BUFFER.0 | MapFlags::UNSYNCHRONIZED.0;
        matches!(usage, BufferUsage::Dynamic) || self.0 & FOR_DYNAMIC == 0
    }
}

impl BitOr for MapFlags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}
