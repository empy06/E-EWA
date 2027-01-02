//! `LockField` cell bitmask logic matching `engine/Poseidon/IO/LockCache.cpp`.
//!
//! Each cell stores a 4-bit soldier lock count in the low nibble (`0x0f`) and a 4-bit vehicle
//! lock count in the high nibble (`0xf0`). Counts saturate at `0x0f` / `0xf0` and clamp at `0`.

/// Side length of a `LockField` grid (`OperItemRange` in `AITypes.hpp`).
pub const OPER_ITEM_RANGE: usize = 16;

/// Low-nibble mask storing the soldier lock counter (0..=15).
pub const SOLDIER_LOCK_MASK: u8 = 0x0f;

/// High-nibble mask storing the vehicle lock counter (0..=15 shifted left by 4).
pub const VEHICLE_LOCK_MASK: u8 = 0xf0;

/// Step added/subtracted for a single vehicle lock.
const VEHICLE_LOCK_STEP: u8 = 0x10;

/// `LockField::IsLocked(int x, int z, bool soldier)` for a single cell byte.
///
/// Soldiers ignore soldier locks and are only blocked by vehicle locks.
/// Vehicles are blocked by any lock (soldier or vehicle).
#[inline]
pub const fn is_cell_locked(cell: u8, soldier: bool) -> bool {
    if soldier {
        (cell & VEHICLE_LOCK_MASK) > 0
    } else {
        cell > 0
    }
}

/// `LockField::Lock(int x, int z, bool soldier, bool lock)` for a single cell byte.
///
/// Saturates at `0x0f` (soldier) / `0xf0` (vehicle) and never underflows below `0`.
#[inline]
pub const fn lock_cell(cell: u8, soldier: bool, lock: bool) -> u8 {
    if soldier {
        if lock {
            if (cell & SOLDIER_LOCK_MASK) < SOLDIER_LOCK_MASK {
                cell + 1
            } else {
                cell
            }
        } else if (cell & SOLDIER_LOCK_MASK) > 0 {
            cell - 1
        } else {
            cell
        }
    } else if lock {
        if (cell & VEHICLE_LOCK_MASK) < VEHICLE_LOCK_MASK {
            cell + VEHICLE_LOCK_STEP
        } else {
            cell
        }
    } else if (cell & VEHICLE_LOCK_MASK) > 0 {
        cell - VEHICLE_LOCK_STEP
    } else {
        cell
    }
}

/// Safe Rust mirror of `Poseidon::LockField`'s `BYTE _locks[OperItemRange][OperItemRange]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockField {
    locks: [[u8; OPER_ITEM_RANGE]; OPER_ITEM_RANGE],
}

impl Default for LockField {
    fn default() -> Self {
        Self::new()
    }
}

impl LockField {
    /// Construct a zeroed `LockField`.
    pub const fn new() -> Self {
        Self { locks: [[0; OPER_ITEM_RANGE]; OPER_ITEM_RANGE] }
    }

    /// Raw packed lock byte at `(x, z)` (`_locks[z][x]`).
    #[inline]
    pub fn cell(&self, x: usize, z: usize) -> u8 {
        self.locks[z][x]
    }

    /// `LockField::IsLocked(x, z, soldier)`.
    #[inline]
    pub fn is_locked(&self, x: usize, z: usize, soldier: bool) -> bool {
        is_cell_locked(self.locks[z][x], soldier)
    }

    /// `LockField::Lock(x, z, soldier, lock)`.
    #[inline]
    pub fn lock(&mut self, x: usize, z: usize, soldier: bool, lock: bool) {
        self.locks[z][x] = lock_cell(self.locks[z][x], soldier, lock);
    }

    /// Direct access to the underlying `OPER_ITEM_RANGE x OPER_ITEM_RANGE` array.
    #[inline]
    pub fn as_array(&self) -> &[[u8; OPER_ITEM_RANGE]; OPER_ITEM_RANGE] {
        &self.locks
    }

    /// Mutable access to the underlying `OPER_ITEM_RANGE x OPER_ITEM_RANGE` array.
    #[inline]
    pub fn as_array_mut(&mut self) -> &mut [[u8; OPER_ITEM_RANGE]; OPER_ITEM_RANGE] {
        &mut self.locks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soldier_and_vehicle_lock_rules() {
        let mut field = LockField::new();
        assert!(!field.is_locked(3, 5, true));
        assert!(!field.is_locked(3, 5, false));

        // Soldier lock blocks vehicles but not soldiers.
        field.lock(3, 5, true, true);
        assert_eq!(field.cell(3, 5), 0x01);
        assert!(!field.is_locked(3, 5, true));
        assert!(field.is_locked(3, 5, false));

        // Vehicle lock blocks both soldiers and vehicles.
        field.lock(3, 5, false, true);
        assert_eq!(field.cell(3, 5), 0x11);
        assert!(field.is_locked(3, 5, true));
        assert!(field.is_locked(3, 5, false));

        // Removing soldier lock leaves vehicle lock intact.
        field.lock(3, 5, true, false);
        assert_eq!(field.cell(3, 5), 0x10);
        assert!(field.is_locked(3, 5, true));
        assert!(field.is_locked(3, 5, false));

        // Removing vehicle lock clears cell.
        field.lock(3, 5, false, false);
        assert_eq!(field.cell(3, 5), 0x00);
        assert!(!field.is_locked(3, 5, true));
        assert!(!field.is_locked(3, 5, false));
    }

    #[test]
    fn saturation_and_underflow_protection() {
        let mut cell = 0u8;
        // Unlocking from zero must not underflow.
        cell = lock_cell(cell, true, false);
        assert_eq!(cell, 0x00);
        cell = lock_cell(cell, false, false);
        assert_eq!(cell, 0x00);

        // Saturate soldier nibble at 0x0f without spilling into vehicle nibble.
        for _ in 0..20 {
            cell = lock_cell(cell, true, true);
        }
        assert_eq!(cell, 0x0f);

        // Saturate vehicle nibble at 0xf0 without disturbing soldier nibble.
        for _ in 0..20 {
            cell = lock_cell(cell, false, true);
        }
        assert_eq!(cell, 0xff);

        // Underflowing soldier nibble must not disturb vehicle nibble.
        for _ in 0..20 {
            cell = lock_cell(cell, true, false);
        }
        assert_eq!(cell, 0xf0);

        // Underflowing vehicle nibble stops cleanly at 0x00.
        for _ in 0..20 {
            cell = lock_cell(cell, false, false);
        }
        assert_eq!(cell, 0x00);
    }

    #[test]
    fn coordinates_use_row_major_z_x_layout() {
        let mut field = LockField::new();
        field.lock(15, 0, false, true);
        field.lock(0, 15, true, true);
        assert_eq!(field.as_array()[0][15], 0x10);
        assert_eq!(field.as_array()[15][0], 0x01);
        assert_eq!(field.cell(15, 0), 0x10);
        assert_eq!(field.cell(0, 15), 0x01);
    }
}
