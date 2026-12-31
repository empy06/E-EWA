//! `GL33BindCache`: leaves out binds that would change nothing.

use super::{names, Device, Level};
use crate::frame::detect_bind_cache_divergence;

const UNITS: usize = 8;

#[derive(Default)]
pub struct Bindings {
    /// `None` if not known.
    array: Option<u32>,
    textures: [Option<u32>; UNITS],
    unit: Option<i32>,
    counts: BindCounts,
    /// For each unit, how many binds were left out. One of 64 is checked.
    left_out: [u32; UNITS],
}

/// How many binds were asked for, and how many OpenGL got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct BindCounts {
    pub array_requests: u64,
    pub array_binds: u64,
    pub texture_requests: u64,
    pub texture_binds: u64,
}

fn index(unit: i32) -> Option<usize> {
    usize::try_from(unit).ok().filter(|&unit| unit < UNITS)
}

impl Bindings {
    pub fn is_texture_bound(&self, unit: i32, texture: u32) -> bool {
        index(unit).is_some_and(|unit| self.textures[unit] == Some(texture))
    }

    /// OpenGL unbinds what gets deleted.
    pub fn array_deleted(&mut self, array: u32) {
        if self.array == Some(array) {
            self.array = None;
        }
    }

    pub fn texture_deleted(&mut self, texture: u32) {
        for bound in &mut self.textures {
            if *bound == Some(texture) {
                *bound = None;
            }
        }
    }

    /// Someone else has changed what is bound.
    pub fn invalidate(&mut self) {
        self.array = None;
        self.textures = [None; UNITS];
        self.unit = None;
    }

    pub fn counts(&self) -> BindCounts {
        self.counts
    }
}

impl Device {
    pub fn bind_array(&mut self, array: u32) {
        let bindings = &mut self.bindings;
        bindings.counts.array_requests += 1;
        if bindings.array == Some(array) {
            return;
        }
        self.gl.bind_vertex_array(array);
        bindings.array = Some(array);
        bindings.counts.array_binds += 1;
    }

    pub fn activate_unit(&mut self, unit: i32) {
        if self.bindings.unit == Some(unit) {
            return;
        }
        self.gl.active_texture(names::TEXTURE0.wrapping_add_signed(unit));
        self.bindings.unit = Some(unit);
    }

    /// Leaves `unit` active.
    pub fn bind_texture(&mut self, unit: i32, texture: u32) {
        self.bindings.counts.texture_requests += 1;
        self.activate_unit(unit);
        let place = index(unit);
        if let Some(place) = place.filter(|&place| self.bindings.textures[place] == Some(texture)) {
            let left_out = &mut self.bindings.left_out[place];
            let check = *left_out % 64 == 0;
            *left_out = left_out.wrapping_add(1);
            if check {
                self.check_texture(unit, texture);
            }
            return;
        }
        self.gl.bind_texture(names::TEXTURE_2D, texture);
        if let Some(place) = place {
            self.bindings.textures[place] = Some(texture);
        }
        self.bindings.counts.texture_binds += 1;
    }

    fn check_texture(&self, unit: i32, texture: u32) {
        let live = self.gl.get_integer(names::TEXTURE_BINDING_2D) as u32;
        if let Some(found) = detect_bind_cache_divergence(unit, texture, live) {
            let rule = found.rule.to_string_lossy();
            self.log(
                Level::Error,
                format_args!("GL33 [{rule}] {}", String::from_utf8_lossy(&found.detail)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::device;

    #[test]
    fn binds_only_what_changes() {
        let (mut device, calls) = device();
        device.bind_array(3);
        device.bind_array(3);
        device.bind_texture(1, 9);
        assert_eq!(
            calls.take(),
            ["bind_vertex_array 3", "active_texture 33985", "bind_texture 3553 9"]
        );
        assert!(device.bindings.is_texture_bound(1, 9));
        assert!(!device.bindings.is_texture_bound(0, 9));

        device.bindings.texture_deleted(9);
        device.bindings.array_deleted(3);
        device.bind_texture(1, 9);
        device.bind_array(3);
        assert_eq!(calls.take(), ["bind_texture 3553 9", "bind_vertex_array 3"]);

        device.bindings.invalidate();
        device.bind_texture(1, 9);
        assert_eq!(calls.take(), ["active_texture 33985", "bind_texture 3553 9"]);
        let counts = device.bindings.counts();
        assert_eq!((counts.array_requests, counts.array_binds), (3, 2));
        assert_eq!((counts.texture_requests, counts.texture_binds), (3, 3));
    }

    #[test]
    fn units_outside_the_cache_are_always_bound() {
        let (mut device, calls) = device();
        for _ in 0..2 {
            device.bind_texture(8, 5);
        }
        assert_eq!(
            calls.take(),
            ["active_texture 33992", "bind_texture 3553 5", "bind_texture 3553 5"]
        );
    }

    #[test]
    fn one_of_64_is_checked() {
        let (mut device, calls) = device();
        device.bind_texture(0, 5);
        device.gl.bind_texture(3553, 6); // not through the cache
        calls.take();
        for _ in 0..65 {
            device.bind_texture(0, 5);
        }
        assert_eq!(calls.take(), ["get_integers 32873", "get_integers 32873"]);
        let log = calls.log.take();
        assert_eq!(log.len(), 2);
        assert!(log[0].contains("B-007"), "{log:?}");
    }
}
