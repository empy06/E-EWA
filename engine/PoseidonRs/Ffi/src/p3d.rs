use std::ffi::c_void;

use poseidon_formats::detect::{self, DetectError};
use poseidon_formats::p3d::{mlod, odol, BoundingBox, Mesh, Model, Polygon};

use crate::{bytes, send, Reply, WriteFn};

/// # Safety
/// `data` must be readable for `size` bytes.
#[no_mangle]
pub unsafe extern "C" fn prs_p3d_detect(data: *const u8, size: usize) -> i32 {
    // SAFETY: promised by the caller.
    match detect::detect(unsafe { bytes(data, size) }, b"").error {
        None => 0,
        Some(DetectError::CannotOpen) => 1,
        Some(DetectError::TooSmall) => 2,
        Some(DetectError::NoVersion) => 3,
        Some(DetectError::UnsupportedMlod) => 4,
        Some(DetectError::UnsupportedOdol) => 5,
        Some(DetectError::UnknownSignature) => 6,
        Some(DetectError::NotAModel) => 7,
    }
}

/// # Safety
/// `data` must be readable for `size` bytes, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_p3d_load(
    is_odol: bool,
    data: *const u8,
    size: usize,
    write: WriteFn,
    context: *mut c_void,
) -> bool {
    // SAFETY: promised by the caller.
    let data = unsafe { bytes(data, size) };
    match if is_odol { odol::load(data) } else { mlod::load(data) } {
        Ok(model) => {
            let mut reply = Reply::default();
            put_model(&mut reply, &model);
            // SAFETY: promised by the caller.
            unsafe { reply.send(write, context) };
            true
        }
        Err(error) => {
            // SAFETY: promised by the caller.
            unsafe { send(error.to_string().as_bytes(), write, context) };
            false
        }
    }
}

fn put_model(reply: &mut Reply, model: &Model) {
    reply.u32(model.source_version);
    reply.list(&model.lods, |reply, lod| {
        reply.floats(&[lod.resolution]);
        put_mesh(reply, &lod.mesh);
    });
    put_box(reply, &model.bounding_box);
    reply.floats(&[model.bounding_sphere.radius, model.geometry_radius]);
    for point in
        [model.bounding_center, model.geometry_center, model.aiming_center, model.center_of_mass]
    {
        reply.floats(&point);
    }
    reply.floats(&[model.mass, model.inv_mass, model.armor, model.inv_armor]);
    reply.floats(&model.inv_inertia);
    reply.count(model.mass_array.len());
    reply.floats(&model.mass_array);
    reply.u32s(&[model.and_hints, model.or_hints]);
    for flag in [
        model.can_occlude,
        model.can_be_occluded,
        model.allow_animation,
        model.lock_auto_center,
        model.auto_center,
    ] {
        reply.u32(flag.into());
    }
    reply.u32(model.map_type);
    let lods = &model.special_lods;
    for lod in [
        lods.memory,
        lods.geometry,
        lods.geometry_fire,
        lods.geometry_view,
        lods.geometry_view_pilot,
        lods.geometry_view_gunner,
        lods.geometry_view_commander,
        lods.geometry_view_cargo,
        lods.land_contact,
        lods.roadway,
        lods.paths,
        lods.hitpoints,
    ] {
        reply.i32(lod.into());
    }
    reply.u32s(&[model.color, model.color_top]);
    reply.floats(&[model.view_density, model.special]);
    reply.i32(model.remarks);
}

fn put_mesh(reply: &mut Reply, mesh: &Mesh) {
    // The bytes of the C++ structures, one after the other.
    reply.list(&mesh.vertices, |reply, vertex| {
        reply.floats(&vertex.position);
        reply.floats(&vertex.normal);
        reply.floats(&vertex.uv);
        reply.u32(vertex.flags);
    });
    reply.list(&mesh.triangles, put_polygon);
    reply.list(&mesh.quads, put_polygon);
    reply.list(&mesh.sections, |reply, section| {
        reply.u32s(&[section.material, section.start_triangle, section.triangle_count]);
        reply.u32(section.hints);
        reply.i32(section.special_material);
    });

    reply.list(&mesh.materials, |reply, material| {
        reply.bytes(&material.name);
        reply.bytes(&material.texture_path);
    });
    reply.list(&mesh.selections, |reply, selection| {
        reply.bytes(&selection.name);
        reply.bytes(&selection.vertex_weights);
        for indices in [
            &selection.vertex_indices,
            &selection.triangle_indices,
            &selection.face_selection_offsets,
            &selection.section_indices,
        ] {
            reply.count(indices.len());
            reply.u32s(indices);
        }
        reply.u32(selection.needs_sections.into());
    });
    reply.list(&mesh.properties, |reply, property| {
        reply.bytes(&property.name);
        reply.bytes(&property.value);
    });
    reply.list(&mesh.proxies, |reply, proxy| {
        reply.bytes(&proxy.name);
        reply.floats(&proxy.transform.concat());
        reply.u32(proxy.selection_index);
        reply.i32(proxy.id);
    });
    for edges in [&mesh.mlod_edges, &mesh.vertex_edges] {
        reply.list(edges, |reply, edge| reply.0.extend(edge.to_le_bytes()));
    }
    reply.list(&mesh.frames, |reply, frame| {
        reply.floats(&[frame.time]);
        reply.list(&frame.positions, |reply, position| reply.floats(position));
    });
    put_box(reply, &mesh.bounding_box);
    reply.floats(&mesh.bounding_sphere.center);
    reply.floats(&[mesh.bounding_sphere.radius]);
    reply.floats(&mesh.center);
    reply.floats(&[mesh.radius]);
    reply.u32s(&[mesh.or_hints, mesh.and_hints, mesh.special]);
    reply.u32s(&[mesh.icon_color, mesh.selected_color]);
}

fn put_polygon<const N: usize>(reply: &mut Reply, polygon: &Polygon<N>) {
    reply.u32s(&polygon.indices);
    reply.u32s(&[polygon.material, polygon.flags, polygon.original_index]);
}

fn put_box(reply: &mut Reply, bounds: &BoundingBox) {
    reply.floats(&bounds.min);
    reply.floats(&bounds.max);
}
