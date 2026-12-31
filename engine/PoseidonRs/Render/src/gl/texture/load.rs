//! Which level of a texture to use, and loading it: `UseMipmap`, `LoadLevels`, `LoadSmall` and
//! `UploadToGPU`.

use crate::gl::{names, Backend, Device, Level as LogLevel};
use crate::mipmap::compute_layout;
use crate::texture::{interpolate, pixel, Target, TextureFormat};

use super::format::{gl_format, level_size, upload_format, GlFormat, Level};
use super::lists::Used;
use super::memory::{Shape, Surface};
use super::{Texture, TextureId, Textures, UPLOAD_UNIT};

/// Surfaces that may be made or deleted in a frame. After that, textures are used as they are.
const MOST_CHANGES: i32 = 8;

/// A texture to draw with, and what C++ keeps of it.
pub struct Request<'a> {
    pub texture: TextureId,
    /// The level that is needed, and the one that is wanted if something has to be loaded.
    pub level: i32,
    pub top: i32,
    /// Whether there is an open file.
    pub has_file: bool,
    /// All that the file can have, also those that are not used.
    pub levels: &'a [Level],
    pub mix: Option<Mix<'a>>,
}

/// Another texture, whose pixels are mixed in.
#[derive(Clone, Copy)]
pub struct Mix<'a> {
    pub texture: TextureId,
    /// How much of it, from 0 to 1.
    pub factor: f32,
    pub levels: &'a [Level],
}

/// What comes next. The caller must not borrow the backend while it does that.
pub enum Step {
    /// The level that is used, or -1 if there is none.
    Done(i32),
    /// `Load::read` and then `Backend::upload`.
    Read(Load),
}

/// Levels on their way to the graphics card.
pub struct Load {
    is_large: bool,
    /// All levels from this one on.
    first: usize,
    /// The one that is next, and the end.
    level: usize,
    end: usize,
    /// For all levels. The card has room for this one only.
    format: TextureFormat,
    pub(super) pixels: Vec<u8>,
    others: Vec<u8>,
    can_mix: bool,
}

/// Whose file to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Part {
    Texture,
    Mix,
}

/// Reads a level: whose, its number in the file, how it is wanted, and memory that is 0. False if that
/// fails.
pub type Read<'a> = dyn FnMut(Part, usize, &Level, &mut [u8]) -> bool + 'a;

/// Bytes that a level takes in memory while it is read. Rows can be longer there than on the graphics
/// card, and shorter if their length does not fit into the 16 bits of `pitch`.
///
/// DIVERGENCE: C++ only makes room for the graphics card, and for `GetPixel` only for the rows, whose
/// length it does not know for DXT5. It writes past the end of that.
fn room(level: &Level) -> usize {
    let side = |size: i16| usize::try_from(size).unwrap_or(0);
    let format = level.format();
    let (width, height, pitch) = (side(level.width), side(level.height), side(level.pitch));
    Target { format, width, height, pitch }.size().max(card_size(format, level))
}

fn card_size(format: TextureFormat, level: &Level) -> usize {
    let (width, height) = level.size();
    usize::try_from(compute_layout(format, width, height).data_size).unwrap_or(0)
}

/// Calls `read` for the level with memory for its pixels.
fn read_level(
    levels: &[Level],
    index: usize,
    part: Part,
    format: Option<TextureFormat>,
    pixels: &mut Vec<u8>,
    read: &mut Read,
) -> bool {
    let Some(mut level) = levels.get(index).copied() else { return false };
    if let Some(format) = format.filter(|&format| format != level.format()) {
        // It is never DXT, for which C++ would report an error.
        let _ = level.set_format(format);
    }
    pixels.resize(room(&level).max(pixels.len()), 0);
    read(part, index, &level, pixels)
}

impl Load {
    /// Reads the next level. What `read` does not write stays black, and all of it if that fails.
    ///
    /// The pixels go to the graphics card without gaps between the rows. If they are longer in
    /// memory, the picture is garbled. That is so for widths that are not multiples of four.
    ///
    /// DIVERGENCE: C++ crashes if the file of the texture that is mixed in is not open. Here it is
    /// black.
    pub fn read(&mut self, request: &Request, read: &mut Read) {
        let Self { level, format, pixels, others, .. } = self;
        let Some(wanted) = request.levels.get(*level) else { return };
        let size = card_size(*format, wanted);
        pixels.clear();
        pixels.resize(size, 0);
        let is_read =
            read_level(request.levels, *level, Part::Texture, Some(*format), pixels, read);
        if let Some(mix) = &request.mix {
            others.clear();
            others.resize(size, 0);
            read_level(mix.levels, *level, Part::Mix, Some(*format), others, read);
            let pitch = format.pitch(wanted.width, 8, wanted.pitch).0;
            let side = |size: i16| usize::try_from(size).unwrap_or(0);
            let (width, height, pitch) = (side(wanted.width), side(wanted.height), side(pitch));
            let end = (pitch * height).min(pixels.len());
            let rows = &mut pixels[..end];
            self.can_mix = interpolate(*format, rows, others, width, pitch, mix.factor);
        }
        if !is_read {
            pixels.fill(0);
        }
    }

    fn upload(&self, device: &Device, request: &Request) {
        if !self.can_mix {
            device.log(LogLevel::Error, format_args!("Unsupported interpolation format."));
        }
        let Some(level) = request.levels.get(self.level) else { return };
        let gl = &device.gl;
        let (width, height) = level.size();
        let pixels = &self.pixels[..card_size(self.format, level)];
        let target = names::TEXTURE_2D;
        let to = (self.level - self.first) as i32;
        let gl_format = gl_format(self.format);
        match gl_format {
            GlFormat::Compressed { internal } => gl.compressed_tex_sub_image_2d(
                target,
                to,
                [0, 0],
                [width, height],
                internal,
                pixels,
            ),
            GlFormat::Pixels { format, kind, .. } => {
                gl.tex_sub_image_2d(target, to, [0, 0], [width, height], format, kind, pixels)
            }
        }
        let error = gl.get_error();
        if error != names::NO_ERROR {
            device.log(
                LogLevel::Error,
                format_args!(
                    "GL33: upload FAILED err=0x{error:04X} level={to} {width}x{height} {:?}",
                    self.format
                ),
            );
        }
    }
}

/// The colour at a place from 0 to 1, as ARGB8888: `TextureGL33::GetPixel` for one texture. The
/// formats that `pixel` cannot read give 0.
pub fn read_pixel(
    level: &Level,
    (u, v): (f32, f32),
    read: &mut dyn FnMut(&Level, &mut [u8]) -> bool,
) -> Option<u32> {
    let mut pixels = vec![0; room(level)];
    read(level, &mut pixels);
    let side = |size: i16| usize::try_from(size).unwrap_or(0);
    pixel(level.format(), &pixels, side(level.width), side(level.height), u, v)
}

impl Texture {
    /// `UseMipmap`: the level to use and the one to load instead if it is not there.
    fn choose_level(&self, request: &Request, small_pixels: i32) -> (i32, i32) {
        let mut level = request.level.max(0).min(self.level_count - 1);
        let mut top = request.top.max(self.largest).min(level);
        // Very small levels are not worth it. DIVERGENCE: C++ reads the size of a level that does
        // not exist from what comes after them.
        let is_too_small = |level: i32| {
            let level = usize::try_from(level).ok().and_then(|level| request.levels.get(level));
            let (width, height) = level.map_or((0, 0), Level::size);
            width * height < small_pixels / 4
        };
        while level > 0 && is_too_small(level) {
            level -= 1;
        }
        top = top.min(level);
        (level, top)
    }
}

impl Textures {
    /// `UseMipmap`
    fn use_texture(&mut self, device: &mut Device, request: &Request) -> Step {
        let id = request.texture;
        let is_busy = self.boost_frames <= 0 && self.changes > MOST_CHANGES;
        let small_pixels = self.small_pixels;
        let Some(texture) = self.get_mut(id) else { return Step::Done(-1) };
        if !request.has_file && texture.large.is_some() {
            // Painted, not loaded.
            return Step::Done(0);
        }
        let (mut level, mut top) = texture.choose_level(request, small_pixels);
        if is_busy {
            let loaded = [texture.level_loaded, texture.small_loaded];
            if let Some(loaded) = loaded.into_iter().find(|&loaded| loaded < texture.level_count) {
                (level, top) = (loaded, loaded);
            }
        }
        if texture.small_loaded <= level {
            return self.use_small(device, request);
        }
        if texture.level_loaded > level {
            texture.needed_this_frame = texture.needed_this_frame.min(top);
            return self.use_large(device, request, top);
        }
        texture.needed_this_frame = texture.needed_this_frame.min(level);
        let needed = texture.needed_this_frame.min(texture.needed_last_frame);
        let is_whole = needed <= texture.level_loaded;
        self.lists.put(if is_whole { Used::ThisFrame } else { Used::ThisFramePartly }, id);
        self.use_loaded(device, request)
    }

    /// Loads all levels from this one on, or fewer if that fails.
    fn use_large(&mut self, device: &mut Device, request: &Request, mut level: i32) -> Step {
        loop {
            let Some(texture) = self.get(request.texture) else { return Step::Done(-1) };
            // The first can be -1, for a texture without levels.
            let first = usize::try_from(level).ok().filter(|_| texture.level_loaded > level);
            let Some(first) = first else { break };
            if let Some(load) = self.load_large(device, request, first) {
                return Step::Read(load);
            }
            level += 1;
            if level >= self.level_count(request.texture) {
                break;
            }
        }
        self.use_loaded(device, request)
    }

    /// The end of `UseMipmap`.
    fn use_loaded(&mut self, device: &mut Device, request: &Request) -> Step {
        match self.get(request.texture) {
            Some(texture) if texture.level_loaded < texture.level_count => {
                Step::Done(texture.level_loaded)
            }
            _ => self.use_small(device, request),
        }
    }

    /// `LoadLevels`, up to the first call to C++.
    fn load_large(&mut self, device: &mut Device, request: &Request, first: usize) -> Option<Load> {
        self.release_large(device, request.texture, true);
        self.hold(request, 1);
        let shape = self.shape(request, first);
        let surface = self.take_released(shape).or_else(|| self.take_used(shape)).or_else(|| {
            let surface = self.create(device, shape, self.size(request, first))?;
            self.changes += 1;
            Some(surface)
        });
        let load = surface.and_then(|surface| {
            if let Some(texture) = self.get_mut(request.texture) {
                texture.large = Some(surface);
            }
            self.begin(device, request, surface, shape, first, true)
        });
        if load.is_none() {
            self.hold(request, -1);
            self.release_large(device, request.texture, true);
        }
        load
    }

    /// `LoadSmall`, up to the first call to C++.
    fn use_small(&mut self, device: &mut Device, request: &Request) -> Step {
        let Some(texture) = self.get(request.texture) else { return Step::Done(-1) };
        if texture.small.is_some() {
            return Step::Done(texture.small_loaded);
        }
        if texture.level_count <= 0 {
            return Step::Done(-1);
        }
        let last = texture.level_count as usize - 1;
        let is_small = |level: &Level| {
            let (width, height) = level.size();
            width * height <= self.small_pixels
        };
        let first = request.levels.iter().position(is_small).map_or(last, |first| first.min(last));

        let shape = self.shape(request, first);
        let surface = self
            .take_released(shape)
            .or_else(|| self.create(device, shape, self.size(request, first)));
        let Some(surface) = surface else { return Step::Done(-1) };
        if let Some(texture) = self.get_mut(request.texture) {
            texture.small = Some(surface);
        }
        let load = self.begin(device, request, surface, shape, first, false);
        load.map_or(Step::Done(-1), Step::Read)
    }

    /// Keeps the texture and the one that is mixed in from being deleted, or not any more.
    fn hold(&mut self, request: &Request, change: i32) {
        let mix = request.mix.as_ref().map(|mix| mix.texture);
        for id in [Some(request.texture), mix].into_iter().flatten() {
            if let Some(texture) = self.get_mut(id) {
                texture.in_use += change;
            }
        }
    }

    /// `InitDesc`
    fn shape(&self, request: &Request, first: usize) -> Shape {
        // Only of a texture that could not be painted: no level, then ARGB1555.
        let level = request.levels.get(first);
        let (width, height) = level.map_or((0, 0), Level::size);
        let format = level.map_or(TextureFormat::Argb1555, Level::format);
        Shape {
            width,
            height,
            levels: self.level_count(request.texture) - first as i32,
            format: upload_format(format, request.mix.is_some()),
        }
    }

    /// `TotalSize`
    fn size(&self, request: &Request, first: usize) -> i32 {
        let format = self.shape(request, first).format;
        let end = self.level_count(request.texture) as usize;
        let levels = request.levels.iter().take(end).skip(first).map(Level::size);
        levels.fold(0, |sum: i32, (width, height)| {
            sum.wrapping_add(level_size(format, width, height))
        })
    }

    /// The start of `UploadToGPU`. `None` without a file, which can only be for a texture that could
    /// not be painted.
    fn begin(
        &self,
        device: &mut Device,
        request: &Request,
        surface: Surface,
        shape: Shape,
        first: usize,
        is_large: bool,
    ) -> Option<Load> {
        if !request.has_file {
            return None;
        }
        device.bind_texture(UPLOAD_UNIT, surface.id);
        device.gl.pixel_store_i(names::UNPACK_ROW_LENGTH, 0);
        device.gl.pixel_store_i(names::UNPACK_ALIGNMENT, 1);
        Some(Load {
            is_large,
            first,
            level: first,
            end: first + shape.levels as usize,
            format: shape.format,
            pixels: Vec::new(),
            others: Vec::new(),
            can_mix: true,
        })
    }

    /// The end of `UploadToGPU` and of what called it.
    fn finish(&mut self, device: &mut Device, request: &Request, load: &Load) -> Step {
        device.activate_unit(0);
        let first = load.first as i32;
        if load.is_large {
            self.hold(request, -1);
            self.lists.put(Used::ThisFrame, request.texture);
        }
        if let Some(texture) = self.get_mut(request.texture) {
            if load.is_large {
                texture.level_loaded = first;
            } else {
                texture.small_loaded = first;
            }
        }
        Step::Done(first)
    }
}

impl Backend {
    pub fn use_texture(&mut self, request: &Request) -> Step {
        self.textures.use_texture(&mut self.device, request)
    }

    /// Puts the level that was read on the graphics card.
    pub fn upload(&mut self, request: &Request, mut load: Load) -> Step {
        load.upload(&self.device, request);
        load.level += 1;
        if load.level < load.end {
            Step::Read(load)
        } else {
            self.textures.finish(&mut self.device, request, &load)
        }
    }
}
