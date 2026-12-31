use std::path::Path;

use poseidon_core::math::Vector3;
use poseidon_render::color::{Color, PackedColor};
use poseidon_render::detail::{texture_levels, Appearance, DetailSettings, TextureSize};
use poseidon_render::light::table::*;
use poseidon_render::light::{Lamp, Sun};
use poseidon_render::mesh::{flags, ScreenVertex, Uv};
use poseidon_render::transform::*;

use super::light::{color, lamp, material, new_sun};
use super::math::{dump_vector, position, transform, vector};
use super::scene::{camera, FogTable};
use super::{computed, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const TABLE: Op = Op { name: "render_table", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(32, 40, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

fn step(script: &mut Script, out: &mut Dump) {
    match script.choice(7) {
        0 => detail(script, out),
        1 | 2 => transformation(script, out),
        _ => lighting(script, out),
    }
}

fn detail(script: &mut Script, out: &mut Dump) {
    let texture = TextureSize {
        width: 1 << script.choice(12),
        height: 1 << script.choice(12),
        levels: 1 + script.choice(10) as i32,
        limit: 1 << script.choice(12),
        is_transparent: script.flag(),
    };
    let seen = Appearance {
        distance2: script.float(0.0, 1000.0),
        area: script.float(0.0, 100.0),
        scale: [script.float(0.0, 1000.0), script.float(0.5, 2.0)],
    };
    let settings = DetailSettings {
        drop: script.float(0.0, 4.0),
        drop_always: script.float(-1.0, 2.0),
        drop_levels: script.choice(3) as i32,
        cockpit_limit: 1 << script.choice(12),
    };
    let (level, top) = texture_levels(&texture, &seen, &settings, script.bits());
    out.int("level", level);
    out.int("top", top);
}

/// A `VertexTable`, and what becomes of it.
struct Mesh {
    positions: Vec<Vector3>,
    normals: Vec<Vector3>,
    flags: Vec<u32>,
    uvs: Vec<Uv>,
    points: Vec<Vector3>,
    vertices: Vec<ScreenVertex>,
}

impl Mesh {
    fn new(script: &mut Script) -> Self {
        let mut mesh = Self {
            positions: Vec::new(),
            normals: Vec::new(),
            flags: Vec::new(),
            uvs: Vec::new(),
            points: Vec::new(),
            vertices: Vec::new(),
        };
        for _ in 0..script.choice(8) {
            mesh.positions.push(position(script));
            mesh.normals.push(vector(script, 1.0));
            mesh.points.push(vector(script, 40.0));
            let [u, v] = script.floats(-2.0, 2.0);
            mesh.uvs.push(Uv { u, v });
            mesh.flags.push(script.bits());
            mesh.vertices.push(ScreenVertex::default());
        }
        mesh
    }

    fn dump(&self, out: &mut Dump) {
        out.int("vertices", self.vertices.len() as i64);
        for (vertex, point) in self.vertices.iter().zip(&self.points) {
            dump_vector(out, "point", *point);
            dump_vector(out, "position", vertex.position);
            computed(out, "rhw", &[vertex.rhw]);
            out.int("color", vertex.color.0);
            out.int("specular", vertex.specular.0);
            computed(out, "uv", &[vertex.t0.u, vertex.t0.v, vertex.t1.u, vertex.t1.v]);
        }
        self.flags.iter().for_each(|&flags| out.int("flags", flags));
    }
}

fn transformation(script: &mut Script, out: &mut Dump) {
    let mut mesh = Mesh::new(script);
    let to_view = transform(script, 20.0);
    let camera_scale = transform(script, 5.0);
    let hints = match script.choice(4) {
        0 => [flags::DECAL; 2],
        1 => [flags::DECAL_VERTICAL; 2],
        2 => [flags::DECAL_MASK, 0],
        _ => [0; 2],
    };
    if hints == [0; 2] {
        transform_points(&mut mesh.points, &mesh.positions, &to_view);
    } else {
        let Mesh { points, positions, flags, .. } = &mut mesh;
        transform_decals(points, positions, flags, hints, &to_view, &camera_scale);
    }
    let (frustum, mask) = (camera(script), script.bits() & 0x7f);
    let (any, all) = check_clipping(&mesh.points, &mut mesh.flags, &frustum, mask);
    out.int("any", any);
    out.int("all", all);

    let mut projection = transform(script, 5.0);
    let limits = ScreenLimits {
        min_x: script.int(-50, 10) as f32,
        max_x: script.int(10, 50) as f32,
        min_y: script.int(-50, 10) as f32,
        max_y: script.int(10, 50) as f32,
    };
    let [can_bias, is_biased] = [script.flag(), script.flag()];
    let [add, factor] = script.floats(-1.0, 1.0);
    if !can_bias && is_biased {
        projection = bias_projection(&projection, add, factor);
    }
    let vertex_flags = script.flag().then_some(&mesh.flags[..]);
    project_points(&mut mesh.vertices, &mesh.points, vertex_flags, &projection, &limits);
    mesh.dump(out);
}

/// What the functions ask the scene, the engine and the landscape for.
struct Scene {
    sun: Sun,
    diffuse: Color,
    lamps: Vec<Lamp>,
    inv_scale: [f32; 2],
    constant_fog: f32,
    fogs: [FogTable; 3],
    /// `GetConstantColor`.
    color: Color,
    eye: Color,
    screen: Screen,
    has_land: bool,
    /// Brightness and alpha of clouds, and how much of the sky they let through.
    clouds: [f32; 3],
    darkness: i32,
}

impl Scene {
    fn new(script: &mut Script) -> Self {
        Self {
            sun: new_sun(script),
            diffuse: color(script),
            lamps: (0..script.choice(3)).map(|_| lamp(script)).collect(),
            inv_scale: script.floats(0.5, 2.0),
            constant_fog: script.float(-1.0, 1.0),
            fogs: std::array::from_fn(|_| FogTable::new(script)),
            color: color(script),
            eye: color(script),
            screen: Screen {
                width: script.choice(256) as i32 * 10,
                height: script.choice(256) as i32 * 8,
                zoom: script.float(0.5, 2.0),
            },
            has_land: script.flag(),
            clouds: script.floats(0.0, 1.0),
            darkness: script.int(0, 255),
        }
    }

    fn sun_light(&self) -> SunLight {
        let Sun { direction, ambient, .. } = self.sun;
        SunLight { direction, diffuse: self.diffuse, ambient }
    }
}

fn lighting(script: &mut Script, out: &mut Dump) {
    let mut mesh = Mesh::new(script);
    let scene = Scene::new(script);
    let to_model = transform(script, 10.0);
    let material = material(script);
    let spec = script.bits();
    let palette: [_; 256] =
        std::array::from_fn(|i| PackedColor((i as u32).wrapping_mul(0x0103_0507)));

    let Mesh { positions, normals, flags, uvs, points, vertices } = &mut mesh;
    let source = Source { positions, normals, flags, uvs };
    let view = View { points, inv_scale: scene.inv_scale };
    let at: [_; 3] = std::array::from_fn(|i| {
        let table = &scene.fogs[i];
        move |distance2| table.at(distance2)
    });
    let fog = |i: usize| Fog { constant: scene.constant_fog, at: &at[i] };
    let lighting = Lighting {
        sun: scene.sun_light(),
        lamps: &scene.lamps,
        night: scene.sun.night,
        view,
        fog: fog(0),
    };
    let Scene { sun, screen, eye, clouds: [brightness, alpha, clear], .. } = scene;
    match script.choice(11) {
        0 => light_sky(vertices, &source, sun.direction, [sun.sky_around, sun.sky, eye]),
        1 => {
            let sky = [clear, sun.stars_visible];
            light_stars(vertices, &source, sun.direction, &to_model, sky, &screen, eye);
        }
        2 => light_lines(vertices, &source, &view, &screen, scene.color, eye),
        3 => {
            let clouds = if scene.has_land { [brightness, alpha] } else { [1.0; 2] };
            let fog = fog(1).of_draw(spec);
            light_clouds(vertices, &source, &lighting.sun, &view, &fog, clouds, eye);
        }
        4 => light_shadow(vertices, &source, &view, &fog(2), scene.darkness),
        5 => {
            let is_colored = spec & 0x20_0000 != 0;
            let color = if is_colored { eye * scene.color } else { eye };
            light_beams(vertices, &source, &view, &fog(0), sun.night, color);
        }
        6 => {
            let objects = [sun.object, sun.halo, sun.moon_object, sun.moon_halo];
            let is_colored = spec & 0x20_0000 != 0;
            let eye = if is_colored { eye * scene.color } else { eye };
            let clear = scene.has_land.then_some(clear);
            light_sky_objects(vertices, &source, &objects, clear, eye);
        }
        7 => light_ground(vertices, &source, &lighting, &palette, eye, spec),
        _ => {
            let material = poseidon_render::light::Material { flags: spec, ..material };
            // Only some of the vertices.
            let first = script.choice(3).min(vertices.len());
            let last = vertices.len() - script.choice(2).min(vertices.len() - first);
            let part = first..last;
            let source = Source {
                positions: &source.positions[part.clone()],
                normals: &source.normals[part.clone()],
                flags: &source.flags[part.clone()],
                uvs: &source.uvs[part.clone()],
            };
            let view = View { points: &view.points[part.clone()], ..view };
            let lighting = Lighting { view, ..lighting };
            let vertices = &mut vertices[part];
            light_material(vertices, &source, &lighting, &material, &to_model, scene.color.a);
        }
    }
    mesh.dump(out);
}
