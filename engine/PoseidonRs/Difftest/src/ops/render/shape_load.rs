use std::path::Path;

use poseidon_core::math::Vector3;
use poseidon_render::mesh::{flags, Uv, Vertex};
use poseidon_render::shape::faces::{Layout, NewFaces};
use poseidon_render::shape::rules::{self, Occlusion, OcclusionProperties};
use poseidon_render::shape::{body, load, order, surface};

use super::math::dump_transform;
use super::mesh::Table;
use super::shape::{dump_faces, dump_vertices};
use super::{ints, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const SHAPE_LOAD: Op =
    Op { name: "render_shape_load", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(48, 16, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

fn step(script: &mut Script, out: &mut Dump) {
    match script.choice(3) {
        0 => rules(script, out),
        _ => load(script, out),
    }
}

/// Flags of points and what they are in the engine; the last one is hidden.
const POINT_FLAGS: [u32; 8] =
    [0, 1 << 8, 200 << 20, 201 << 20, 7 << 20, flags::FOG_DISABLE, flags::FOG_SKY, 0];

const FACE_FLAGS: [u32; 13] = [
    0,
    1,
    2,
    4,
    8,
    0x10,
    0x20,
    0x100,
    0x300,
    0x100_0000,
    0x600_0000,
    0xfe00_0000,
    // Nobody sets this one.
    0x1000,
];

fn coordinates(script: &mut Script, reach: f32) -> Vector3 {
    let [x, y, z] = script.floats(-reach, reach);
    Vector3::new(x, y, z)
}

/// `LoadTagged` for a level without textures.
fn load(script: &mut Script, out: &mut Dump) {
    let [reversed, geometry_only] = [script.flag(), script.flag()];
    let turn = |mut point: Vector3| {
        if reversed {
            body::turn_around(std::slice::from_mut(&mut point));
        }
        point
    };
    let points: Vec<_> = (0..1 + script.choice(8))
        .map(|_| {
            let kind = script.choice(8);
            (turn(coordinates(script, 10.0)), kind)
        })
        .collect();
    let normals: Vec<_> = (0..1 + script.choice(4))
        .map(|_| {
            let normal = turn(coordinates(script, 1.0));
            let is_finite = [normal.x, normal.y, normal.z].iter().all(|number| number.is_finite());
            if is_finite && !geometry_only {
                normal
            } else {
                Vector3::UP
            }
        })
        .collect();

    let (mut table, mut point_of) = (Table::default(), Vec::new());
    let mut vertex_of = vec![-1_i16; points.len()];
    let mut faces = NewFaces::with_capacity(0, Layout::ITANIUM);
    let mut add = |table: &mut Table, vertex: Vertex, point: usize| {
        let found = table.view().find(&vertex, Some(&point_of), point as i32, 0.005, 0.05);
        let index = found.unwrap_or_else(|| {
            table.push(vertex);
            point_of.push(point as i16);
            point_of.len() - 1
        });
        vertex_of[point] = index as i16;
        index as i16
    };
    let (mut any, mut all) = (0, !0);
    for _ in 0..script.choice(9) {
        let face_flags = FACE_FLAGS[script.choice(13)] | FACE_FLAGS[script.choice(12)];
        let (mut special, material) = load::face_flags(face_flags).unwrap_or_default();
        let mut is_hidden = true;
        let mut corners = Vec::new();
        for _ in 0..3 + script.choice(2) {
            let point = script.choice(points.len() as u32);
            let normal = normals[script.choice(normals.len() as u32)];
            let [u, v] = script.floats(-2.0, 2.0);
            let is_far = u.abs() > 1e5 || v.abs() > 1e5;
            let uv = if is_far || geometry_only { Uv::default() } else { Uv { u, v } };
            let (position, kind) = points[point];
            is_hidden &= kind == 7;
            if kind == 1 {
                special |= super::shape::ON_SURFACE;
            }
            let flags = load::vertex_flags(flags::VIEW | POINT_FLAGS[kind], material);
            corners.push(add(&mut table, Vertex { position, normal, flags, uv }, point));
        }
        corners.swap(0, 1);
        if corners.len() == 4 {
            corners.swap(2, 3);
        }
        special |= if is_hidden { 0x2040_0000 } else { 0 };
        (any, all) = (any | special, all & special);
        faces.push(0, special, corners.into_iter());
    }
    drop(add);
    for (point, &(position, kind)) in points.iter().enumerate() {
        if vertex_of[point] < 0 {
            let flags = flags::VIEW | POINT_FLAGS[kind];
            let normal = Vector3::ZERO;
            let vertex = Vertex { position, normal, flags, uv: Uv::default() };
            let found = table.view().find(&vertex, Some(&point_of), point as i32, 0.005, 0.05);
            vertex_of[point] = found.unwrap_or(point_of.len()) as i16;
            if found.is_none() {
                table.push(vertex);
                point_of.push(point as i16);
            }
        }
    }
    let vertices = order::VertexArrays {
        positions: &mut table.positions,
        normals: &mut table.normals,
        flags: &mut table.flags,
        uvs: &mut table.uvs,
        points: &mut point_of,
    };
    order::sort_vertices(vertices, &mut vertex_of, &mut faces.as_faces_mut());
    // All of them are of no texture.
    surface::clamp_textures(&mut faces.as_faces_mut(), &[0], &table.uvs, |_, uv| uv);
    let dump = |table: &Table, out: &mut Dump| {
        dump_vertices(out, table);
        ints(out, "point", point_of.iter().copied());
        ints(out, "vertex", vertex_of.iter().copied());
        dump_faces(out, faces.as_faces());
    };
    dump(&table, out);
    // Alpha, transparent, animated and on the surface; no shadow and the bias.
    out.int("special", any & 0x1_0302 | all & 0xc00_0020);

    body::turn_around(&mut table.positions);
    body::turn_around(&mut table.normals);
    dump(&table, out);
}

const TYPES: [&str; 27] = [
    "tree",
    "small tree",
    "bush",
    "building",
    "house",
    "forest border",
    "forest triangle",
    "church",
    "chapel",
    "cross",
    "rock",
    "bunker",
    "fortress",
    "fountain",
    "quay",
    "view-tower",
    "lighthouse",
    "fuelstation",
    "hospital",
    "fence",
    "wall",
    "hide",
    "busstop",
    "forest square",
    "",
    "forest",
    "tree ",
];

/// What an object with several levels says and what follows from its size.
fn rules(script: &mut Script, out: &mut Dump) {
    const HIDE: usize = 22;
    let map_type = rules::map_type(TYPES[script.choice(27)].as_bytes()).unwrap_or(HIDE);
    let sphere = [1.0, 2.0, 2.0625, 5.0, 5.0625, 40.0][script.choice(6)];
    let vertex_flags = [0, 0, 0, 1 << 8, 1 << 12, flags::FOG_DISABLE][script.choice(6)];
    let [can_occlude, can_be_occluded, animated] =
        std::array::from_fn(|_| [None, Some(false), Some(true)][script.choice(3)]);
    let has_proxy = script.flag();
    let has_view = script.choice(4) > 0;
    let faces = script.choice(9) + usize::from(has_proxy);
    let corners = has_proxy.then(|| {
        std::array::from_fn(|i| {
            let position = coordinates(script, 0.5);
            let i = i as f32;
            let Vector3 { x, y, z } = position;
            if [x, y, z].iter().all(|number| number.abs() <= 0.5) {
                position
            } else {
                Vector3::new(0.0, 0.25 * i, 0.0625 * i * i)
            }
        })
    });
    let view_faces = if has_view { script.choice(9) } else { 0 };
    let has_can_be_occluded = can_be_occluded.is_some();
    let Occlusion { can_occlude, can_be_occluded } = rules::occlusion(
        Occlusion::default(),
        sphere,
        faces as i32,
        view_faces as i32,
        OcclusionProperties { can_occlude, has_can_be_occluded },
    );
    out.int("map", map_type as i64);
    out.int("occludes", can_occlude);
    out.int("occluded", can_be_occluded);
    let vertex_flags = flags::VIEW | vertex_flags;
    let needs_animation = rules::needs_animation(vertex_flags, vertex_flags);
    out.int("animated", animated.unwrap_or(needs_animation));
    out.int("proxies", corners.is_some());
    if let Some(corners) = corners {
        let mut frame = body::proxy_frame(corners);
        // The shape of the proxy has no center.
        frame.position = frame.transform(Vector3::ZERO);
        dump_transform(out, "proxy", frame);
    }
}
