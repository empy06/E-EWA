use std::path::Path;

use poseidon_core::math::{Matrix3, Matrix4, Vector3};
use poseidon_render::mesh::{self, Frustum};
use poseidon_render::shape::clip::{self, Clipper};
use poseidon_render::shape::faces::{Faces, Layout, NewFaces};
use poseidon_render::shape::ground::{self, lay_on_ground, Grid, VerticesMut};
use poseidon_render::shape::sections::{Look, Section};
use poseidon_render::shape::shadow;
use poseidon_render::shape::surface::change_flags;

use super::math::{dump_vector, orientation};
use super::mesh::{Screen, Table};
use super::scene::{camera, Landscape};
use super::shape::{dump_faces, dump_sections, special, texture, ON_SURFACE};
use super::{computed, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const SHAPE_SPLIT: Op =
    Op { name: "render_shape_split", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(48, 12, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

fn step(script: &mut Script, out: &mut Dump) {
    match script.choice(4) {
        0 => clip(script, out),
        1 => split_view(script, out),
        2 => split_shape(script, out),
        _ => shadow(script, out),
    }
}

/// `OnSurface | IsShadow | IsAlphaFog`.
const SHADOW_FLAGS: u32 = 0x8_0042;

const GRID: Grid = Grid { size: 10.0, inv_size: 1.0 / 10.0 };

/// Faces that still have room for corners after they are cut.
fn few_faces(script: &mut Script, vertices: usize) -> NewFaces {
    let mut faces = NewFaces::with_capacity(0, Layout::ITANIUM);
    let on_surface = if script.flag() { ON_SURFACE } else { 0 };
    let mut look = (0, 0);
    for i in 0..script.choice(9) {
        if script.flag() || i == 0 {
            look = (texture(script), special(script) | on_surface);
        }
        let mut corners = Vec::new();
        if script.choice(12) == 0 {
            for _ in 0..3 {
                let corner = script.choice(vertices as u32) as i16;
                let count = 1 + script.choice(62);
                corners.extend((0..count).map(|_| corner));
            }
        } else {
            let count = if script.choice(12) == 0 { 1 } else { 3 } + script.choice(4);
            corners.extend((0..count).map(|_| script.choice(vertices as u32) as i16));
        }
        faces.push(look.0, look.1, corners.into_iter());
    }
    faces
}

fn some_sections(script: &mut Script, faces: Faces) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    for face in faces.iter() {
        if script.choice(4) == 0 || sections.is_empty() {
            let (texture, special) = (texture(script), special(script));
            let look = Look { texture, special, material: script.choice(3) as i32 };
            sections.push(Section { look, faces: face.at.start..face.at.start });
        }
        if let Some(section) = sections.last_mut() {
            section.faces.end = face.at.end;
        }
    }
    sections
}

/// Points that are moved to greater heights end up elsewhere, by rounding, and then thousands of
/// kilometers may have to be cut.
const REACH: f32 = 20.0;

/// So close that not too many squares have to be cut.
fn close(script: &mut Script, reach: f32) -> f32 {
    let value = script.float(-reach, reach);
    if value.abs() <= reach {
        value
    } else {
        0.0
    }
}

fn close_vector(script: &mut Script, reach: f32) -> Vector3 {
    let [x, y, z] = std::array::from_fn(|_| close(script, reach));
    Vector3::new(x, y, z)
}

/// Where something is in the world.
fn place(script: &mut Script) -> Matrix4 {
    let [x, y] = script.floats(-4.0, 4.0);
    let scale = close_vector(script, 0.5) + Vector3::new(1.0, 1.0, 1.0);
    let orientation = Matrix3::rotation_x(x) * Matrix3::rotation_y(y);
    // The landscape is from 0 to 70 m; it is flat below the ground elsewhere.
    let far = if script.choice(8) == 0 { 12750.0 } else { 35.0 };
    let position = close_vector(script, 40.0) + Vector3::new(far, 0.0, far);
    Matrix4 { orientation: Matrix3::scaling(scale.x, scale.y, scale.z) * orientation, position }
}

fn cut_screen(
    screen: &mut Screen,
    camera: Frustum,
    sections: &mut [Section],
    mut cut: impl FnMut(&mut Clipper, &Section),
) -> NewFaces {
    let Screen { points, vertices, flags } = screen;
    let table = mesh::Table { points: &mut points[..], vertices };
    let clipped = NewFaces::with_capacity(0, Layout::ITANIUM);
    let mut clipper = Clipper::new(table, flags, camera, clipped);
    for section in sections {
        let start = clipper.faces().words().len();
        cut(&mut clipper, section);
        section.faces = start..clipper.faces().words().len();
    }
    let (faces, new) = clipper.finish();
    screen.append(new);
    faces
}

fn clip(script: &mut Script, out: &mut Dump) {
    let camera = camera(script);
    let count = 3 + script.choice(12);
    let mut screen = Screen::new(script, &camera, count);
    if script.flag() {
        // Without other flags, nothing has to be done for some faces.
        screen.flags.iter_mut().for_each(|flags| *flags &= mesh::flags::VIEW);
    }
    let faces = few_faces(script, count);
    let mut sections = some_sections(script, faces.as_faces());
    let planes = match script.choice(4) {
        0 => 0,
        1 => script.choice(128) as u32,
        _ => mesh::flags::VIEW,
    };
    let cull = script.flag();
    let clipped = cut_screen(&mut screen, camera, &mut sections, |clipper, section| {
        clipper.clip(faces.as_faces(), section.faces.clone(), planes, cull);
    });
    dump_faces(out, clipped.as_faces());
    dump_sections(out, &sections);
    screen.dump(out);
}

fn split_view(script: &mut Script, out: &mut Dump) {
    let camera = camera(script);
    let count = 3 + script.choice(8);
    let mut screen = Screen::new(script, &camera, count);
    let to_world = place(script);
    let to_view = to_world.inverse_scaled();
    for point in &mut screen.points {
        *point = close_vector(script, 15.0);
    }
    let normals = if script.choice(8) == 0 { orientation(script) } else { to_view.orientation };
    let landscape = Landscape::new(script).limited(REACH);
    let faces = few_faces(script, count);
    let mut sections = some_sections(script, faces.as_faces());
    let y = close(script, 5.0);
    let ground = clip::Ground { grid: GRID, to_world, to_view, normals, y };
    let clipped = cut_screen(&mut screen, camera, &mut sections, |clipper, section| {
        let surface = |x, z| landscape.surface(x, z);
        clipper.clip_to_ground(faces.as_faces(), section.faces.clone(), &ground, surface);
    });
    dump_faces(out, clipped.as_faces());
    dump_sections(out, &sections);
    screen.dump(out);
}

fn split_shape(script: &mut Script, out: &mut Dump) {
    let count = 3 + script.choice(8);
    let mut table = Table::new(script, count);
    for position in &mut table.positions {
        *position = close_vector(script, 15.0);
    }
    let to_world = place(script);
    let landscape = Landscape::new(script).limited(REACH);
    let faces = few_faces(script, count);
    let y = close(script, 5.0);
    let keep_height = script.choice(3) as f32 * 0.5;
    let ground = ground::Ground { grid: GRID, to_world, y, keep_height };
    let vertices = VerticesMut {
        positions: &mut table.positions,
        normals: &table.normals,
        flags: &mut table.flags,
        uvs: &table.uvs,
    };
    let surface = |x, z| landscape.surface(x, z);
    let (faces, new) = lay_on_ground(faces.as_faces(), vertices, &ground, surface);
    new.into_iter().for_each(|vertex| table.push(vertex));
    dump_faces(out, faces.as_faces());
    dump_sections(out, &[]);
    dump_vertices(out, &table);
}

fn dump_vertices(out: &mut Dump, table: &Table) {
    out.int("vertices", table.positions.len() as i64);
    for i in 0..table.positions.len() {
        let vertex = table.get(i);
        dump_vector(out, "position", vertex.position);
        dump_vector(out, "normal", vertex.normal);
        computed(out, "uv", &[vertex.uv.u, vertex.uv.v]);
        out.int("flags", vertex.flags);
    }
}

fn underground(script: &mut Script) -> Matrix4 {
    let [x, y] = script.floats(-4.0, 4.0).map(|angle| if angle.abs() <= 4.0 { angle } else { 0.0 });
    let orientation = Matrix3::rotation_x(x) * Matrix3::rotation_y(y);
    let position = close_vector(script, 15.0) + Vector3::new(35.0, -60.0, 35.0);
    Matrix4 { orientation, position }
}

/// The shadow is right above every point that is below the ground.
fn shadow(script: &mut Script, out: &mut Dump) {
    let count = 3 + script.choice(8);
    let mut table = Table::new(script, count);
    for position in &mut table.positions {
        *position = close_vector(script, 8.0);
    }
    let faces = few_faces(script, count);
    let landscape = Landscape::new(script).limited(REACH);
    let retain = script.flag();
    let new_shadow = || {
        let mut shadow = faces.clone();
        shadow::darken_faces(&mut shadow.as_faces_mut());
        // All flags of the levels are set at the end.
        change_flags(&mut shadow.as_faces_mut(), !0, SHADOW_FLAGS);
        shadow
    };
    let mut kept = new_shadow();
    for _ in 0..3 {
        let to_world = underground(script);
        let mut light = close_vector(script, 2.0);
        light.y = if light.y > 0.0 && script.choice(8) > 0 { -light.y } else { light.y };
        light.y -= 0.01;
        let height = close(script, 5.0);
        let from_world = to_world.inverse_scaled();
        let mut lit = NewFaces::with_capacity(0, Layout::ITANIUM);
        let mut all = if retain { kept.clone() } else { new_shadow() };
        let to_lit = (!retain).then_some(&mut lit);
        let light_here = from_world.orientation * light;
        let mut casting = all.as_faces_mut();
        shadow::choose_faces(faces.as_faces(), &table.positions, &mut casting, light_here, to_lit);
        let mut is_cast = light.y <= 0.0;
        let cast = |point: Vector3| {
            let y = landscape.surface(point.x, point.z);
            is_cast &= y > -100.0;
            Vector3 { y, ..point }
        };
        let mut points = table.positions.clone();
        shadow::cast_points(&table.positions, &mut points, &to_world, &from_world, height, cast);
        out.int("shadow", is_cast && faces.count() > 0);
        if is_cast && faces.count() > 0 {
            dump_faces(out, if retain { all.as_faces() } else { lit.as_faces() });
            let mut table = table.clone();
            table.positions = points;
            table.flags.fill(mesh::flags::LAND_ON | mesh::flags::VIEW);
            dump_vertices(out, &table);
        }
        kept = all;
    }
}
