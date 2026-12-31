//! How detailed a texture has to be: `PrepareTexture` of `DrawPoly.cpp`. The rest of that file only
//! passes things to the text bank and the engine.

use poseidon_core::math::{at_least, inv_sqrt, round};

use crate::pass::{Backend, LegacySpec, Material, Routing};

/// A texture; its levels are each half as large as the one before.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextureSize {
    pub width: i32,
    pub height: i32,
    pub levels: i32,
    /// The largest size that may be used.
    pub limit: i32,
    pub is_transparent: bool,
}

/// Where a texture is seen.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
    /// The square of the distance from the camera.
    pub distance2: f32,
    /// The area of a surface with the whole texture on it.
    pub area: f32,
    /// How large something is on the screen at distance 1: the first number of the projection, and
    /// `InvLeft` of the camera.
    pub scale: [f32; 2],
}

/// What the player and the frame rate allow.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetailSettings {
    /// How much detail to leave out. The first does not count for draws with `NO_DROPDOWN`.
    pub drop: f32,
    pub drop_always: f32,
    /// How many levels to leave out for a `drop` of 1.
    pub drop_levels: i32,
    /// The least limit for draws with `NO_DROPDOWN`.
    pub cockpit_limit: i32,
}

/// The level to use and the most detailed one that may be loaded.
pub fn texture_levels(
    texture: &TextureSize,
    seen: &Appearance,
    settings: &DetailSettings,
    spec: u32,
) -> (i32, i32) {
    let spec = LegacySpec::split(spec);
    let last = texture.levels.wrapping_sub(1);
    let is_plain_shadow = spec.backend.has(Backend::IS_SHADOW) && !texture.is_transparent;
    let level = if is_plain_shadow {
        last
    } else if spec.material.has(Material::BEST_MIPMAP) {
        0
    } else {
        level_for_area(texture, seen, last)
    };

    let mut limit = texture.limit;
    let mut drop = settings.drop;
    if spec.routing.has(Routing::NO_DROPDOWN) {
        limit = limit.max(settings.cockpit_limit);
        drop = 0.0;
    }
    // DIVERGENCE: without levels, C++ shifts by a negative number, which is undefined. Here it is
    // what x86 does.
    let mut size = texture.width.max(texture.height).wrapping_shr(level as u32);
    let mut top = level;
    while size > limit && top < last {
        top += 1;
        size >>= 1;
    }
    let drop = at_least(drop, settings.drop_always) * settings.drop_levels as f32;
    let top = top.min(last).max(0);
    (level.wrapping_add(round(drop)).min(last).max(top), top)
}

/// The first level that has no more pixels than the screen shows of the texture.
fn level_for_area(texture: &TextureSize, seen: &Appearance, last: i32) -> i32 {
    let distance2 = at_least(seen.distance2, (0.1_f64 * 0.1) as f32);
    let [projection, zoom] = seen.scale;
    let size = projection * inv_sqrt(distance2) * zoom;
    let mut on_screen = seen.area * (size * size);
    let pixels = texture.height.wrapping_mul(texture.width) as f32;
    let mut level = 0;
    while level < last {
        if on_screen >= pixels {
            break;
        }
        level += 1;
        on_screen *= 4.0;
    }
    level
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTURE: TextureSize =
        TextureSize { width: 256, height: 128, levels: 6, limit: 1024, is_transparent: false };
    const SETTINGS: DetailSettings =
        DetailSettings { drop: 0.0, drop_always: 0.0, drop_levels: 1, cockpit_limit: 128 };

    fn levels(
        texture: &TextureSize,
        distance: f32,
        settings: &DetailSettings,
        spec: u32,
    ) -> [i32; 2] {
        let seen = Appearance { distance2: distance * distance, area: 1.0, scale: [200.0, 1.0] };
        let (level, top) = texture_levels(texture, &seen, settings, spec);
        [level, top]
    }

    #[test]
    fn distances() {
        let at = |distance| levels(&TEXTURE, distance, &SETTINGS, 0);
        assert_eq!([at(0.5), at(2.0), at(4.5), at(1e4)], [[0; 2], [1; 2], [3; 2], [5; 2]]);
        assert_eq!(levels(&TEXTURE, 1e4, &SETTINGS, Material::BEST_MIPMAP.bits()), [0; 2]);
        assert_eq!(levels(&TEXTURE, 0.5, &SETTINGS, Backend::IS_SHADOW.bits()), [5; 2]);
        let tree = TextureSize { is_transparent: true, ..TEXTURE };
        assert_eq!(levels(&tree, 0.5, &SETTINGS, Backend::IS_SHADOW.bits()), [0; 2]);
    }

    #[test]
    fn limits() {
        let small = TextureSize { limit: 64, ..TEXTURE };
        assert_eq!(levels(&small, 0.5, &SETTINGS, 0), [2; 2]);
        let cockpit = Routing::NO_DROPDOWN.bits();
        assert_eq!(levels(&small, 0.5, &SETTINGS, cockpit), [1; 2]);
        let slow = DetailSettings { drop: 2.0, ..SETTINGS };
        assert_eq!(levels(&TEXTURE, 0.5, &slow, 0), [2, 0]);
        assert_eq!(levels(&TEXTURE, 0.5, &slow, cockpit), [0; 2]);
        assert_eq!(levels(&TEXTURE, 0.5, &DetailSettings { drop: 99.0, ..slow }, 0), [5, 0]);
        assert_eq!(levels(&TextureSize { levels: 0, ..TEXTURE }, 0.5, &SETTINGS, 0), [0; 2]);
    }
}
