//! Textures: `TextureGL33.hpp`, `TextureGL33_Init.cpp`, `TextureGL33_Loading.cpp`,
//! `TextureBankGL33_Core.cpp` and `TextureBankGL33_Cache.cpp` in `engine/PoseidonGL33`.
//!
//! A texture has levels, each half as large as the one before. What gets loaded is the level that
//! the game asks for and all smaller ones, as one texture of OpenGL, the large one. If there is no
//! room for any of that, a small one is loaded, which stays.
//!
//! In C++ remain the objects `TextureGL33` and `TextBankGL33`: the names of textures, looking for
//! them, counting references, and the open file with the sizes of its levels, since the objects that
//! read files are C++ and write these. Everything else about a texture is here, under a number that
//! the C++ object keeps. Reading a file is a call back to C++, so loading is done in steps with
//! nothing of the backend borrowed in between: see [`Step`].
//!
//! Left out, because nothing uses it or it never happens: numbers of surfaces, `_isDetail` and
//! `_useDetail`, `_reserveTextureMemory` and `_thisFrameCopied`, which are always 0, `StopAll`,
//! `ReportTextures`, and most of the debug messages.

mod dynamic;
mod format;
mod lists;
mod load;
mod memory;

pub use format::{chain_size, gl_format, level_size, upload_format, GlFormat, Level};
pub use load::{read_pixel, Load, Mix, Part, Read, Request, Step};

use super::{Device, Level as LogLevel};
use crate::texture::TextureFormat;

use format::{choose_levels, default_max_size, NO_LIMIT};
use lists::{Lists, Used};
use memory::Surface;

/// The unit that is only used to change textures, so that what is bound for drawing stays.
const UPLOAD_UNIT: i32 = 7;

pub type TextureId = usize;

struct Texture {
    /// What C++ calls it.
    owner: usize,
    /// How many levels can be used.
    level_count: i32,
    /// No side of what gets loaded should be longer.
    max_size: i32,
    /// The first level that may be loaded.
    largest: i32,
    large: Option<Surface>,
    small: Option<Surface>,
    /// The first level in `large` and `small`; `level_count` or more if there is none.
    level_loaded: i32,
    small_loaded: i32,
    /// The most detailed levels that were asked for.
    needed_this_frame: i32,
    needed_last_frame: i32,
    /// While it is being loaded, or one that it is mixed into.
    in_use: i32,
    /// Whether painting it has to make the smaller levels.
    has_levels: bool,
}

#[derive(Default)]
pub struct Textures {
    textures: Vec<Option<Texture>>,
    /// Places in `textures`.
    free: Vec<TextureId>,
    lists: Lists,
    /// Surfaces that no texture has any more, for others of the same shape.
    released: Vec<Surface>,
    /// Bytes in use, how many there may be, and how many could be used at the start. The first one
    /// can get less than 0, see `paint`.
    allocated: i32,
    limit: i32,
    budget: i32,
    /// Most pixels of a small texture.
    small_pixels: i32,
    /// Surfaces made or deleted in this frame.
    changes: i32,
    /// For so many frames there is no limit for that.
    boost_frames: i32,
    /// Whether textures of the current frame had to go. For C++.
    dropped_current: bool,
    /// What C++ has to report as an `ErrorMessage`, which can end the program.
    problems: Vec<String>,
}

/// Bytes, for the display of what uses memory.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memory {
    pub allocated: i32,
    pub budget: i32,
}

/// A new bank and its end.
impl Textures {
    /// The constructor of `TextBankGL33`. The bank before can be without an end: `ResetHard` forgets it
    /// with what it has kept, but the textures live on.
    pub fn start(&mut self, device: &Device) {
        self.lists = Lists::default();
        self.released.clear();
        self.allocated = 0;
        self.changes = 0;
        self.boost_frames = 0;
        self.check_memory(device);
        self.budget = self.free_memory(device);
        // About an eighth of the memory is for small textures.
        let pixels = self.limit / (2 * 1024 * 8);
        let mut most = 1;
        while most * 2 < pixels {
            most *= 2;
        }
        self.small_pixels = most.max(4 * 4);
        device.log(
            LogLevel::Debug,
            format_args!("GL33 Max small texture pixels: {}", self.small_pixels),
        );
    }

    /// The destructor. Its textures are gone already.
    pub fn stop(&mut self, device: &mut Device) {
        for surface in self.released.drain(..) {
            memory::delete(device, surface);
        }
    }

    pub fn memory(&self) -> Memory {
        Memory { allocated: self.allocated, budget: self.budget }
    }

    /// For so many frames everything that is needed gets loaded, however long that takes.
    pub fn boost(&mut self, frames: i32) {
        self.boost_frames = self.boost_frames.max(frames);
    }

    pub fn start_frame(&mut self, device: &Device) {
        self.check_memory(device);
        self.changes = 0;
        self.boost_frames = (self.boost_frames - 1).max(0);
    }

    /// Gives the owners of the textures of this frame and the last one, in which C++ has to forget
    /// what was asked for.
    pub fn finish_frame(&mut self) -> Vec<usize> {
        use Used::*;
        let mut owners = Vec::new();
        for list in [ThisFramePartly, ThisFrame, LastFramePartly, LastFrame] {
            for id in self.lists.iter(list) {
                let Some(texture) = &mut self.textures[id] else { continue };
                texture.needed_last_frame = texture.needed_this_frame;
                texture.needed_this_frame = texture.level_count;
                owners.push(texture.owner);
            }
        }
        self.lists.move_all(LastFrame, Before);
        self.lists.move_all(ThisFrame, LastFrame);
        self.lists.move_all(LastFramePartly, Before);
        self.lists.move_all(ThisFramePartly, LastFramePartly);
        owners
    }

    /// What to report since the last time, and whether textures of the current frame had to go.
    pub fn take_problems(&mut self) -> (Vec<String>, bool) {
        (std::mem::take(&mut self.problems), std::mem::take(&mut self.dropped_current))
    }
}

/// One texture.
impl Textures {
    pub fn add(&mut self, owner: usize) -> TextureId {
        let texture = Texture {
            owner,
            level_count: 0,
            max_size: 256,
            largest: 0,
            large: None,
            small: None,
            level_loaded: 63,
            small_loaded: 63,
            needed_this_frame: 0,
            needed_last_frame: 0,
            in_use: 0,
            has_levels: false,
        };
        if let Some(id) = self.free.pop() {
            self.textures[id] = Some(texture);
            id
        } else {
            self.textures.push(Some(texture));
            self.textures.len() - 1
        }
    }

    pub fn remove(&mut self, device: &mut Device, id: TextureId) {
        self.release_large(device, id, false);
        self.release_small(device, id, false);
        self.lists.remove(id);
        if self.textures.get_mut(id).and_then(Option::take).is_some() {
            self.free.push(id);
        }
    }

    fn get(&self, id: TextureId) -> Option<&Texture> {
        self.textures.get(id)?.as_ref()
    }

    fn get_mut(&mut self, id: TextureId) -> Option<&mut Texture> {
        self.textures.get_mut(id)?.as_mut()
    }

    /// The texture of OpenGL to draw with, or 0.
    pub fn handle(&self, id: TextureId) -> u32 {
        let surface = self.get(id).and_then(|texture| texture.large.or(texture.small));
        surface.map_or(0, |surface| surface.id)
    }

    pub fn level_count(&self, id: TextureId) -> i32 {
        self.get(id).map_or(0, |texture| texture.level_count)
    }

    pub fn max_size(&self, id: TextureId) -> i32 {
        self.get(id).map_or(0, |texture| texture.max_size)
    }

    /// For a new texture that will be read from a file.
    pub fn set_unlimited(&mut self, id: TextureId) {
        if let Some(texture) = self.get_mut(id) {
            texture.max_size = NO_LIMIT;
        }
    }

    /// `DoLoadHeaders`, before the file is open. `for_objects` is the limit from the settings.
    pub fn choose_max_size(&mut self, id: TextureId, name: &[u8], for_objects: i32) {
        if let Some(texture) = self.get_mut(id) {
            if texture.max_size >= NO_LIMIT {
                texture.max_size = default_max_size(name, for_objects);
            }
        }
    }

    /// `SetMaxSize`. It only gets smaller, and what is loaded stays.
    pub fn limit_max_size(&mut self, id: TextureId, size: i32) {
        if let Some(texture) = self.get_mut(id) {
            texture.max_size = texture.max_size.min(size);
        }
    }

    /// `DoLoadHeaders`: chooses the levels to use and their format on the graphics card, which goes
    /// into `levels`.
    pub fn set_levels(
        &mut self,
        device: &Device,
        id: TextureId,
        levels: &mut [Level],
        source: TextureFormat,
        is_transparent: bool,
        name: &[u8],
    ) {
        let Some(texture) = self.get_mut(id) else { return };
        let choice = choose_levels(levels, source, is_transparent, name, texture.max_size);
        texture.level_count = choice.count;
        texture.largest = choice.largest;
        texture.level_loaded = choice.count;
        texture.small_loaded = choice.count;
        texture.needed_this_frame = choice.count;
        texture.needed_last_frame = choice.count;
        for _ in 0..choice.errors {
            device.log(LogLevel::Error, format_args!("Texture format"));
        }
    }

    /// Nothing can be loaded from its file.
    pub fn set_no_levels(&mut self, id: TextureId) {
        if let Some(texture) = self.get_mut(id) {
            texture.level_count = 0;
        }
    }

    pub fn set_level_range(&mut self, id: TextureId, min: i32, max: i32) {
        let Some(texture) = self.get_mut(id) else { return };
        let max = max.min(texture.level_count - 1);
        texture.largest = min.max(0).min(max);
        texture.level_count = max.wrapping_add(1);
    }

    /// `ASetNMipmaps`: uses fewer levels. The last one of them may be loaded, whatever the limit.
    pub fn set_level_count(&mut self, id: TextureId, count: i32, levels: &[Level]) {
        let Some(texture) = self.get_mut(id) else { return };
        texture.level_count = texture.level_count.min(count);
        // DIVERGENCE: without any level, C++ looks at the size of the one before the first.
        let last = usize::try_from(texture.level_count - 1).ok().and_then(|last| levels.get(last));
        if let Some(last) = last {
            let (width, height) = last.size();
            texture.max_size = texture.max_size.max(width).max(height);
        }
        texture.largest = texture.largest.min(texture.level_count - 1);
    }

    /// `ForceReloadAll`: forgets everything from the file, but not the limits.
    pub fn unload(&mut self, device: &mut Device, id: TextureId) {
        self.release_large(device, id, false);
        self.release_small(device, id, false);
        if let Some(texture) = self.get_mut(id) {
            // More than there can be: `MAX_MIPMAPS`.
            texture.level_loaded = 7;
            texture.small_loaded = 7;
            texture.needed_this_frame = 7;
            texture.needed_last_frame = 7;
        }
    }

    /// Keeps the surfaces for others.
    pub fn release(&mut self, device: &mut Device, id: TextureId) {
        self.release_large(device, id, true);
        self.release_small(device, id, true);
    }

    fn release_surface(&mut self, device: &mut Device, surface: Surface, keep: bool) {
        if keep {
            self.released.push(surface);
        } else {
            self.delete(device, surface);
        }
    }

    /// `ReleaseMemory`
    fn release_large(&mut self, device: &mut Device, id: TextureId, keep: bool) {
        if let Some(surface) = self.take_large(id) {
            self.release_surface(device, surface, keep);
        }
    }

    /// `ReuseMemory`
    fn take_large(&mut self, id: TextureId) -> Option<Surface> {
        let texture = self.get_mut(id)?;
        let surface = texture.large.take()?;
        texture.level_loaded = texture.level_count;
        self.lists.remove(id);
        Some(surface)
    }

    fn release_small(&mut self, device: &mut Device, id: TextureId, keep: bool) {
        let Some(texture) = self.get_mut(id) else { return };
        if let Some(surface) = texture.small.take() {
            texture.small_loaded = texture.level_count;
            self.release_surface(device, surface, keep);
        }
    }
}

#[cfg(test)]
mod tests;
