//! `DrawSectionTL` and `EmitDraw` of `EngineGL33_VertexBuffer.cpp`: draws parts of meshes and writes
//! down every draw, for checks of the frame.

use super::Host;
use crate::gl::buffer::{MeshRange, ShapeBuffer};
use crate::gl::Backend;
use crate::matrix::GfxMatrix;
use crate::pass::{LegacySpec, PassId};

/// `DrawItem`, which C++ copies.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DrawItem {
    /// Relative to the camera.
    pub world: GfxMatrix,
    pub pass: i32,
    pub bias: i32,
    /// `Routing`, `Material` and `Backend` flags.
    pub flags: [u32; 3],
    /// Not used, like `level`.
    pub texture_owner: usize,
    pub level: i32,
    /// The parts of the mesh.
    pub begin: i32,
    pub end: i32,
    pub first_index: i32,
    pub index_count: i32,
    /// What C++ calls the mesh.
    pub mesh_owner: usize,
    /// `false` for a queue. That only says which pass and flags it has.
    pub is_mesh: bool,
    /// Names of OpenGL for the vertex array and the textures.
    pub array: u32,
    pub texture: u32,
    pub second_texture: u32,
}

impl DrawItem {
    #[inline]
    pub(super) fn new(world: GfxMatrix, spec: LegacySpec) -> Self {
        let LegacySpec { routing, material, backend } = spec;
        let flags = [routing.bits(), material.bits(), backend.bits()];
        Self { world, pass: PassId::from(spec) as i32, flags, ..Self::default() }
    }
}

/// Numbers for the log.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub mesh_draws: i32,
    pub mesh_indices: i32,
    pub vertex_calls: i32,
    pub vertices: i32,
    pub fans: i32,
    pub fan_indices: i32,
}

#[derive(Default)]
pub struct Record {
    draws: Vec<DrawItem>,
    /// What is known of the next draw of a mesh.
    pub(super) next: DrawItem,
    pub(super) counts: Counts,
}

impl Record {
    pub fn draws(&self) -> &[DrawItem] {
        &self.draws
    }

    pub fn clear(&mut self) {
        self.draws.clear();
    }

    pub fn take_counts(&mut self) -> Counts {
        std::mem::take(&mut self.counts)
    }

    pub(super) fn add_queue(&mut self, spec: LegacySpec) {
        self.draws.push(DrawItem::new(Default::default(), spec));
    }
}

/// `DrawSectionTL`: the parts from `begin` to before `end`. `owner` is what C++ calls the mesh.
pub fn draw_section(
    host: &mut impl Host,
    buffer: &ShapeBuffer,
    [begin, end]: [i32; 2],
    owner: usize,
) {
    let Some(MeshRange { array, first, count }) = buffer.range(begin, end) else {
        return;
    };
    let draw = &mut host.backend().draw;
    let record = &mut draw.record;
    record.counts.mesh_draws += 1;
    // DIVERGENCE: undefined in C++ if it does not fit. This wraps.
    record.counts.mesh_indices = record.counts.mesh_indices.wrapping_add(count);
    let item = DrawItem {
        begin,
        end,
        first_index: first,
        index_count: count,
        mesh_owner: owner,
        is_mesh: true,
        array,
        second_texture: draw.state.second_handle,
        ..record.next
    };
    record.draws.push(item);
    let textures = [item.texture, item.second_texture];
    emit(host, &item.world, MeshRange { array, first, count }, textures);
}

/// `EmitDraw`: draws a range of a mesh right now, once or for all instances.
pub fn emit(host: &mut impl Host, world: &GfxMatrix, range: MeshRange, textures: [u32; 2]) {
    let Backend { device, draw, shaders, .. } = host.backend();
    if !draw.state.is_ready || range.array == 0 || range.count <= 0 {
        return;
    }
    device.bind_mesh(range.array, textures);
    shaders.constants.set_world(&*device.gl, world);
    shaders.constants.flush_pixel(&*device.gl);
    device.draw_mesh(range.first, range.count, draw.instances.count as i32);
    host.count_draw();
}
