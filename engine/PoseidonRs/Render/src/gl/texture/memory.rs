//! Memory of the graphics card: how much there is, what is in use, and what goes if it gets short.

use std::fmt;

use crate::gl::{names, Device, Level as LogLevel};
use crate::texture::TextureFormat;

use super::format::{gl_format, GlFormat};
use super::lists::Used;
use super::{Textures, UPLOAD_UNIT};

/// `SurfaceInfoGL33`: a texture of OpenGL. Not dropped but deleted, for which OpenGL is needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Surface {
    pub id: u32,
    pub shape: Shape,
    /// Bytes.
    pub size: i32,
}

/// Textures of the same shape can take each other's place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    pub width: i32,
    pub height: i32,
    pub levels: i32,
    pub format: TextureFormat,
}

impl fmt::Display for Shape {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        let Self { width, height, levels, format } = self;
        write!(to, "{width}x{height} mips={levels} {format:?}")
    }
}

const MEGABYTE: i32 = 1024 * 1024;
/// No card has less. A driver that says so is not believed.
const LEAST: i32 = 32 * 1024; // kB
/// More is not used.
const MOST: i32 = 512 * MEGABYTE;
/// If the driver does not say.
const FALLBACK: i32 = 256 * MEGABYTE;

// Of extensions that glad does not know.
const GPU_MEMORY_INFO_TOTAL_AVAILABLE_MEMORY_NVX: u32 = 0x9048;
const TEXTURE_FREE_MEMORY_ATI: u32 = 0x87fc;

fn has_extension(device: &Device, name: &[u8]) -> bool {
    let count = device.gl.get_integer(names::NUM_EXTENSIONS);
    (0..count).any(|i| device.gl.get_string_i(names::EXTENSIONS, i as u32) == name)
}

/// Makes a texture of OpenGL with room for all levels: `SurfaceInfoGL33::CreateSurface`.
fn create(device: &mut Device, shape: Shape, size: i32) -> Option<Surface> {
    let id = device.gl.gen_texture();
    if id == 0 {
        return None;
    }
    device.bind_texture(UPLOAD_UNIT, id);
    let format = gl_format(shape.format);
    let gl = &device.gl;
    let target = names::TEXTURE_2D;
    gl.tex_storage_2d(target, shape.levels, format.internal(), shape.width, shape.height);
    let error = gl.get_error();
    if error != names::NO_ERROR {
        device.log(
            LogLevel::Error,
            format_args!("GL33: glTexStorage2D FAILED err=0x{error:04X} tex={id} {shape}"),
        );
    }
    let set = |what, value: u32| gl.tex_parameter_i(target, what, value as i32);
    set(names::TEXTURE_BASE_LEVEL, 0);
    gl.tex_parameter_i(target, names::TEXTURE_MAX_LEVEL, shape.levels - 1);
    set(names::TEXTURE_MIN_FILTER, names::LINEAR_MIPMAP_NEAREST);
    set(names::TEXTURE_MAG_FILTER, names::LINEAR);
    set(names::TEXTURE_WRAP_S, names::REPEAT);
    set(names::TEXTURE_WRAP_T, names::REPEAT);
    if matches!(format, GlFormat::Pixels { format: names::RG, .. }) {
        // Grey and alpha.
        set(names::TEXTURE_SWIZZLE_R, names::RED);
        set(names::TEXTURE_SWIZZLE_G, names::RED);
        set(names::TEXTURE_SWIZZLE_B, names::RED);
        set(names::TEXTURE_SWIZZLE_A, names::GREEN);
    }
    device.activate_unit(0);
    Some(Surface { id, shape, size })
}

impl Textures {
    /// `CheckTextureMemory`. Called for every frame.
    ///
    /// The limit is what is in use and what can still be used. Of a card with more than 512 MB, or if
    /// the driver does not say, that is always more than what is in use, so that nothing ever goes.
    pub(super) fn check_memory(&mut self, device: &Device) {
        self.limit = self.allocated.wrapping_add(self.free_memory(device));
    }

    /// `FreeTextureMemory`, in bytes. NVIDIA's extension says what the card has, AMD's what is free.
    /// Both count as what it has.
    pub(super) fn free_memory(&self, device: &Device) -> i32 {
        let extensions: [(&[u8], u32); 2] = [
            (b"GL_NVX_gpu_memory_info", GPU_MEMORY_INFO_TOTAL_AVAILABLE_MEMORY_NVX),
            (b"GL_ATI_meminfo", TEXTURE_FREE_MEMORY_ATI),
        ];
        for (extension, what) in extensions {
            if has_extension(device, extension) {
                let size = device.gl.get_integer(what);
                if device.gl.get_error() == names::NO_ERROR && size >= LEAST {
                    let free = i64::from(size) * 1024 - i64::from(self.allocated);
                    return free.clamp(0, MOST.into()) as i32;
                }
            }
        }
        FALLBACK
    }

    pub(super) fn delete(&mut self, device: &mut Device, surface: Surface) {
        self.allocated = self.allocated.wrapping_sub(surface.size);
        self.changes += 1;
        delete(device, surface);
    }

    /// `ReserveMemory`: deletes until no more than `limit` bytes are in use, first what no texture
    /// has any more, then what was not used for the longest time of the textures in `list`. Whether
    /// anything went.
    pub(super) fn reserve(&mut self, device: &mut Device, list: Used, limit: i32) -> bool {
        let mut some = false;
        while self.allocated > limit && !self.released.is_empty() {
            self.delete_released(device);
            some = true;
        }
        let mut next = self.lists.last(list);
        while let Some(id) = next.filter(|_| self.allocated > limit) {
            next = self.lists.before(id);
            let is_free = self.textures[id].as_ref().is_some_and(|texture| texture.in_use == 0);
            if is_free {
                self.release_large(device, id, false);
                some = true;
            }
        }
        some
    }

    /// The one that was released first.
    fn delete_released(&mut self, device: &mut Device) {
        let surface = self.released.remove(0);
        self.delete(device, surface);
    }

    /// `FlushTextures`
    pub fn delete_all_released(&mut self, device: &mut Device) {
        while !self.released.is_empty() {
            self.delete_released(device);
        }
    }

    /// `ForcedReserveMemory`, when OpenGL has refused a texture of this size. Textures of the frame
    /// that is being drawn go last.
    fn force_reserve(&mut self, device: &mut Device, size: i32) {
        let limit = self.allocated.wrapping_sub(size.max(4 * 1024));
        let old = [Used::Before, Used::LastFramePartly, Used::LastFrame];
        if !old.into_iter().any(|list| self.reserve(device, list, limit)) {
            self.dropped_current = true;
            let new = [Used::ThisFramePartly, Used::ThisFrame];
            let _ = new.into_iter().any(|list| self.reserve(device, list, limit));
        }
        self.check_memory(device);
    }

    /// `ReleaseAllTextures`. Small ones stay.
    pub fn release_all(&mut self, device: &mut Device) {
        for list in [
            Used::Before,
            Used::LastFramePartly,
            Used::LastFrame,
            Used::ThisFramePartly,
            Used::ThisFrame,
        ] {
            self.reserve(device, list, 0);
        }
    }

    /// `UseReleased`
    pub(super) fn take_released(&mut self, shape: Shape) -> Option<Surface> {
        let at = self.released.iter().position(|surface| surface.shape == shape)?;
        Some(self.released.remove(at))
    }

    /// `Reuse`, if memory is short: takes the surface of a texture that was not used for a while.
    pub(super) fn take_used(&mut self, shape: Shape) -> Option<Surface> {
        if self.allocated <= self.limit.wrapping_sub(MEGABYTE / 2) {
            return None;
        }
        let textures = &self.textures;
        let id = self.lists.iter(Used::Before).find(|&id| {
            textures[id].as_ref().is_some_and(|texture| {
                texture.in_use == 0 && texture.large.is_some_and(|large| large.shape == shape)
            })
        })?;
        self.take_large(id)
    }

    /// `ReserveMemory` and `CreateGPUSurface`
    pub(super) fn create(
        &mut self,
        device: &mut Device,
        shape: Shape,
        size: i32,
    ) -> Option<Surface> {
        self.reserve(device, Used::Before, self.limit.wrapping_sub(size));
        let mut surface = create(device, shape, size);
        if surface.is_none() {
            self.problems.push("Failed to create GL texture".into());
            self.force_reserve(device, size);
            surface = create(device, shape, size);
        }
        if surface.is_none() {
            let Shape { width, height, .. } = shape;
            self.problems.push("Failed to create GL texture".into());
            self.problems.push(format!("GL33: Cannot create texture ({width}x{height})"));
        }
        self.allocated = self.allocated.wrapping_add(surface?.size);
        surface
    }

    /// `VerifyChecksums`, which checks nothing: counts the surfaces of each shape.
    pub fn log_surfaces(&self, device: &Device) {
        let log = |title: &str, mut shapes: Vec<Shape>| {
            device.log(LogLevel::Debug, format_args!("GL33 {title} texture surfaces"));
            shapes
                .sort_by_key(|shape| (shape.format as u8, shape.width, shape.height, shape.levels));
            for same in shapes.chunk_by(|a, b| a == b) {
                device.log(LogLevel::Debug, format_args!("{} of {}", same.len(), same[0]));
            }
        };
        log("Unused", self.released.iter().map(|surface| surface.shape).collect());
        let textures = self.textures.iter().flatten();
        let used = textures.flat_map(|texture| [texture.small, texture.large]).flatten();
        log("Used", used.map(|surface| surface.shape).collect());
    }
}

pub(super) fn delete(device: &mut Device, surface: Surface) {
    device.bindings.texture_deleted(surface.id);
    device.gl.delete_texture(surface.id);
}
