use std::path::Path;

use poseidon_core::math::Vector3;
use poseidon_render::color::Color;
use poseidon_render::light::{kind, Lamp, Material, Sun, TextureMaterial};

use super::math::{dump_orientation, dump_vector, position, transform, vector};
use super::{computed, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const LIGHT: Op = Op { name: "render_light", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(24, 40, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

fn step(script: &mut Script, out: &mut Dump) {
    match script.choice(4) {
        0 => sun(script, out),
        1 => materials(script, out),
        _ => lamps(script, out),
    }
}

pub(super) fn color(script: &mut Script) -> Color {
    let [r, g, b, a] = script.floats(0.0, 1.5);
    Color { r, g, b, a }
}

pub(super) fn dump_color(out: &mut Dump, key: &str, Color { r, g, b, a }: Color) {
    computed(out, key, &[r, g, b, a]);
}

/// The kinds that differ, and two that do not.
pub(super) fn material(script: &mut Script) -> Material {
    let color = color(script);
    Material::of_kind(color, script.choice(11) as i32 + kind::SHINING - 1)
}

fn dump_material(out: &mut Dump, material: &Material) {
    dump_color(out, "emissive", material.emissive);
    dump_color(out, "ambient", material.ambient);
    dump_color(out, "diffuse", material.diffuse);
    dump_color(out, "specular", material.specular);
    dump_color(out, "forced", material.forced_diffuse);
    out.int("flags", material.flags);
    out.int("power", material.specular_power);
}

pub(super) fn new_sun(script: &mut Script) -> Sun {
    let [latitude, year, day] =
        [script.float(-1.6, 1.6), script.float(0.0, 1.0), script.float(0.0, 1.0)];
    // Without a world it is the one of Croatia.
    let latitude = if script.flag() { latitude } else { -40.0 * std::f32::consts::PI / 180.0 };
    Sun::new(latitude, year, day)
}

fn sun(script: &mut Script, out: &mut Dump) {
    let sun = new_sun(script);
    dump_vector(out, "direction", sun.direction);
    dump_vector(out, "shadow", sun.shadow_direction);
    dump_vector(out, "moon", sun.moon_direction);
    dump_vector(out, "moon up", sun.moon_up);
    dump_orientation(out, "stars", sun.stars);
    dump_color(out, "full", sun.full);
    dump_color(out, "ambient", sun.ambient);
    dump_color(out, "color", sun.color);
    dump_color(out, "object", sun.object);
    dump_color(out, "halo", sun.halo);
    dump_color(out, "moon", sun.moon_object);
    dump_color(out, "moon halo", sun.moon_halo);
    dump_color(out, "sky", sun.sky);
    dump_color(out, "sky around", sun.sky_around);
    computed(out, "phase", &[sun.moon_phase, sun.night, sun.stars_visible]);
    let (diffuse, ambient) = material(script).reflect(color(script), sun.ambient);
    dump_color(out, "reflected", diffuse);
    dump_color(out, "reflected", ambient);
}

fn materials(script: &mut Script, out: &mut Dump) {
    let mut material = material(script);
    material.flags = script.bits();
    dump_material(out, &material);
    let mut other = material;
    let change = script.float(-0.002, 0.002);
    let color = match script.choice(5) {
        0 => &mut other.emissive,
        1 => &mut other.ambient,
        2 => &mut other.diffuse,
        3 => &mut other.specular,
        _ => &mut other.forced_diffuse,
    };
    match script.choice(4) {
        0 => color.r += change,
        1 => color.g += change,
        2 => color.b += change,
        _ => color.a += change,
    }
    if script.choice(8) == 0 {
        other.flags ^= 1;
    }
    out.int("alike", material.is_like(&other));

    let texture = texture_material(script);
    let eye = self::color(script);
    let mut combined = texture.combine(&material, eye);
    dump_material(out, &combined);
    combined = texture.combine(&combined, eye);
    dump_material(out, &combined);
}

fn texture_material(script: &mut Script) -> TextureMaterial {
    TextureMaterial {
        emissive: color(script),
        ambient: color(script),
        diffuse: color(script),
        forced_diffuse: color(script),
        specular: color(script),
        // What is no int is undefined in C++.
        specular_power: script.choice(100) as f32 / 8.0,
    }
}

pub(super) fn lamp(script: &mut Script) -> Lamp {
    let position = position(script);
    let direction = vector(script, 1.0).normalized();
    let (diffuse, ambient) = (color(script), color(script));
    let brightness = script.float(0.001, 0.5);
    let is_reflector = script.flag();
    let start =
        if is_reflector { Lamp::reflector_start(diffuse, brightness) } else { 50.0 * brightness };
    Lamp { position, direction, diffuse, ambient, start, is_reflector }
}

/// Most points are somewhere in the light.
fn in_light(script: &mut Script, lamp: &Lamp) -> Vector3 {
    let aside = vector(script, 0.3);
    let distance = script.float(-5.0, 60.0);
    lamp.position + (lamp.direction + aside) * distance
}

fn lamps(script: &mut Script, out: &mut Dump) {
    let (lamp, other) = (self::lamp(script), self::lamp(script));
    computed(out, "start", &[lamp.start, lamp.brightness(), lamp.sort_brightness()]);
    out.int("compare", lamp.compare(&other, position(script)));
    for _ in 0..3 {
        out.int("reaches", lamp.reaches(in_light(script, &lamp)));
        let point = in_light(script, &lamp);
        computed(out, "flare", &[lamp.flare_intensity(point, vector(script, 1.0))]);
    }
    let prepared = lamp.prepare(&material(script), &transform(script, 10.0));
    for _ in 0..3 {
        let point = in_light(script, &prepared.0);
        dump_color(out, "light", prepared.light(point, vector(script, 1.0)));
    }
}
