//! The lighting of a whole `TLVertexTable` from `TransLight.cpp`. Every function sets the colours
//! and texture coordinates of all `vertices` it gets; the other arrays belong to the same ones.

use poseidon_core::math::{at_least, inv_sqrt, round, round_down, saturate, Matrix4, Vector3};

use super::{Lamp, Material, PreparedLamp};
use crate::color::{Color, PackedColor};
use crate::mesh::{at, flags, ScreenVertex, Uv};
use crate::pass::{Backend, LegacySpec, Material as MaterialFlags, Routing};

/// From this darkness on, lamps are seen.
const START_LAMPS: f32 = 0.01;

/// What the vertices of a mesh are, before they are moved. Not every function needs everything.
#[derive(Clone, Copy, Default)]
pub struct Source<'a> {
    pub positions: &'a [Vector3],
    pub normals: &'a [Vector3],
    pub flags: &'a [u32],
    pub uvs: &'a [Uv],
}

/// The vertices as the camera sees them.
#[derive(Clone, Copy, Default)]
pub struct View<'a> {
    pub points: &'a [Vector3],
    /// By how much their x and y are larger than the distance from the camera.
    pub inv_scale: [f32; 2],
}

impl View<'_> {
    /// The square of the distance from the camera.
    fn distance2(&self, i: usize) -> f32 {
        let point = at(self.points, i as i32);
        let [x, y] = self.inv_scale;
        Vector3::new(point.x * x, point.y * y, point.z).square_size()
    }
}

/// Fog hides everything at 255 and nothing at 0.
#[derive(Clone, Copy)]
pub struct Fog<'a> {
    /// From 0 to 1 if it is the same everywhere, otherwise below 0.
    pub constant: f32,
    /// By the square of the distance.
    pub at: &'a dyn Fn(f32) -> i32,
}

impl Fog<'_> {
    /// `ConstantFog`: a draw with these flags can do without.
    pub fn of_draw(self, spec: u32) -> Self {
        let spec = LegacySpec::split(spec);
        let is_off = spec.routing.has(Routing::FOG_DISABLED);
        if is_off && !spec.backend.has(Backend::IS_ALPHA_FOG) {
            Self { constant: 0.0, ..self }
        } else {
            self
        }
    }
}

fn set(vertex: &mut ScreenVertex, source: &Source, i: usize, color: PackedColor, fog: PackedColor) {
    vertex.color = color;
    vertex.specular = fog;
    vertex.t0 = at(source.uvs, i as i32);
}

/// What the graphics card uses for fog.
fn visibility(fog: i32) -> PackedColor {
    PackedColor::BLACK.with_alpha(0xff_i32.wrapping_sub(fog))
}

/// The light of the sun at the vertices: its way and its colours.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunLight {
    pub direction: Vector3,
    pub diffuse: Color,
    pub ambient: Color,
}

/// What lights a mesh.
#[derive(Clone, Copy)]
pub struct Lighting<'a> {
    pub sun: SunLight,
    pub lamps: &'a [Lamp],
    /// How dark it is: 0 by day, 1 at night.
    pub night: f32,
    pub view: View<'a>,
    pub fog: Fog<'a>,
}

impl Lighting<'_> {
    fn lamps_are_seen(&self, night: f32) -> bool {
        night >= START_LAMPS && !self.lamps.is_empty()
    }

    /// The lamps for a material, if they are seen.
    fn lamps(&self, night: f32, material: &Material, to_model: &Matrix4) -> Vec<PreparedLamp> {
        if self.lamps_are_seen(night) {
            self.lamps.iter().map(|lamp| lamp.prepare(material, to_model)).collect()
        } else {
            Vec::new()
        }
    }
}

/// `DoMaterialLightingP`: things of a `material`. `alpha` is that of the constant colour, which
/// counts for coloured draws.
pub fn light_material(
    vertices: &mut [ScreenVertex],
    source: &Source,
    lighting: &Lighting,
    material: &Material,
    world_to_model: &Matrix4,
    alpha: f32,
) {
    let spec = LegacySpec::split(material.flags);
    // Without the sun, lamps are as bright as at night.
    let (sunlit, lamplit, night) = if spec.material.has(MaterialFlags::DISABLE_SUN) {
        (Material::BLACK, *material, 1.0)
    } else {
        (*material, material.dimmed(lighting.night), lighting.night)
    };
    let direction = world_to_model.rotate(lighting.sun.direction).normalized();
    let (diffuse, ambient) = sunlit.reflect(lighting.sun.diffuse, lighting.sun.ambient);
    let ambient = ambient + material.emissive;
    let lamps = lighting.lamps(night, &lamplit, world_to_model);

    let alpha = if spec.routing.has(Routing::IS_COLORED) {
        round(alpha * 256.0).clamp(0, 0x100)
    } else {
        0x100
    };
    // The alpha of the colour, and the second colour.
    let is_alpha_fog = spec.backend.has(Backend::IS_ALPHA_FOG);
    let foggy = |fog: i32| {
        if is_alpha_fog {
            (0xff_i32.wrapping_sub(fog).wrapping_mul(alpha) >> 8, PackedColor::BLACK)
        } else {
            (0xff, visibility(fog))
        }
    };
    let constant = round_down(lighting.fog.of_draw(material.flags).constant * 255.0);
    let fog_at = |i: usize| {
        if constant < 0 {
            (lighting.fog.at)(lighting.view.distance2(i))
        } else {
            constant
        }
    };
    let sun_at = |i: usize| at(source.normals, i as i32).dot(direction);

    if lighting.lamps_are_seen(night) {
        for (i, vertex) in vertices.iter_mut().enumerate() {
            let mut color = ambient;
            let cos = sun_at(i);
            if cos > 0.0 {
                color += diffuse * cos;
            }
            let position = at(source.positions, i as i32);
            let normal = at(source.normals, i as i32);
            for lamp in &lamps {
                color += lamp.light(position, normal);
            }
            let (alpha, specular) = foggy(fog_at(i));
            set(vertex, source, i, PackedColor::from_rgb(color, alpha), specular);
        }
    } else if constant >= 0 {
        let (alpha, specular) = foggy(constant);
        let shaded = PackedColor::from_rgb(ambient, alpha);
        // Multiplying in this order gives other last bits than in the other cases.
        let (ambient, diffuse) = (ambient * 255.0, diffuse * 255.0);
        for (i, vertex) in vertices.iter_mut().enumerate() {
            let cos = sun_at(i);
            let color = if cos > 0.0 {
                PackedColor::from_rgb_255(ambient + diffuse * cos, alpha)
            } else {
                shaded
            };
            set(vertex, source, i, color, specular);
        }
    } else {
        let shaded = PackedColor::from(ambient);
        for (i, vertex) in vertices.iter_mut().enumerate() {
            let (alpha, specular) = foggy(fog_at(i));
            let cos = sun_at(i);
            let color = if cos > 0.0 {
                PackedColor::from_rgb(ambient + diffuse * cos, alpha)
            } else {
                shaded.with_alpha(alpha)
            };
            set(vertex, source, i, color, specular);
        }
    }
}

/// `DoLightingColorized`: the ground, whose vertices have a colour of a palette. `eye` is how the
/// eye has got used to the brightness.
pub fn light_ground(
    vertices: &mut [ScreenVertex],
    source: &Source,
    lighting: &Lighting,
    palette: &[PackedColor],
    eye: Color,
    spec: u32,
) {
    let color = Color::WHITE * eye;
    let material = Material { flags: spec, ..Material::normal(color) };
    let (diffuse, ambient) = material.reflect(lighting.sun.diffuse, lighting.sun.ambient);
    let color = color * lighting.night;
    let dimmed = Material { diffuse: color, ambient: color, ..material };
    let lamps = lighting.lamps(lighting.night, &dimmed, &Matrix4::IDENTITY);
    let direction = lighting.sun.direction.normalized();
    let is_water = LegacySpec::split(spec).backend.has(Backend::IS_WATER);

    for (i, vertex) in vertices.iter_mut().enumerate() {
        let normal = at(source.normals, i as i32);
        let cos = at_least(direction.dot(normal), 0.0);
        let mut color = diffuse * cos + ambient;
        for lamp in &lamps {
            color += lamp.light(at(source.positions, i as i32), normal);
        }
        let index = (at(source.flags, i as i32) & flags::USER_MASK) / flags::USER_STEP;
        // DIVERGENCE: C++ reads behind a palette that is too short. Here it goes on with black.
        let color = color * Color::from(at(palette, index as i32)) * 2.0;
        let mut fog = (lighting.fog.at)(lighting.view.distance2(i));
        if is_water {
            fog = 0x80 - (fog >> 1);
        }
        set(vertex, source, i, PackedColor::from_rgb(color, 0xff), visibility(fog));
        let Uv { u, v } = vertex.t0;
        vertex.t1 = Uv { u: u * 32.0, v: v * 32.0 };
    }
}

/// `DoSkyLighting`: `around` is the colour of the sky near the sun, `sky` that of all of it.
pub fn light_sky(
    vertices: &mut [ScreenVertex],
    source: &Source,
    sun_direction: Vector3,
    [around, sky, eye]: [Color; 3],
) {
    for (i, vertex) in vertices.iter_mut().enumerate() {
        let cos = at_least((-sun_direction).dot(at(source.normals, i as i32)), 0.0);
        let cos2 = cos * cos;
        let color = around * (cos2 * cos2 * cos2) + sky;
        let color = PackedColor::from_rgb(color * eye, 0xff);
        set(vertex, source, i, color, PackedColor::BLACK);
    }
}

/// What makes stars and lines more or less visible.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub width: i32,
    pub height: i32,
    /// `InvLeft` of the camera.
    pub zoom: f32,
}

/// The stars, whose own brightness is in their flags. `clear` is how much of the sky the clouds let
/// through, and `visible` how much daylight does.
pub fn light_stars(
    vertices: &mut [ScreenVertex],
    source: &Source,
    sun_direction: Vector3,
    world_to_model: &Matrix4,
    [clear, visible]: [f32; 2],
    screen: &Screen,
    eye: Color,
) {
    // The brightness is meant for 640 by 480 pixels.
    let pixels = f64::from(screen.width.wrapping_mul(screen.height));
    let brightness = (1.5 * f64::from(clear) - 0.5)
        * f64::from(visible)
        * pixels
        * (1.0 / (640.0 * 480.0))
        * f64::from(screen.zoom);
    let brightness = brightness as f32;
    let direction = world_to_model.rotate(sun_direction).normalized();
    for (i, vertex) in vertices.iter_mut().enumerate() {
        let position = at(source.positions, i as i32);
        // Those near the sun are not seen.
        let mut near_sun = (-position).dot(direction);
        if near_sun > 0.0 {
            near_sun *= position.inv_size();
            near_sun *= near_sun;
            near_sun *= near_sun;
        } else {
            near_sun = 0.0;
        }
        let own = f64::from(at(source.flags, i as i32) & flags::USER_MASK);
        let own = (own * (1.0 / 255.0 / f64::from(flags::USER_STEP))) as f32;
        let alpha = saturate(brightness * own * (1.0 - near_sun), 0.0, 1.0);
        set(vertex, source, i, PackedColor::from(eye.with_alpha(alpha)), PackedColor::BLACK);
    }
}

/// `DoLineLighting`: the alpha of `color` is how wide the lines are.
pub fn light_lines(
    vertices: &mut [ScreenVertex],
    source: &Source,
    view: &View,
    screen: &Screen,
    color: Color,
    eye: Color,
) {
    let scale = (f64::from(screen.width) * (1.0 / 640.0) * f64::from(screen.zoom)) as f32;
    for (i, vertex) in vertices.iter_mut().enumerate() {
        let distance2 = view.distance2(i);
        // Those further away look thinner.
        let near =
            if distance2 > 9.0 { 100.0 * inv_sqrt(distance2) } else { (100.0_f64 / 3.0) as f32 };
        let color = color.with_alpha(saturate(scale * color.a * near, 0.0, 1.0));
        set(vertex, source, i, PackedColor::from(color * eye), PackedColor::BLACK);
    }
}

/// `DoCloudLighting`: `brightness` and `alpha` are those of all clouds.
pub fn light_clouds(
    vertices: &mut [ScreenVertex],
    source: &Source,
    sun: &SunLight,
    view: &View,
    fog: &Fog,
    [brightness, alpha]: [f32; 2],
    eye: Color,
) {
    let (diffuse, ambient) = Material::normal(eye).reflect(sun.diffuse, sun.ambient);
    let color = ((diffuse * 1.0 + ambient) * brightness).with_alpha(alpha) * eye;
    let packed = PackedColor::from(color);
    let foggy = |fog: f32| {
        let alpha = round_down((1.0 - fog) * color.a * 255.0).clamp(0, 255);
        packed.with_alpha(alpha)
    };
    for (i, vertex) in vertices.iter_mut().enumerate() {
        let fog =
            if fog.constant >= 0.0 { fog.constant } else { part((fog.at)(view.distance2(i))) };
        set(vertex, source, i, foggy(fog), PackedColor::BLACK);
    }
}

/// Of 255.
fn part(value: i32) -> f32 {
    (f64::from(value) * (1.0 / 255.0)) as f32
}

/// `DoShadowLighting`: shadows are black. `darkness` is up to 255.
pub fn light_shadow(
    vertices: &mut [ScreenVertex],
    source: &Source,
    view: &View,
    fog: &Fog,
    darkness: i32,
) {
    for (i, vertex) in vertices.iter_mut().enumerate() {
        let fog = (fog.at)(view.distance2(i));
        let alpha = darkness.wrapping_mul(0xff_i32.wrapping_sub(fog)) >> 8;
        let color = PackedColor::BLACK.with_alpha(alpha.clamp(0, 255));
        set(vertex, source, i, color, PackedColor::BLACK);
    }
}

/// `DoLightLighting`: things that shine themselves, by night.
pub fn light_beams(
    vertices: &mut [ScreenVertex],
    source: &Source,
    view: &View,
    fog: &Fog,
    night: f32,
    color: Color,
) {
    const LIGHT: f32 = 1.0 / 16.0;
    let color = PackedColor::from(color);
    let shining = super::kind::SHINING as u32 * flags::USER_STEP;
    for (i, vertex) in vertices.iter_mut().enumerate() {
        let mut fog = part((fog.at)(view.distance2(i)));
        // Only a lamp itself is fully visible, not its beam.
        if at(source.flags, i as i32) & flags::USER_MASK != shining {
            fog = (1.0 - LIGHT) + LIGHT * fog;
        }
        let alpha = round((1.0 - fog) * night * 255.0).clamp(0, 255);
        set(vertex, source, i, color.with_alpha(alpha), PackedColor::BLACK);
    }
}

/// The colours of the sun, its halo, the moon and its halo.
pub type SkyObjects = [Color; 4];

/// The last part of `DoLighting`: the sun and the moon. `clear` is how much of the sky the clouds
/// let through, if there are any. Returns how many vertices belong to none of the objects.
pub fn light_sky_objects(
    vertices: &mut [ScreenVertex],
    source: &Source,
    objects: &SkyObjects,
    clear: Option<f32>,
    eye: Color,
) -> usize {
    let eye = eye.with_alpha(1.0);
    let mut unknown = 0;
    for (i, vertex) in vertices.iter_mut().enumerate() {
        let object = match at(source.flags, i as i32) & flags::LIGHT_MASK {
            flags::LIGHT_SUN => Some(0),
            flags::LIGHT_SUN_HALO => Some(1),
            flags::LIGHT_MOON => Some(2),
            flags::LIGHT_MOON_HALO => Some(3),
            _ => None,
        };
        let mut color = object.map_or(Color::WHITE, |object| objects[object] * eye);
        unknown += usize::from(object.is_none());
        if let Some(clear) = clear {
            color.a *= clear;
        }
        set(vertex, source, i, PackedColor::from(color), PackedColor::BLACK);
    }
    unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    const UV: Uv = Uv { u: 0.5, v: 0.25 };
    const SUN: SunLight = SunLight {
        direction: Vector3::UP,
        diffuse: Color::new(0.5, 0.5, 0.5),
        ambient: Color::new(0.25, 0.25, 0.25),
    };

    /// One vertex that faces the light and one that does not, 1 away.
    fn light(run: impl Fn(&mut [ScreenVertex], &Source, View)) -> [ScreenVertex; 2] {
        let mut vertices = [ScreenVertex::default(); 2];
        let flags = [flags::USER_STEP, super::super::kind::SHINING as u32 * flags::USER_STEP];
        let source = Source {
            positions: &[Vector3::UP; 2],
            normals: &[Vector3::UP, -Vector3::UP],
            flags: &flags,
            uvs: &[UV; 2],
        };
        let view = View { points: &[Vector3::FORWARD; 2], inv_scale: [1.0; 2] };
        run(&mut vertices, &source, view);
        assert!(vertices.iter().all(|vertex| vertex.t0 == UV));
        vertices
    }

    fn colors(vertices: [ScreenVertex; 2]) -> [u32; 4] {
        let [a, b] = vertices;
        [a.color, a.specular, b.color, b.specular].map(|color| color.0)
    }

    fn material(flags: u32, constant: f32, night: f32) -> [u32; 4] {
        let lamp = Lamp {
            position: Vector3::ZERO,
            direction: Vector3::UP,
            diffuse: Color::new(0.5, 0.0, 0.0),
            ambient: Color::BLACK,
            start: 10.0,
            is_reflector: false,
        };
        colors(light(|vertices, source, view| {
            let fog = Fog { constant, at: &|distance2| (distance2 * 16.0) as i32 };
            let lighting = Lighting { sun: SUN, lamps: &[lamp], night, view, fog };
            let material = Material { flags, ..Material::normal(Color::WHITE) };
            light_material(vertices, source, &lighting, &material, &Matrix4::IDENTITY, 0.5);
        }))
    }

    #[test]
    fn materials() {
        const ALPHA_FOG: u32 = Backend::IS_ALPHA_FOG.bits();
        const COLORED: u32 = Routing::IS_COLORED.bits();
        const NO_SUN: u32 = MaterialFlags::DISABLE_SUN.bits();
        assert_eq!(material(0, 0.0, 0.0), [0xffbf_bfbf, 0xff00_0000, 0xff40_4040, 0xff00_0000]);
        assert_eq!(material(0, -1.0, 0.0), [0xffbf_bfbf, 0xef00_0000, 0xff40_4040, 0xef00_0000]);
        let alpha = material(ALPHA_FOG | COLORED, -1.0, 0.0);
        assert_eq!(alpha, [0x77bf_bfbf, 0xff00_0000, 0x7740_4040, 0xff00_0000]);
        assert_eq!(material(Routing::FOG_DISABLED.bits(), -1.0, 0.0)[1], 0xff00_0000);
        assert_eq!(material(0, 0.0, 1.0)[0], 0xffff_bfbf);
        let [lit, _, unlit, _] = material(NO_SUN, 0.0, 0.0);
        assert_eq!(unlit, 0xff00_0000);
        assert!(lit & 0xffff == 0 && lit & 0xff_0000 >= 0x7f_0000);
    }

    #[test]
    fn ground() {
        let palette = [PackedColor(0), PackedColor(0xff80_8080)];
        let lit = |spec| {
            light(|vertices, source, view| {
                let fog = Fog { constant: 0.0, at: &|_| 16 };
                let lighting = Lighting { sun: SUN, lamps: &[], night: 1.0, view, fog };
                light_ground(vertices, source, &lighting, &palette, Color::WHITE, spec);
            })
        };
        let vertices = lit(0);
        assert_eq!(colors(vertices), [0xffc0_c0c0, 0xef00_0000, 0xff00_0000, 0xef00_0000]);
        assert_eq!(vertices[0].t1, Uv { u: 16.0, v: 8.0 });
        assert_eq!(colors(lit(Backend::IS_WATER.bits()))[1], 0x8700_0000);
    }

    #[test]
    fn sky() {
        let sky = colors(light(|vertices, source, _| {
            let colors = [Color::WHITE, Color::BLACK, Color::new(1.0, 0.0, 0.0)];
            light_sky(vertices, source, -Vector3::UP, colors);
        }));
        assert_eq!(sky, [0xffff_0000, 0xff00_0000, 0xff00_0000, 0xff00_0000]);
        let screen = Screen { width: 640, height: 480, zoom: 1.0 };
        let stars = |sun| {
            colors(light(|vertices, source, _| {
                let clear = [1.0, 1.0];
                let eye = Color::WHITE;
                light_stars(vertices, source, sun, &Matrix4::IDENTITY, clear, &screen, eye);
            }))
        };
        assert_eq!(stars(Vector3::UP)[..3], [0x01ff_ffff, 0xff00_0000, 0xc8ff_ffff]);
        assert_eq!(stars(-Vector3::UP)[2], 0x00ff_ffff);
        let clouds = |constant| {
            colors(light(|vertices, source, view| {
                let fog = Fog { constant, at: &|_| 51 };
                light_clouds(vertices, source, &SUN, &view, &fog, [1.0, 1.0], Color::WHITE);
            }))
        };
        // Rounding down an odd whole number gives one less.
        assert_eq!((clouds(0.0)[0], clouds(-1.0)[0]), (0xfebf_bfbf, 0xccbf_bfbf));
    }

    #[test]
    fn others() {
        let screen = Screen { width: 640, height: 480, zoom: 1.0 };
        let lines = colors(light(|vertices, source, view| {
            let color = Color::WHITE.with_alpha(0.015);
            light_lines(vertices, source, &view, &screen, color, Color::WHITE);
        }));
        assert_eq!(lines[0], 0x7fff_ffff);
        let fog = Fog { constant: 0.0, at: &|_| 51 };
        let shadow = colors(light(|vertices, source, view| {
            light_shadow(vertices, source, &view, &fog, 128);
        }));
        assert_eq!(shadow[0], 0x6600_0000);
        let beams = colors(light(|vertices, source, view| {
            light_beams(vertices, source, &view, &fog, 1.0, Color::WHITE);
        }));
        assert_eq!((beams[0], beams[2]), (0x0dff_ffff, 0xccff_ffff));
        let mut vertices = [ScreenVertex::default(); 2];
        let source = Source { flags: &[flags::LIGHT_MOON, 0], ..Source::default() };
        let objects = [Color::BLACK, Color::BLACK, Color::new(0.0, 1.0, 0.0), Color::BLACK];
        let unknown = light_sky_objects(&mut vertices, &source, &objects, Some(0.5), Color::WHITE);
        assert_eq!((unknown, vertices[0].color.0), (1, 0x8000_ff00));
    }
}
