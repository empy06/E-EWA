//! Textures that are painted by the program, such as the pages of a font, instead of read from a file.

use crate::gl::{names, Device};
use crate::texture::TextureFormat;

use super::memory::{Shape, Surface};
use super::{TextureId, Textures, UPLOAD_UNIT};

const MOST_ANISOTROPY: f32 = 8.0;

impl Textures {
    /// `InitFromRGBA`: gives a texture its pixels, four bytes each. False if OpenGL refuses.
    ///
    /// Its memory does not count as in use, although that gets smaller when it is deleted. Kept as
    /// it is.
    pub fn paint(
        &mut self,
        device: &mut Device,
        id: TextureId,
        (width, height): (i32, i32),
        rgba: &[u8],
        has_levels: bool,
    ) -> bool {
        let Some(texture) = self.get_mut(id) else { return false };
        let side = width.max(height);
        let last_level = if has_levels { side.max(1).ilog2() as i32 } else { 0 };
        texture.level_count = last_level + 1;
        texture.max_size = side;
        texture.has_levels = has_levels;

        let surface = device.gl.gen_texture();
        if surface == 0 {
            return false;
        }
        // One level, whatever it has: nothing looks for its like.
        let shape = Shape { width, height, levels: 1, format: TextureFormat::Argb8888 };
        let size = width.wrapping_mul(height).wrapping_mul(4);
        texture.large = Some(Surface { id: surface, shape, size });
        // So that nobody tries to load it.
        texture.level_loaded = 0;
        texture.small_loaded = 0;
        texture.largest = 0;

        device.bind_texture(UPLOAD_UNIT, surface);
        let gl = &device.gl;
        let target = names::TEXTURE_2D;
        let set = |what, value: u32| gl.tex_parameter_i(target, what, value as i32);
        gl.tex_image_2d(
            target,
            0,
            names::RGBA8,
            [width, height],
            names::RGBA,
            names::UNSIGNED_BYTE,
            Some(rgba),
        );
        set(names::TEXTURE_BASE_LEVEL, 0);
        gl.tex_parameter_i(target, names::TEXTURE_MAX_LEVEL, last_level);
        if has_levels {
            gl.generate_mipmap(target);
            set(names::TEXTURE_MIN_FILTER, names::LINEAR_MIPMAP_LINEAR);
            // For surfaces seen at an angle, which would get too blurred.
            let most = gl.get_float(names::MAX_TEXTURE_MAX_ANISOTROPY_EXT, 1.0);
            if most > 1.0 {
                let anisotropy = if most < MOST_ANISOTROPY { most } else { MOST_ANISOTROPY };
                gl.tex_parameter_f(target, names::TEXTURE_MAX_ANISOTROPY_EXT, anisotropy);
            }
        } else {
            set(names::TEXTURE_MIN_FILTER, names::LINEAR);
        }
        set(names::TEXTURE_MAG_FILTER, names::LINEAR);
        set(names::TEXTURE_WRAP_S, names::CLAMP_TO_EDGE);
        set(names::TEXTURE_WRAP_T, names::CLAMP_TO_EDGE);
        device.activate_unit(0);
        true
    }

    /// Bytes that `repaint` needs.
    pub fn painted_size(&self, id: TextureId) -> usize {
        let large = self.get(id).and_then(|texture| texture.large);
        let side = |size: i32| usize::try_from(size).unwrap_or(0);
        large.map_or(0, |large| side(large.shape.width) * side(large.shape.height) * 4)
    }

    /// `UpdateRGBA`: gives it other pixels. The size stays.
    pub fn repaint(&self, device: &mut Device, id: TextureId, rgba: &[u8]) {
        let Some(texture) = self.get(id) else { return };
        let Some(large) = texture.large else { return };
        device.bind_texture(UPLOAD_UNIT, large.id);
        let gl = &device.gl;
        gl.pixel_store_i(names::UNPACK_ROW_LENGTH, 0);
        gl.pixel_store_i(names::UNPACK_ALIGNMENT, 1);
        gl.tex_sub_image_2d(
            names::TEXTURE_2D,
            0,
            [0, 0],
            [large.shape.width, large.shape.height],
            names::RGBA,
            names::UNSIGNED_BYTE,
            rgba,
        );
        if texture.has_levels {
            gl.generate_mipmap(names::TEXTURE_2D);
        }
        device.activate_unit(0);
    }
}
