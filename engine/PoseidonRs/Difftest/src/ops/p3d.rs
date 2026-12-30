//! The seeds are mostly generated: the only ODOL fixture is tiny, and the MLOD ones reach few
//! branches of the loader.

use std::path::Path;

use poseidon_core::{lzss, reader, OutStream};
use poseidon_formats::p3d::{mlod, odol, BoundingBox, Mesh, Model, SourceFormat, SpecialLods};

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const MLOD: Op =
    Op { name: "p3d_mlod", extension: "p3d", seeds: mlod_seeds, prepare: no_setup, run: run_mlod };

pub const ODOL: Op =
    Op { name: "p3d_odol", extension: "p3d", seeds: odol_seeds, prepare: no_setup, run: run_odol };

/// See `Records` in `oracle/ops/p3d.cpp`.
fn records<T>(out: &mut Dump, key: &str, items: &[T], bytes: impl Fn(&T) -> Vec<u8>) {
    out.int(key, items.len() as i64);
    if items.len() <= 32 {
        for item in items {
            out.text(key, &bytes(item));
        }
        return;
    }
    for chunk in items.chunks(32) {
        out.blob(key, &chunk.iter().flat_map(&bytes).collect::<Vec<u8>>());
    }
}

fn floats(out: &mut Dump, key: &str, items: &[f32]) {
    records(out, key, items, |v| v.to_le_bytes().into());
}

fn vectors<const N: usize>(out: &mut Dump, key: &str, items: &[[f32; N]]) {
    records(out, key, items, |v| le_f32(v));
}

fn u8s(out: &mut Dump, key: &str, items: &[u8]) {
    records(out, key, items, |&v| vec![v]);
}

fn u16s(out: &mut Dump, key: &str, items: &[u16]) {
    records(out, key, items, |v| v.to_le_bytes().into());
}

fn u32s(out: &mut Dump, key: &str, items: &[u32]) {
    records(out, key, items, |v| v.to_le_bytes().into());
}

fn le_f32(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn le_u32(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn dump_box(out: &mut Dump, bounds: &BoundingBox) {
    out.floats("box min", &bounds.min);
    out.floats("box max", &bounds.max);
}

fn dump_mesh(out: &mut Dump, mesh: &Mesh) {
    records(out, "vertex", &mesh.vertices, |v| {
        [le_f32(&v.position), le_f32(&v.normal), le_f32(&v.uv), le_u32(&[v.flags])].concat()
    });
    records(out, "triangle", &mesh.triangles, |t| {
        [le_u32(&t.indices), le_u32(&[t.material, t.flags, t.original_index])].concat()
    });
    records(out, "quad", &mesh.quads, |q| {
        [le_u32(&q.indices), le_u32(&[q.material, q.flags, q.original_index])].concat()
    });
    out.int("materials", mesh.materials.len() as i64);
    for material in &mesh.materials {
        out.text("material", &material.name);
        out.text("texture", &material.texture_path);
    }
    out.int("selections", mesh.selections.len() as i64);
    for selection in &mesh.selections {
        out.text("selection", &selection.name);
        u32s(out, "vertices", &selection.vertex_indices);
        u8s(out, "weights", &selection.vertex_weights);
        u32s(out, "triangles", &selection.triangle_indices);
        u32s(out, "offsets", &selection.face_selection_offsets);
        u32s(out, "sections", &selection.section_indices);
        out.int("needs sections", selection.needs_sections);
    }
    out.int("properties", mesh.properties.len() as i64);
    for property in &mesh.properties {
        out.text("property", &property.name);
        out.text("value", &property.value);
    }
    out.int("proxies", mesh.proxies.len() as i64);
    for proxy in &mesh.proxies {
        out.text("proxy", &proxy.name);
        out.floats("transform", &proxy.transform.concat());
        out.int("selection", proxy.selection_index);
        out.int("id", proxy.id);
    }
    records(out, "section", &mesh.sections, |s| {
        // In the order of the C++ struct.
        let fields = [s.material, s.start_triangle, s.triangle_count, s.hints];
        [le_u32(&fields), s.special_material.to_le_bytes().into()].concat()
    });
    u16s(out, "mlod edge", &mesh.mlod_edges);
    u16s(out, "vertex edge", &mesh.vertex_edges);
    out.int("frames", mesh.frames.len() as i64);
    for frame in &mesh.frames {
        out.float("time", frame.time);
        vectors(out, "position", &frame.positions);
    }
    dump_box(out, &mesh.bounding_box);
    out.floats("sphere center", &mesh.bounding_sphere.center);
    out.float("sphere radius", mesh.bounding_sphere.radius);
    out.floats("center", &mesh.center);
    out.float("radius", mesh.radius);
    out.int("or hints", mesh.or_hints);
    out.int("and hints", mesh.and_hints);
    out.int("special", mesh.special);
    out.int("icon color", mesh.icon_color);
    out.int("selected color", mesh.selected_color);
}

fn dump_model(out: &mut Dump, model: &Model) {
    out.int("MODEL", model.lods.len() as i64);
    out.text(
        "format",
        match model.source_format {
            SourceFormat::Mlod => b"MLOD",
            SourceFormat::Odol => b"ODOL",
        },
    );
    out.int("version", model.source_version);
    for lod in &model.lods {
        out.float("LOD", lod.resolution);
        dump_mesh(out, &lod.mesh);
    }
    dump_box(out, &model.bounding_box);
    out.floats("sphere center", &model.bounding_sphere.center);
    out.float("sphere radius", model.bounding_sphere.radius);
    out.float("geometry radius", model.geometry_radius);
    out.floats("bounding center", &model.bounding_center);
    out.floats("geometry center", &model.geometry_center);
    out.floats("aiming center", &model.aiming_center);
    out.floats("mass", &[model.mass, model.inv_mass, model.armor, model.inv_armor]);
    out.floats("center of mass", &model.center_of_mass);
    out.floats("inertia", &model.inv_inertia);
    floats(out, "mass array", &model.mass_array);
    out.int("and hints", model.and_hints);
    out.int("or hints", model.or_hints);
    out.int("can occlude", model.can_occlude);
    out.int("can be occluded", model.can_be_occluded);
    out.int("allow animation", model.allow_animation);
    out.int("lock auto center", model.lock_auto_center);
    out.int("auto center", model.auto_center);
    out.int("map type", model.map_type);
    let SpecialLods {
        memory,
        geometry,
        geometry_fire,
        geometry_view,
        geometry_view_pilot,
        geometry_view_gunner,
        geometry_view_commander,
        geometry_view_cargo,
        land_contact,
        roadway,
        paths,
        hitpoints,
    } = model.special_lods;
    let lods = [
        memory,
        geometry,
        geometry_fire,
        geometry_view,
        geometry_view_pilot,
        geometry_view_gunner,
        geometry_view_commander,
        geometry_view_cargo,
        land_contact,
        roadway,
        paths,
        hitpoints,
    ];
    out.text("special lods", &lods.map(|lod| lod as u8));
    out.int("color", model.color);
    out.int("color top", model.color_top);
    out.float("view density", model.view_density);
    out.float("special", model.special);
    out.int("remarks", model.remarks);
}

fn load_and_compile(out: &mut Dump, model: &Model) {
    dump_model(out, model);
    for source_format in [SourceFormat::Mlod, SourceFormat::Odol] {
        let mut model = Model { source_format, ..model.clone() };
        out.int("compiled before", model.is_compiled());
        for _ in 0..2 {
            out.int("COMPILE", model.compile());
            out.int("compiled", model.is_compiled());
            dump_model(out, &model);
        }
    }
}

fn run_mlod(_: &Path, data: &[u8], out: &mut Dump) {
    let Ok(file) = mlod::File::parse(data) else { return out.exception() };
    out.int("major", file.version_major);
    out.int("minor", file.version_minor);
    out.int("padding", file.padding);
    out.int("lods", file.lods.len() as i64);
    for lod in &file.lods {
        dump_mlod(out, lod);
    }
    let Ok(model) = mlod::load(data) else { return out.exception() };
    load_and_compile(out, &model);
}

fn dump_mlod(out: &mut Dump, lod: &mlod::Lod) {
    out.int("SP3X", lod.head_size);
    out.int("version", lod.version);
    out.int("flags", lod.flags);
    records(out, "point", &lod.points, |p| {
        [le_f32(&p.position), p.flags.to_le_bytes().into()].concat()
    });
    vectors(out, "normal", &lod.normals);
    out.int("faces", lod.faces.len() as i64);
    for face in &lod.faces {
        out.text("texture", &face.texture);
        out.int("n", face.corner_count);
        records(out, "corner", &face.corners, |c| {
            [le_u32(&[c.point as u32, c.normal as u32]), le_f32(&c.uv)].concat()
        });
        out.int("flags", face.flags);
    }
    out.int("selections", lod.selections.len() as i64);
    for selection in &lod.selections {
        out.text("selection", &selection.name);
        u8s(out, "weights", &selection.point_weights);
        records(out, "faces", &selection.faces, |&f| vec![f.into()]);
    }
    out.int("properties", lod.properties.len() as i64);
    for property in &lod.properties {
        out.text("property", &property.name);
        out.text("value", &property.value);
    }
    out.int("phases", lod.animation_phases.len() as i64);
    for phase in &lod.animation_phases {
        out.float("time", phase.time);
        vectors(out, "position", &phase.positions);
    }
    out.int("has animations", !lod.animation_phases.is_empty());
    out.int("has mass", lod.mass.is_some());
    floats(out, "mass", lod.mass.as_deref().unwrap_or_default());
    out.int("has material", lod.material_index.is_some());
    if let Some(material) = lod.material_index {
        records(out, "material", &[material], |m| le_u32(&m.map(|v| v as u32)));
    }
    out.float("resolution", lod.resolution);
}

fn run_odol(_: &Path, data: &[u8], out: &mut Dump) {
    let Ok(file) = odol::File::parse(data) else { return out.exception() };
    out.int("version", file.version);
    out.int("lods", file.lods.len() as i64);
    for lod in &file.lods {
        dump_odol(out, lod);
    }
    floats(out, "resolutions", &file.resolutions);
    out.int("special", file.special);
    let Ok(model) = odol::load(data) else { return out.exception() };
    load_and_compile(out, &model);
}

fn dump_odol(out: &mut Dump, lod: &odol::Lod) {
    u32s(out, "clip flags", &lod.clip_flags);
    vectors(out, "uv", &lod.uvs);
    vectors(out, "point", &lod.points);
    vectors(out, "normal", &lod.normals);
    out.int("or hints", lod.or_hints);
    out.int("and hints", lod.and_hints);
    dump_box(out, &lod.bounding_box);
    out.floats("center", &lod.center);
    out.float("radius", lod.radius);
    out.int("textures", lod.textures.len() as i64);
    for path in &lod.textures {
        out.text("texture", path);
    }
    u16s(out, "mlod edge", &lod.mlod_edges);
    u16s(out, "vertex edge", &lod.vertex_edges);
    out.int("faces", lod.faces.len() as i64);
    out.int("offset to sections", lod.offset_to_sections);
    for face in &lod.faces {
        out.int("flags", face.flags);
        out.int("texture", face.texture);
        out.int("n", face.vertices.len() as i64);
        u16s(out, "index", &face.vertices);
    }
    out.int("sections", lod.sections.len() as i64);
    for section in &lod.sections {
        out.int("begin", section.begin);
        out.int("end", section.end);
        out.int("material", section.material);
        out.int("texture", section.texture);
        out.int("special", section.special);
    }
    out.int("selections", lod.selections.len() as i64);
    for selection in &lod.selections {
        out.text("selection", &selection.name);
        u16s(out, "faces", &selection.faces);
        u8s(out, "face weights", &selection.face_weights);
        u32s(out, "face offsets", &selection.face_offsets);
        out.int("needs sections", selection.needs_sections);
        u32s(out, "sections", &selection.sections);
        u16s(out, "vertices", &selection.vertices);
        u8s(out, "vertex weights", &selection.vertex_weights);
    }
    out.int("properties", lod.properties.len() as i64);
    for property in &lod.properties {
        out.text("property", &property.name);
        out.text("value", &property.value);
    }
    out.int("frames", lod.frames.len() as i64);
    for frame in &lod.frames {
        out.float("time", frame.time);
        vectors(out, "position", &frame.positions);
    }
    out.int("color top", lod.color_top);
    out.int("color", lod.color);
    out.int("special", lod.special);
    out.int("proxies", lod.proxies.len() as i64);
    for proxy in &lod.proxies {
        out.text("proxy", &proxy.name);
        out.floats("transform", &proxy.transform.concat());
        out.int("id", proxy.sequence_id);
        out.int("selection", proxy.selection_index);
    }
}

/// Fixtures with this signature, without duplicates, and `generated` models.
fn seeds(signature: &[u8], generate: fn(&mut Rng) -> Vec<u8>) -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = fixtures("mlod", &["p3d"])?;
    seeds.extend(fixtures("p3d", &["p3d"])?);
    seeds.retain(|file| file.starts_with(signature));
    seeds.sort();
    seeds.dedup();
    seeds.extend((0..32).map(|i| generate(&mut Rng::new(1000 + 2 * i))));
    Ok(seeds)
}

fn mlod_seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    seeds(b"MLOD", random_mlod)
}

fn odol_seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    seeds(b"ODOL", random_odol)
}

fn pick<T: Copy>(rng: &mut Rng, choices: &[T]) -> T {
    choices[rng.below(choices.len())]
}

fn one_in(rng: &mut Rng, n: usize) -> bool {
    rng.below(n) == 0
}

/// Mostly from a coarse grid with offsets around the 0.005 merge distance, so that equal and
/// nearly equal vectors are common.
fn coordinate(rng: &mut Rng) -> f32 {
    if one_in(rng, 60) {
        let nan = f32::from_bits(0x7fc0_1234);
        return pick(rng, &[nan, -nan, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, 1e-40, -0.0]);
    }
    let offset = pick(rng, &[0.0, 0.0, 0.0, 0.002, 0.003, 0.0049, 0.005, 0.0051, 0.05]);
    pick(rng, &[-1.5, 0.0, 0.1, 1.0, 2.75]) + offset
}

fn vector(rng: &mut Rng) -> [f32; 3] {
    std::array::from_fn(|_| coordinate(rng))
}

/// A list length: usually small, sometimes past the compression threshold for any type.
fn length(rng: &mut Rng) -> usize {
    match rng.below(12) {
        0 | 1 => 0,
        2 => 120 + rng.below(200),
        3 => 1000 + rng.below(100),
        _ => 1 + rng.below(12),
    }
}

/// An index that is usually below `len`.
fn index(rng: &mut Rng, len: usize) -> i32 {
    match rng.below(25) {
        0 => pick(rng, &[-1, i32::MIN, i32::MAX, 70_000]),
        1 => len as i32,
        _ => rng.below(len) as i32,
    }
}

/// NUL-terminated if it is shorter than the field, with rubbish after that.
fn text_field(out: &mut OutStream, text: &[u8], width: usize) {
    let mut field = text.to_vec();
    field.push(0);
    field.resize(width.max(field.len()), b'~');
    out.write(&field[..width]);
}

const SELECTIONS: [&[u8]; 8] = [
    b"proxy:cargo.01",
    b"proxy:cargo.02",
    b"proxy",
    b"Proxy:x",
    b"body",
    b"",
    b"a name of exactly sixty-four bytes, so there is no terminator...",
    b"\xe8erven\xfd",
];
const PROPERTIES: [(&[u8], &[u8]); 5] = [
    (b"autocenter", b"0"),
    (b"autocenter", b"1"),
    (b"Autocenter", b"0"),
    (b"lodnoshadow", b"1"),
    (&[b'p'; 64], &[b'v'; 64]),
];

fn random_mlod(rng: &mut Rng) -> Vec<u8> {
    let mut out = OutStream::new();
    let lods = 1 + rng.below(3) as u32;
    out.write(b"MLOD");
    out.write(&[pick(rng, &[1, 1, 10]), pick(rng, &[0, 1, 255]), 3, 4]);
    out.write(&lods.to_le_bytes());
    for _ in 0..lods {
        random_mlod_lod(&mut out, rng);
    }
    out.into_bytes()
}

fn random_mlod_lod(out: &mut OutStream, rng: &mut Rng) {
    let int = |out: &mut OutStream, value: i32| out.write(&value.to_le_bytes());
    let points = length(rng).min(300);
    let normals = length(rng).min(100);
    let faces = if one_in(rng, 5) { 0 } else { length(rng).min(150) };
    let extra_header = pick(rng, &[0, 0, -28, 9]);
    out.write(b"SP3X");
    for value in [28 + extra_header, 7, points as i32, normals as i32, faces as i32, -8] {
        int(out, value);
    }
    out.write(&vec![9; extra_header.max(0) as usize]);

    for _ in 0..points {
        out.write(&le_f32(&vector(rng)));
        // No flags, one or several of the `POINT_*` flags, sometimes one that does not exist.
        let mut flags = if one_in(rng, 40) { 0x400 } else { 0 };
        for _ in 0..pick(rng, &[0, 0, 0, 1, 3]) {
            flags |= 0x0fff_33ff & (1 << rng.below(28));
        }
        int(out, flags);
    }
    let mut normal = vector(rng);
    for _ in 0..normals {
        // Often near the previous one: vertices merge up to a distance of 0.05.
        if one_in(rng, 3) {
            normal = vector(rng);
        } else {
            normal[rng.below(3)] += pick(rng, &[0.0, 0.0499, 0.05, 0.0501]);
        }
        out.write(&le_f32(&normal));
    }
    for _ in 0..faces {
        let texture: &[u8] = pick(
            rng,
            &[
                b"",
                b"data\\a.paa",
                b"data\\b.paa",
                b"#default#",
                b"exactly 32 bytes, no terminator!",
            ],
        );
        text_field(out, texture, 32);
        int(out, pick(rng, &[3, 3, 3, 3, 4, 4, 4, 4, 0, 5, -1]));
        // Few different corners, so that vertices are shared.
        for _ in 0..4 {
            int(out, index(rng, points.min(6)));
            int(out, index(rng, normals.min(4)));
            out.write(&le_f32(&[coordinate(rng), pick(rng, &[0.5, 0.504, 0.506, f32::NAN])]));
        }
        int(out, rng.next() as i32);
    }

    out.write(b"TAGG");
    for _ in 0..rng.below(9) {
        random_tag(out, rng, points, faces);
    }
    text_field(out, b"#EndOfFile#", 64);
    int(out, pick(rng, &[0, 12, -1]));
    out.write(&pick(rng, &[0.75f32, 1e15, f32::NAN]).to_le_bytes());
}

fn random_tag(out: &mut OutStream, rng: &mut Rng, points: usize, faces: usize) {
    let tag = |out: &mut OutStream, name: &[u8], size: usize| {
        text_field(out, name, 64);
        out.write(&(size as i32).to_le_bytes());
    };
    match rng.below(9) {
        0 => {
            tag(out, b"#Property#", 0);
            let (name, value) = pick(rng, &PROPERTIES);
            text_field(out, name, 64);
            text_field(out, value, 64);
        }
        1 => {
            tag(out, b"#Mass#", 0);
            (0..points).for_each(|_| out.write(&coordinate(rng).to_le_bytes()));
        }
        2 => {
            tag(out, b"#Animation#", 4 + 12 * points);
            out.write(&coordinate(rng).to_le_bytes());
            (0..points).for_each(|_| out.write(&le_f32(&vector(rng))));
        }
        3 => {
            tag(out, b"#MaterialIndex#", 0);
            out.write(&le_u32(&[1, 2, u32::MAX, 4]));
        }
        4 => {
            let size = rng.below(40);
            tag(out, pick(rng, &[b"#Unknown#", b"-selected", b".hidden", b"#property#"]), size);
            out.write(&vec![1; size]);
        }
        _ => {
            tag(out, pick(rng, &SELECTIONS), points + faces);
            // Three points make a proxy, unless those have more than one vertex, or none.
            let mut selected = vec![0; points];
            let count = pick(rng, &[3, 3, 3, 1, points]);
            for _ in 0..count.min(points) {
                selected[rng.below(points)] = pick(rng, &[1, 128, 255]);
            }
            out.write(&selected);
            (0..faces).for_each(|_| out.write(&[pick(rng, &[0, 1, 255])]));
        }
    }
}

/// Count and elements, compressed if the engine would expect that.
fn array(out: &mut OutStream, data: &[u8], element: usize) {
    out.write(&((data.len() / element) as u32).to_le_bytes());
    if data.len() >= reader::COMPRESSION_THRESHOLD {
        lzss::encode(out, data);
    } else {
        out.write(data);
    }
}

fn random_u16s(rng: &mut Rng, count: usize, below: usize) -> Vec<u8> {
    (0..count).flat_map(|_| (index(rng, below) as u16).to_le_bytes()).collect()
}

fn random_u32s(rng: &mut Rng, count: usize) -> Vec<u8> {
    (0..count).flat_map(|_| (rng.next() as u32 >> rng.below(32)).to_le_bytes()).collect()
}

fn random_vectors(rng: &mut Rng, count: usize) -> Vec<u8> {
    (0..count).flat_map(|_| le_f32(&vector(rng))).collect()
}

fn asciiz(out: &mut OutStream, text: &[u8]) {
    out.write(text);
    out.write(&[0]);
}

fn count(out: &mut OutStream, count: usize) {
    out.write(&(count as u32).to_le_bytes());
}

fn random_odol(rng: &mut Rng) -> Vec<u8> {
    let mut out = OutStream::new();
    let lods = 1 + rng.below(3);
    out.write(b"ODOL");
    out.write(&7u32.to_le_bytes());
    count(&mut out, lods);
    for _ in 0..lods {
        random_odol_lod(&mut out, rng);
    }
    out.write(&random_vectors(rng, lods)[..4 * lods]);
    // Everything up to the five booleans, in turn: ints, colours and floats.
    out.write(&random_u32s(rng, 1));
    out.write(&le_f32(&[pick(rng, &[0.0, 2.5, -1.0, f32::NAN]), coordinate(rng)]));
    out.write(&random_u32s(rng, 3));
    out.write(&random_vectors(rng, 1));
    out.write(&random_u32s(rng, 2));
    out.write(&coordinate(rng).to_le_bytes());
    out.write(&random_vectors(rng, 5 + 3));
    out.write(&[0, 1, 2, 128, 255].map(|v| if one_in(rng, 2) { v } else { 0 }));
    out.write(&[rng.next() as u8]);
    let masses = length(rng);
    array(&mut out, &random_vectors(rng, masses)[..4 * masses], 4);
    out.write(&random_vectors(rng, 2)[..16]);
    out.write(&(0..12).map(|_| rng.next() as u8).collect::<Vec<_>>());
    out.into_bytes()
}

fn random_odol_lod(out: &mut OutStream, rng: &mut Rng) {
    // The vertex arrays usually match in length.
    let points = length(rng).min(300);
    let same = |rng: &mut Rng| if one_in(rng, 5) { rng.below(points + 5) } else { points };
    let (flags, uvs, normals) = (same(rng), same(rng), same(rng));
    array(out, &random_u32s(rng, flags), 4);
    let uvs: Vec<u8> = (0..2 * uvs).flat_map(|_| coordinate(rng).to_le_bytes()).collect();
    array(out, &uvs, 8);
    for n in [points, normals] {
        count(out, n);
        out.write(&random_vectors(rng, n));
    }

    let hints = |rng: &mut Rng| pick(rng, &[0, 0x100, 0x100, 0xffff_ffff]);
    out.write(&le_u32(&[hints(rng), hints(rng)]));
    // With x zero, the box is computed again.
    let mut bounds = [vector(rng), vector(rng)];
    match rng.below(3) {
        0 => bounds.iter_mut().for_each(|v| v[0] = 0.0),
        1 => bounds = [[-2.0; 3], [3.0, 4.0, 5.5]],
        _ => {}
    }
    out.write(&le_f32(&bounds.concat()));
    out.write(&random_vectors(rng, 2)[..16]);

    let textures = length(rng).min(20);
    count(out, textures);
    for _ in 0..textures {
        asciiz(out, pick(rng, &[b"data\\a.paa", b"", b"\xe1.pac"]));
    }
    for _ in 0..2 {
        let edges = length(rng);
        array(out, &random_u16s(rng, edges, points), 2);
    }

    let faces = length(rng).min(200);
    count(out, faces);
    out.write(&random_u32s(rng, 1));
    let bad_index = one_in(rng, 4);
    for _ in 0..faces {
        out.write(&random_u32s(rng, 1));
        out.write(&pick(rng, &[-1i16, 0, 0, 0, 1, 2, i16::MIN]).to_le_bytes());
        let corners = pick(rng, &[3, 3, 3, 3, 4, 4, 4, 0, 5, 255]);
        out.write(&[corners as u8]);
        for _ in 0..corners {
            let vertex = if bad_index { index(rng, points) } else { rng.below(points) as i32 };
            out.write(&(vertex as u16).to_le_bytes());
        }
    }
    let sections = pick(rng, &[0, 0, 1, 7]);
    count(out, sections);
    for _ in 0..sections {
        out.write(&random_u32s(rng, 3));
        out.write(&pick(rng, &[-1i16, 0, 5]).to_le_bytes());
        out.write(&random_u32s(rng, 1));
    }

    let selections = rng.below(6);
    count(out, selections);
    for _ in 0..selections {
        asciiz(out, pick(rng, &SELECTIONS));
        let lengths: [usize; 6] = std::array::from_fn(|_| length(rng));
        array(out, &random_u16s(rng, lengths[0], faces), 2);
        array(out, &random_u32s(rng, lengths[1].div_ceil(4)), 1);
        array(out, &random_u32s(rng, lengths[2]), 4);
        out.write(&[pick(rng, &[0, 1, 77])]);
        array(out, &random_u32s(rng, lengths[3]), 4);
        // Three vertices, possibly equal ones, make a proxy.
        let vertices = if one_in(rng, 2) { 3 } else { lengths[4] };
        array(out, &random_u16s(rng, vertices, points), 2);
        array(out, &random_u32s(rng, lengths[5].div_ceil(4)), 1);
    }
    let properties = rng.below(3);
    count(out, properties);
    for _ in 0..properties {
        let (name, value) = pick(rng, &PROPERTIES);
        asciiz(out, name);
        asciiz(out, value);
    }
    let frames = rng.below(4);
    count(out, frames);
    for _ in 0..frames {
        out.write(&coordinate(rng).to_le_bytes());
        let positions = length(rng);
        count(out, positions);
        out.write(&random_vectors(rng, positions));
    }
    out.write(&random_u32s(rng, 2));
    // Half of them with the `ON_SURFACE` bit.
    out.write(&(rng.next() as u32).to_le_bytes());
    let proxies = pick(rng, &[0, 0, 2]);
    count(out, proxies);
    for _ in 0..proxies {
        asciiz(out, b"cargo");
        out.write(&random_vectors(rng, 4));
        out.write(&random_u32s(rng, 2));
    }
}
