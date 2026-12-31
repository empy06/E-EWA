use std::path::Path;

use poseidon_core::math::{Plane, Vector3};
use poseidon_render::color::PackedColor;
use poseidon_render::mesh::*;

use super::math::{dump_vector, position, transform, vector};
use super::scene::{camera, Landscape};
use super::{computed, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const MESH: Op = Op { name: "render_mesh", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(32, 40, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

fn step(script: &mut Script, out: &mut Dump) {
    match script.choice(7) {
        0 => vertices(script, out),
        1 => polygon(script, out),
        2 | 3 => clip(script, out),
        4 => split_screen(script, out),
        5 => split_shape(script, out),
        _ => edges(script, out),
    }
}

/// A `VertexTable`.
#[derive(Clone, Default)]
pub(super) struct Table {
    pub positions: Vec<Vector3>,
    pub normals: Vec<Vector3>,
    pub flags: Vec<u32>,
    pub uvs: Vec<Uv>,
}

impl Table {
    pub fn new(script: &mut Script, count: usize) -> Self {
        let mut table = Self::default();
        for i in 0..count {
            // Some are almost like another one.
            let like = script.choice(4) == 0 && i > 0;
            let like = like.then(|| table.get(script.choice(i as u32)));
            let (position, normal) = (position(script), vector(script, 1.0));
            let [u, v] = script.floats(-2.0, 2.0);
            let flags = script.bits();
            table.push(match like {
                Some(like) => Vertex {
                    position: like.position + position * 1e-4,
                    normal: like.normal + normal * 1e-2,
                    uv: Uv { u: like.uv.u + u * 1e-3, v: like.uv.v },
                    flags: if script.flag() { like.flags } else { flags },
                },
                None => Vertex { position, normal, uv: Uv { u, v }, flags },
            });
        }
        table
    }

    pub fn get(&self, i: usize) -> Vertex {
        Vertex {
            position: self.positions[i],
            normal: self.normals[i],
            flags: self.flags[i],
            uv: self.uvs[i],
        }
    }

    pub fn push(&mut self, vertex: Vertex) {
        self.positions.push(vertex.position);
        self.normals.push(vertex.normal);
        self.flags.push(vertex.flags);
        self.uvs.push(vertex.uv);
    }

    pub fn view(&self) -> Vertices<'_> {
        Vertices {
            positions: &self.positions,
            normals: &self.normals,
            flags: &self.flags,
            uvs: &self.uvs,
        }
    }

    pub fn add(&mut self, vertex: Vertex, points: Option<&[i16]>, point: i32) -> usize {
        self.view().find(&vertex, points, point, 0.005, 0.05).unwrap_or_else(|| {
            self.push(vertex);
            self.positions.len() - 1
        })
    }
}

fn corners(script: &mut Script, least: usize, count: usize) -> Vec<i16> {
    let n = least + script.choice(8);
    (0..n).map(|_| script.choice(count as u32) as i16).collect()
}

fn dump_corners(out: &mut Dump, key: &str, corners: impl ExactSizeIterator<Item = i64>) {
    out.int(key, corners.len() as i64);
    corners.for_each(|corner| out.int(key, corner));
}

fn vertices(script: &mut Script, out: &mut Dump) {
    let count = script.choice(12);
    let mut table = Table::new(script, count);
    let (any, all) = hints(&table.flags);
    out.int("any", any);
    out.int("all", all);
    let [min, max] = min_max(&table.positions);
    let middle = center([min, max]);
    dump_vector(out, "min", min);
    dump_vector(out, "max", max);
    dump_vector(out, "center", middle);
    computed(out, "radius", &[radius(&table.positions, middle)]);
    let before = position(script);
    dump_vector(out, "center", middle);
    computed(out, "radius", &[radius(&table.positions, before)]);
    dump_vector(out, "min", min);

    let points: Vec<_> = (0..count).map(|_| script.choice(3) as i16).collect();
    let like = (count > 0).then(|| table.get(script.choice(count as u32)));
    let mut position = vector(script, 10.0) * 1e-3;
    let mut normal = vector(script, 5.0) * 1e-2;
    let [mut u, mut v] = std::array::from_fn(|_| script.float(-10.0, 10.0) * 1e-3);
    let mut flags = 0;
    if let Some(like) = like {
        position += like.position;
        normal += like.normal;
        u += like.uv.u;
        v += like.uv.v;
        flags = like.flags;
    }
    let vertex = Vertex { position, normal, flags, uv: Uv { u, v } };
    let points = script.flag().then_some(&points[..]);
    let point = script.choice(3) as i32;
    let candidates: Vec<_> = match count {
        0 => Vec::new(),
        _ => (0..script.choice(5)).map(|_| script.choice(count as u32) as i32).collect(),
    };
    let candidate = table.view().find_candidate(&candidates, vertex.uv, flags);
    out.int("candidate", candidate.unwrap_or(count as i32));
    out.int("reused", candidate.is_some());
    out.int("found", table.add(vertex, points, point) as i64);
    out.int("size", table.positions.len() as i64);
}

fn polygon(script: &mut Script, out: &mut Dump) {
    let count = 3 + script.choice(6);
    let table = Table::new(script, count);
    let corners = corners(script, 1, count);
    let polygon = Polygon { corners: &corners, points: &table.positions };
    if let [a, b, c, ..] = corners[..] {
        dump_vector(out, "normal", polygon.normal());
        let plane = polygon.plane();
        dump_vector(out, "plane", plane.normal);
        computed(out, "plane", &[plane.d]);
        computed(out, "plane", &[polygon.plane_distance(vector(script, 1.0))]);
        let points = [a, b, c].map(|corner| table.positions[corner as usize]);
        out.int("back", is_back_face(points));
    }
    let uvs: Vec<_> = corners.iter().map(|&corner| table.uvs[corner as usize]).collect();
    computed(out, "area", &[polygon.area()]);
    computed(out, "area", &[polygon.area_from_top()]);
    computed(out, "area", &[polygon.double_area()]);
    computed(out, "uv area", &[double_uv_area(&uvs)]);
    out.int("material", material(corners.iter().map(|&corner| table.flags[corner as usize])));
    let normal = vector(script, 1.0);
    for _ in 0..4 {
        let position = position(script);
        out.int("inside", polygon.is_inside_from_top(position));
        let height = polygon.height_at(normal, position);
        out.int("inside", height.is_some());
        let Height { y, dx, dz } = height.unwrap_or_default();
        computed(out, "height", &[y, dx, dz]);
        computed(out, "distance", &[polygon.distance2_from_top(position)]);
    }
    let frames = 1 + script.choice(5) as i32;
    // What is further outside than a round has no picture.
    let phase = Some(script.float(-1.0, 2.0)).filter(|&phase| phase > -0.9 && phase < 1.9);
    let frame = animation_frame(phase.unwrap_or(0.0), frames);
    out.int("frame", frame.unwrap_or(-1));
}

/// A `TLVertexTable`.
#[derive(Default)]
pub(super) struct Screen {
    pub points: Vec<Vector3>,
    pub vertices: Vec<ScreenVertex>,
    pub flags: Vec<u32>,
}

impl Screen {
    pub fn new(script: &mut Script, camera: &Frustum, count: usize) -> Self {
        let mut screen = Self::default();
        for _ in 0..count {
            let [x, y] = script.floats(-80.0, 80.0);
            let point = Vector3::new(x, y, script.float(-10.0, 120.0));
            screen.points.push(point);
            screen.flags.push(camera.outside(point) | script.bits() & flags::HINTS);
            let [color, specular] = std::array::from_fn(|_| PackedColor(script.bits()));
            let [a, b, c, d] = script.floats(-2.0, 2.0);
            let (t0, t1) = (Uv { u: a, v: b }, Uv { u: c, v: d });
            screen.vertices.push(ScreenVertex { color, specular, t0, t1, ..Default::default() });
        }
        screen
    }

    fn cutter(&self) -> Cutter<'_> {
        Cutter::new(mesh_table(self))
    }

    fn corners(&self, corners: &[i16]) -> Vec<Corner> {
        let corner =
            |&index: &i16| Corner { index: index.into(), flags: self.flags[index as usize] };
        corners.iter().map(corner).collect()
    }

    pub fn append(&mut self, new: Vec<NewVertex>) {
        for NewVertex { point, flags, color, specular, t0, t1 } in new {
            self.points.push(point);
            self.flags.push(flags);
            self.vertices.push(ScreenVertex { color, specular, t0, t1, ..Default::default() });
        }
    }

    pub fn dump(&self, out: &mut Dump) {
        out.int("vertices", self.points.len() as i64);
        for ((&point, vertex), &flags) in self.points.iter().zip(&self.vertices).zip(&self.flags) {
            dump_vector(out, "point", point);
            out.int("flags", flags);
            out.int("color", vertex.color.0);
            out.int("color", vertex.specular.0);
            computed(out, "uv", &[vertex.t0.u, vertex.t0.v, vertex.t1.u, vertex.t1.v]);
        }
    }
}

fn mesh_table(screen: &Screen) -> poseidon_render::mesh::Table<'_> {
    poseidon_render::mesh::Table { points: &screen.points, vertices: &screen.vertices }
}

fn dump_polygon(out: &mut Dump, key: &str, corners: &[Corner]) {
    dump_corners(out, key, corners.iter().map(|corner| corner.index.into()));
}

fn clip(script: &mut Script, out: &mut Dump) {
    let camera = camera(script);
    let count = 3 + script.choice(5);
    let mut screen = Screen::new(script, &camera, count);
    for _ in 0..2 {
        let corners = screen.corners(&corners(script, 1, count));
        let planes = if script.choice(4) == 0 { script.choice(128) as u32 } else { 0x7f };
        let by_flags = script.flag();
        let mut cutter = screen.cutter();
        let clipped = match by_flags {
            true if planes == 0 => None,
            true => cutter.clip(&corners, &camera, planes),
            false => Some(cutter.check_clip(&corners, &camera, planes)),
        };
        let new = cutter.into_new();
        screen.append(new);
        if let Some(clipped) = &clipped {
            if by_flags || clipped.len() >= 3 {
                clipped
                    .iter()
                    .for_each(|corner| screen.flags[corner.index as usize] &= !flags::VIEW);
            }
        }
        dump_polygon(out, "corner", clipped.as_deref().unwrap_or(&corners));
    }
    screen.dump(out);
}

fn split_screen(script: &mut Script, out: &mut Dump) {
    let camera = camera(script);
    let count = 3 + script.choice(5);
    let mut screen = Screen::new(script, &camera, count);
    let corners = screen.corners(&corners(script, 1, count));
    let plane = Plane { normal: vector(script, 1.0), d: script.float(-20.0, 20.0) };
    let mut cutter = screen.cutter();
    let [inside, outside] = cutter.split(&corners, &plane);
    let new = cutter.into_new();
    screen.append(new);
    dump_polygon(out, "inside", &inside);
    dump_polygon(out, "outside", &outside);
    let (to_world, to_view) = (transform(script, 50.0), transform(script, 50.0));
    let landscape = Landscape::new(script);
    let y = script.float(-5.0, 5.0);
    let surface = |x, z| landscape.surface(x, z);
    fit_to_landscape(&inside, &mut screen.points, &to_world, &to_view, y, surface);
    screen.dump(out);
}

fn split_shape(script: &mut Script, out: &mut Dump) {
    let count = 3 + script.choice(5);
    let mut table = Table::new(script, count);
    let corners = corners(script, 1, count);
    let parts = if script.flag() {
        let to_world = transform(script, 20.0);
        let plane = Plane { normal: vector(script, 1.0), d: script.float(-20.0, 20.0) };
        split(&corners, table.view(), &to_world, &plane)
    } else {
        split_uv(&corners, table.view(), script.floats(-1.0, 1.0))
    };
    let add = |&Cut { position, normal, flags, uv, .. }: &Cut| {
        table.add(Vertex { position, normal, flags, uv }, None, -1) as i64
    };
    let cuts: Vec<_> = parts.cuts.iter().map(add).collect();
    let resolve = |&corner: &i16| match usize::try_from(-1 - i32::from(corner)) {
        Ok(cut) => cuts[cut],
        Err(_) => corner.into(),
    };
    dump_corners(out, "inside", parts.inside.iter().map(resolve));
    dump_corners(out, "outside", parts.outside.iter().map(resolve));
    for vertex in (count..table.positions.len()).map(|i| table.get(i)) {
        dump_vector(out, "position", vertex.position);
        dump_vector(out, "normal", vertex.normal);
        computed(out, "uv", &[vertex.uv.u, vertex.uv.v]);
        out.int("flags", vertex.flags);
    }
}

fn edges(script: &mut Script, out: &mut Dump) {
    let points = 3 + script.choice(8);
    let to_point: Vec<_> = (0..points).map(|_| script.choice(points as u32) as i16).collect();
    let (mut ends, mut numbers) = (Vec::new(), Vec::new());
    let faces = script.choice(40);
    for _ in 0..faces {
        for _ in 0..3 + script.choice(2) {
            numbers.push(to_point[script.choice(points as u32)]);
        }
        ends.push(numbers.len() as i32);
    }
    let Neighbours { faces: across, too_complex } =
        neighbours(Faces { ends: &ends, numbers: &numbers }, points);
    out.int("error", too_complex > 0 || across.iter().any(|&face| face < 0));
    out.int("faces", ends.len() as i64);
    let of_face = |face: usize| {
        let start = face.checked_sub(1).map_or(0, |before| ends[before] as usize);
        &across[start..ends[face] as usize]
    };
    let dump = |out: &mut Dump, key, faces: &[i16]| {
        dump_corners(out, key, faces.iter().map(|&face| face.into()));
    };
    (0..faces).for_each(|face| dump(out, "edges", of_face(face)));
    let component: Vec<_> = (0..faces as i16).filter(|_| script.flag()).collect();
    let part: Vec<_> = component.iter().flat_map(|&face| of_face(face as usize)).copied().collect();
    let part = component_neighbours(&part, &component);
    out.int("error", part.iter().any(|&face| face < 0));
    let mut rest = &part[..];
    for &face in &component {
        let (now, after) = rest.split_at(of_face(face as usize).len());
        dump(out, "part", now);
        rest = after;
    }
}
