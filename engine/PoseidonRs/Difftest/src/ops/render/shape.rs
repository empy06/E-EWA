use std::path::Path;

use poseidon_core::math::{Matrix4, Plane, Vector3};
use poseidon_render::color::Color;
use poseidon_render::mesh::Uv;
use poseidon_render::shape::faces::{Faces, Layout, NewFaces, Texture};
use poseidon_render::shape::sections::{
    find_sections, rows, split_section, Look, Section, Selection,
};
use poseidon_render::shape::{merge, order, phases, surface};

use super::math::{dump_vector, transform, vector};
use super::mesh::Table;
use super::{computed, ints, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const SHAPE: Op =
    Op { name: "render_shape_faces", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(48, 24, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

fn step(script: &mut Script, out: &mut Dump) {
    match script.choice(5) {
        0 => look(script, out),
        1 => sort(script, out),
        2 => sections(script, out),
        3 => merge(script, out),
        _ => phases(script, out),
    }
}

const ALPHA: u32 = 0x100;
const ALPHA_ORDERED: u32 = 0x2_0000;
const HIDDEN: u32 = 0x40_0000;
const HIDDEN_PROXY: u32 = 0x1000_0000;
pub(super) const ON_SURFACE: u32 = 2;
const NO_CLAMP: u32 = 0x2000;

/// Textures are far enough from each other for the difference not to fit into an int.
fn texture_at(index: usize) -> Texture {
    0x2_0000_0000 + index * 0x5000_0000
}

fn index_of(texture: Texture) -> f32 {
    ((texture - texture_at(0)) / 0x5000_0000) as f32
}

fn logical(texture: Texture, uv: Uv) -> Uv {
    let index = index_of(texture);
    Uv { u: uv.u + index / 512.0, v: uv.v * (0.5 + index) - index / 512.0 }
}

fn color(texture: Texture) -> Color {
    let index = index_of(texture);
    Color { r: index * 0.25, g: 1.0, b: 0.5 - index * 0.125, a: index * 0.25 }
}

pub(super) fn texture(script: &mut Script) -> Texture {
    script.choice(7).checked_sub(1).map_or(0, texture_at)
}

pub(super) fn special(script: &mut Script) -> u32 {
    if script.choice(4) == 0 {
        return script.bits();
    }
    [0, 0, ALPHA, ALPHA_ORDERED, HIDDEN, ON_SURFACE, NO_CLAMP, HIDDEN_PROXY][script.choice(8)]
}

pub(super) fn faces(script: &mut Script, least: usize, vertices: usize) -> NewFaces {
    let count = if script.choice(12) == 0 { script.choice(256) } else { script.choice(20) };
    let mut faces = NewFaces::with_capacity(0, Layout::ITANIUM);
    let mut look = (0, 0);
    for i in 0..count {
        if script.choice(2) == 0 || i == 0 {
            look = (texture(script), special(script));
        }
        let corners = match script.choice(24) {
            0 => script.choice(193),
            1 => script.choice(3),
            _ => 3 + script.choice(3),
        };
        let corners: Vec<_> =
            (0..corners.max(least)).map(|_| script.choice(vertices as u32) as i16).collect();
        faces.push(look.0, look.1, corners.into_iter());
    }
    faces
}

/// A `Shape`.
pub(super) struct Model {
    pub table: Table,
    /// The point of every vertex.
    pub points: Vec<i16>,
    pub point_to_vertex: Vec<i16>,
    pub textures: Vec<Texture>,
    pub areas: Vec<f32>,
    pub faces: NewFaces,
}

impl Model {
    pub fn new(script: &mut Script, least: usize) -> Self {
        let count = 1 + script.choice(24);
        let table = Table::new(script, count);
        let points = (0..count).map(|_| script.choice(count as u32) as i16).collect();
        let point_to_vertex =
            (0..script.choice(30)).map(|_| script.choice(count as u32) as i16).collect();
        let mut textures = Vec::new();
        for _ in 0..script.choice(8) {
            add_texture(&mut textures, texture(script));
        }
        let faces = faces(script, least, count);
        Self { table, points, point_to_vertex, textures, areas: Vec::new(), faces }
    }

    fn recalculate_areas(&mut self) {
        self.areas = vec![f32::NAN; self.textures.len()];
        let (faces, table) = (self.faces.as_faces(), &self.table);
        let (textures, areas) = (&self.textures, &mut self.areas);
        surface::areas_per_texture(faces, &table.positions, &table.uvs, textures, areas, logical);
    }

    fn find_sections(&mut self, with_material: bool, selections: &mut [Selection]) -> Vec<Section> {
        let flags = with_material.then_some(&self.table.flags[..]);
        find_sections(&mut self.faces.as_faces_mut(), flags, selections).sections
    }

    fn dump(&self, out: &mut Dump) {
        dump_vertices(out, &self.table);
        ints(out, "point", self.points.iter().copied());
        ints(out, "vertex", self.point_to_vertex.iter().copied());
        dump_faces(out, self.faces.as_faces());
    }
}

fn add_texture(textures: &mut Vec<Texture>, texture: Texture) -> usize {
    textures.iter().position(|&other| other == texture).unwrap_or_else(|| {
        textures.push(texture);
        textures.len() - 1
    })
}

pub(super) fn dump_vertices(out: &mut Dump, table: &Table) {
    out.int("vertices", table.positions.len() as i64);
    for vertex in (0..table.positions.len()).map(|i| table.get(i)) {
        dump_vector(out, "position", vertex.position);
        dump_vector(out, "normal", vertex.normal);
        computed(out, "uv", &[vertex.uv.u, vertex.uv.v]);
        out.int("flags", vertex.flags);
    }
}

pub(super) fn dump_faces(out: &mut Dump, faces: Faces) {
    out.int("faces", faces.iter().count() as i64);
    for face in faces.iter() {
        out.int("texture", face.texture as i64);
        out.int("special", face.special);
        out.int("corners", face.corners.len() as i64);
        ints(out, "corner", face.corners.iter().copied());
    }
}

pub(super) fn dump_sections(out: &mut Dump, sections: &[Section]) {
    out.int("sections", sections.len() as i64);
    for section in sections {
        out.int("texture", section.look.texture as i64);
        out.int("special", section.look.special);
        out.int("material", section.look.material);
        out.int("start", section.faces.start as i64 * 2);
        out.int("end", section.faces.end as i64 * 2);
        out.int("surface", 0);
    }
}

fn change_flags(model: &mut Model, section: &mut Section, keep: u32, add: u32) {
    surface::change_flags(&mut model.faces.as_faces_mut(), keep, add);
    section.look.special = section.look.special & keep | add;
}

fn look(script: &mut Script, out: &mut Dump) {
    let least = if script.flag() { 3 } else { 0 };
    let mut model = Model::new(script, least);
    if script.flag() {
        // Near the borders of the textures.
        const NEAR: [f32; 8] =
            [0.0, 1.0, 0.5, 0.25, -1.0 / 256.0, -1.0 / 100.0, 257.0 / 256.0, 1.01];
        for uv in &mut model.table.uvs {
            uv.u = NEAR[script.choice(8)];
            uv.v = NEAR[script.choice(8)] * 2.0;
        }
    }
    let colors = surface::average_colors(model.faces.as_faces(), &model.table.positions, color);
    ints(out, "color", colors.map(|color| color.0));
    if model.faces.as_faces().iter().all(|face| face.corners.len() >= 3) {
        let faces = model.faces.as_faces();
        let mut planes = vec![Plane::default(); model.faces.count()];
        surface::update_planes(faces, &model.table.positions, &mut planes, true);
        let offset = vector(script, 10.0);
        for full in [false, true] {
            model.table.positions.iter_mut().for_each(|position| *position += offset);
            surface::update_planes(faces, &model.table.positions, &mut planes, full);
            for plane in &planes {
                dump_vector(out, "plane", plane.normal);
                computed(out, "plane", &[plane.d]);
            }
        }
    }
    model.recalculate_areas();
    model.areas.iter().for_each(|&area| computed(out, "area", &[area]));
    let faces = &mut model.faces.as_faces_mut();
    surface::clamp_textures(faces, &model.textures, &model.table.uvs, logical);
    dump_faces(out, model.faces.as_faces());

    let mut section = Section {
        look: Look { special: special(script), ..Look::default() },
        faces: 0..model.faces.words().len(),
    };
    let mut all = script.bits();
    change_flags(&mut model, &mut section, !0, all);
    out.int("all", all);
    let keep = script.bits();
    change_flags(&mut model, &mut section, keep, 0);
    all &= keep;
    out.int("all", all);
    dump_faces(out, model.faces.as_faces());
    dump_sections(out, std::slice::from_ref(&section));
    let special = script.bits();
    change_flags(&mut model, &mut section, 0, special);
    out.int("all", special);
    dump_faces(out, model.faces.as_faces());
    dump_sections(out, &[section]);
}

fn sort(script: &mut Script, out: &mut Dump) {
    let mut model = Model::new(script, 0);
    let vertices = order::VertexArrays {
        positions: &mut model.table.positions,
        normals: &mut model.table.normals,
        flags: &mut model.table.flags,
        uvs: &mut model.table.uvs,
        points: &mut model.points,
    };
    let mut faces = model.faces.as_faces_mut();
    order::sort_vertices(vertices, &mut model.point_to_vertex, &mut faces);
    model.dump(out);
    order::sort_faces(&mut model.faces.as_faces_mut());
    dump_faces(out, model.faces.as_faces());
}

/// The faces of named selections, and whether they need sections.
fn selections(script: &mut Script, faces: usize) -> Vec<(Vec<i16>, bool)> {
    let count = if faces > 0 { script.choice(4) } else { 0 };
    let mut selections = Vec::new();
    for _ in 0..count {
        let count = if script.choice(4) == 0 { script.choice(40) } else { script.choice(6) };
        // Often one after the other, so that they form runs.
        let in_order = script.flag();
        let mut last = script.choice(faces as u32);
        let mut selection = Vec::new();
        for _ in 0..count {
            last = if in_order { (last + 1) % faces } else { script.choice(faces as u32) };
            selection.push(last as i16);
        }
        selections.push((selection, script.choice(3) > 0));
    }
    selections
}

fn borrow<'a>(selections: &'a mut [(Vec<i16>, bool)]) -> Vec<Selection<'a>> {
    let borrow = |(faces, needs_sections): &'a mut (Vec<i16>, bool)| Selection {
        faces: &mut faces[..],
        needs_sections: *needs_sections,
    };
    selections.iter_mut().map(borrow).collect()
}

/// `AddSection`: what is split off has no material.
fn add_section(
    sections: &mut Vec<Section>,
    faces: Faces,
    section: &Section,
    selections: &[(Vec<i16>, bool)],
) {
    let selections = selections.iter().filter(|(_, needs_sections)| *needs_sections);
    let selections = selections.map(|(faces, _)| &faces[..]);
    for (i, faces) in
        split_section(faces, section.faces.clone(), selections).into_iter().enumerate()
    {
        let material = if i == 0 { section.look.material } else { 0 };
        sections.push(Section { look: Look { material, ..section.look }, faces });
    }
}

fn sections(script: &mut Script, out: &mut Dump) {
    let mut model = Model::new(script, 0);
    let mut selections = selections(script, model.faces.count());
    if script.choice(3) == 0 {
        let mut faces = model.faces.as_faces_mut();
        faces.for_each(|mut face| {
            face.set_texture(0);
            face.set_special(0);
        });
    }
    let mut own_sections = vec![Vec::new(); selections.len()];
    let mut sections = Vec::new();
    let kind = script.choice(3);
    if kind == 0 {
        // `DefineSections` with the first two selections, if there are any, or with none.
        let is_split = script.flag();
        for (_, needs_sections) in selections.iter_mut().take(2).filter(|_| is_split) {
            *needs_sections = true;
        }
        let is_split = is_split && !selections.is_empty();
        let faces = model.faces.as_faces();
        for row in rows(faces) {
            add_section(&mut sections, faces, &row, if is_split { &selections } else { &[] });
        }
    } else if kind == 1 {
        let faces = model.faces.as_faces();
        let mut offsets: Vec<_> = faces.iter().map(|face| face.at.start).collect();
        offsets.push(faces.len());
        for _ in 0..script.choice(4) {
            let (texture, special) = (texture(script), special(script));
            let look = Look { texture, special, material: script.choice(3) as i32 };
            let [a, b] = std::array::from_fn(|_| script.choice(offsets.len() as u32));
            let section = Section { look, faces: offsets[a.min(b)]..offsets[a.max(b)] };
            add_section(&mut sections, faces, &section, &selections);
        }
    } else {
        let force_material = script.flag();
        sections = model.find_sections(!force_material, &mut borrow(&mut selections));
        dump_faces(out, model.faces.as_faces());
        // `RescanSections` stays in C++. Every section is in a selection as a whole or not at all.
        let starts: Vec<_> = model.faces.as_faces().iter().map(|face| face.at.start).collect();
        for ((selection, needs_sections), own) in selections.iter().zip(&mut own_sections) {
            let is_inside = |section: &&(i32, &Section)| {
                let first = starts.binary_search(&section.1.faces.start).unwrap_or_default();
                selection.contains(&(first as i16))
            };
            if *needs_sections {
                own.extend((0..).zip(&sections).filter(|s| is_inside(&s)).map(|(i, _)| i));
            }
        }
    }
    dump_sections(out, &sections);
    for ((faces, _), sections) in selections.iter().zip(own_sections) {
        out.int("selection", faces.len() as i64);
        ints(out, "face", faces.iter().copied());
        ints(out, "section", sections);
    }
}

fn merge(script: &mut Script, out: &mut Dump) {
    let mut model = Model::new(script, 0);
    let mut other = Model::new(script, 0);
    let mut selections = selections(script, model.faces.count());
    let mut sections = model.find_sections(true, &mut borrow(&mut selections));
    let added = other.find_sections(true, &mut []);
    model.recalculate_areas();
    other.recalculate_areas();
    let special = special(script);
    surface::change_flags(&mut other.faces.as_faces_mut(), 0, special);
    let without_points = script.choice(3) == 0;
    if without_points {
        model.points.clear();
    }
    let to_own = if script.flag() {
        let (own, other) = (&model.table, &mut other.table);
        let all = script.choice(3) == 0;
        let step = if all { 1 } else { 2 };
        for i in (0..own.positions.len().min(other.positions.len())).step_by(step) {
            let mut offset = |unit| {
                let x = if all { 0.0 } else { script.choice(8) as f32 * unit };
                Vector3::new(x, 0.0, 0.0)
            };
            other.positions[i] = own.positions[i] + offset(1e-3);
            other.normals[i] = own.normals[i] + offset(1e-2);
            other.uvs[i] = own.uvs[i];
            other.flags[i] = own.flags[i];
        }
        Matrix4::IDENTITY
    } else {
        transform(script, 50.0)
    };

    let merged = merge::merge_vertices(model.table.view(), other.table.view(), &to_own);
    merged.new.iter().for_each(|&vertex| model.table.push(vertex));
    for &number in &merged.numbers {
        let place = number as usize;
        model.points.resize(model.points.len().max(place + 1), -1);
        model.points[place] = -1;
    }
    merge::renumber(&mut other.faces.as_faces_mut(), &merged.numbers);
    let offset = model.faces.words().len();
    for section in added {
        for face in other.faces.as_faces().range(section.faces.clone()) {
            model.faces.push(face.texture, face.special, face.corners.iter().copied());
        }
        let faces = section.faces.start + offset..section.faces.end + offset;
        let section = Section { look: Look { special, ..section.look }, faces };
        add_section(&mut sections, model.faces.as_faces(), &section, &selections);
    }
    for (&texture, &area) in other.textures.iter().zip(&other.areas) {
        let index = add_texture(&mut model.textures, texture);
        match model.areas.get_mut(index) {
            Some(own) => *own = if *own < area { area } else { *own },
            None => model.areas.push(area),
        }
    }
    out.int("all", special);
    if without_points {
        out.int("points", model.points.len() as i64);
        model.points.clear();
    }
    model.dump(out);
    dump_sections(out, &sections);
    for (&texture, &area) in model.textures.iter().zip(&model.areas) {
        out.int("texture", texture as i64);
        computed(out, "area", &[area]);
    }
}

fn phases(script: &mut Script, out: &mut Dump) {
    let count = 1 + script.choice(4);
    let mut points = Table::new(script, count).positions;
    let (mut times, mut all) = (Vec::new(), Vec::<Vec<Vector3>>::new());
    for _ in 0..script.choice(8) {
        let exact = script.float(-0.5, 1.5);
        let time = if script.flag() { exact } else { (script.choice(9) as f32 - 2.0) * 0.25 };
        let phase = (0..count).map(|_| vector(script, 10.0)).collect();
        let place = phases::insert_at(&times, time);
        times.insert(place, time);
        all.insert(place, phase);
    }
    for (time, phase) in times.iter().zip(&all) {
        computed(out, "time", &[*time]);
        dump_vector(out, "first", phase[0]);
    }
    for _ in 0..6 {
        let [exact, base] = script.floats(-0.5, 1.5);
        let time = if script.flag() { exact } else { script.choice(5) as f32 * 0.25 };
        let base = [-1.0, 0.0, base][script.choice(3)];
        if all.len() > 1 {
            let mix = phases::mix(&times, time, base);
            phases::show(&mut points, &all[mix.from], &all[mix.to], mix.t);
        }
        points.iter().for_each(|&point| dump_vector(out, "position", point));
    }
}
