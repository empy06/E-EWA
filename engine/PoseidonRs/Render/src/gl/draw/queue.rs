//! `EngineGL33_Queue.cpp` and `QueueGL33`: collects triangles that have the same texture and flags,
//! to draw them at once.

use super::state::{apply, Input};
use super::{Drawing, Host};
use crate::frame::fan_index_count;
use crate::gl::buffer::QueueBuffers;
use crate::gl::texture::TextureId;
use crate::gl::{names, Backend, Gl, Level};
use crate::mesh::ScreenVertex;
use crate::pass::LegacySpec;
use crate::shape::faces::Layout;
use std::ops::Range;

const VERTEX_COUNT: usize = 32 * 1024;
const INDEX_COUNT: usize = 4 * 1024;
const QUEUE_COUNT: usize = 32;
/// Indices in one queue.
const QUEUE_SIZE: usize = 2048;
/// For what has to be drawn in order, because one can see through it.
const LAST: usize = QUEUE_COUNT - 1;

/// A bit for each of some queues.
type QueueSet = u32;
const ONLY_LAST: QueueSet = 1 << LAST;

/// What to draw triangles with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub texture: Option<TextureId>,
    /// One can see through parts of the texture.
    pub is_alpha: bool,
    pub spec: u32,
}

/// Whether what is queued has its position in 2D or comes from a mesh. Never both at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Mesh,
    Flat,
}

#[derive(Default)]
struct Queue {
    /// Corners of triangles, as numbers of vertices in the buffer.
    indices: Vec<u16>,
    texture: Option<TextureId>,
    spec: u32,
    last_used: i32,
}

pub struct Queues {
    queues: [Queue; QUEUE_COUNT],
    /// A bit for each queue that has a texture and flags.
    used: QueueSet,
    /// Gets the next triangles, even if it is not used any more.
    current: Option<usize>,
    /// Counts how often a queue was chosen in this frame.
    clock: i32,
    /// Drawing may change the order of what one cannot see through.
    may_reorder: bool,
    mode: Mode,

    /// What the vertex buffer will have: all of a flush is uploaded at once.
    vertices: Vec<ScreenVertex>,
    vertices_used: usize,
    vertices_uploaded: usize,
    indices_used: usize,
    /// The first of the vertices that were added last. Indices count from there.
    base: usize,
    /// The next vertices and indices replace the content of the buffer.
    starts_vertices: bool,
    starts_indices: bool,
}

impl Default for Queues {
    fn default() -> Self {
        Self {
            queues: Default::default(),
            used: 0,
            current: None,
            clock: 0,
            may_reorder: false,
            mode: Mode::Mesh,
            vertices: Vec::new(),
            vertices_used: 0,
            vertices_uploaded: 0,
            indices_used: 0,
            base: 0,
            starts_vertices: true,
            starts_indices: true,
        }
    }
}

impl Queues {
    fn is_used(&self, index: usize) -> bool {
        self.used & 1 << index != 0
    }

    /// The first used queue from `start` on. Drawing one can change which are used, so ask again.
    fn next_used(&self, start: usize) -> Option<usize> {
        let rest = self.used & u32::MAX.checked_shl(start as u32).unwrap_or(0);
        (rest != 0).then(|| rest.trailing_zeros() as usize)
    }

    /// `QueueGL33::Allocate`: finds one of `queues`, preferably the current one. `None` if all of
    /// them have something else.
    fn allocate(&mut self, picture: &Picture, queues: QueueSet) -> Option<usize> {
        let fits = |i: usize| {
            let queue = &self.queues[i];
            queue.texture == picture.texture && queue.spec == picture.spec
        };
        let mut used = self.used & queues;
        let current = self.current.filter(|&i| used & 1 << i != 0 && fits(i));
        let mut found = current;
        while found.is_none() && used != 0 {
            let last = used.ilog2() as usize;
            found = Some(last).filter(|&i| fits(i));
            used &= !(1 << last);
        }
        let free = !self.used & queues;
        let index = found.or((free != 0).then(|| free.trailing_zeros() as usize));
        self.clock += 1;
        let index = index?;
        let queue = &mut self.queues[index];
        queue.last_used = self.clock;
        if found.is_none() {
            queue.indices.clear();
            queue.indices.reserve(QUEUE_SIZE);
            (queue.texture, queue.spec) = (picture.texture, picture.spec);
            self.used |= 1 << index;
        }
        Some(index)
    }

    /// `UploadPendingVertices`
    fn upload_vertices(&mut self, gl: &dyn Gl, buffers: &QueueBuffers) {
        let (first, end) = (self.vertices_uploaded, self.vertices_used);
        if buffers.vertices != 0 && first < end {
            gl.bind_buffer(names::ARRAY_BUFFER, buffers.vertices);
            let offset = first * size_of::<ScreenVertex>();
            gl.buffer_sub_vertices(names::ARRAY_BUFFER, offset, &self.vertices[first..end]);
            self.vertices_uploaded = end;
        }
    }
}

impl Backend {
    /// `CreateVB`
    pub fn make_queue_buffers(&mut self) {
        self.draw.buffers = QueueBuffers::new(&mut self.device, VERTEX_COUNT, INDEX_COUNT);
        let queues = &mut self.draw.queues;
        // Like C++, this forgets `vertices_uploaded`: if the buffers are made again in the middle of a
        // frame, the first vertices are missing until the buffer is full.
        (queues.vertices_used, queues.indices_used) = (0, 0);
    }

    /// `DestroyVB`
    pub fn delete_queue_buffers(&mut self) {
        std::mem::take(&mut self.draw.buffers).delete(&mut self.device);
    }

    /// `FreeAllQueues`: draws nothing.
    pub fn free_queues(&mut self) {
        let queues = &mut self.draw.queues;
        for i in 0..QUEUE_COUNT {
            if queues.is_used(i) {
                queues.queues[i].indices.clear();
            }
        }
        queues.used = 0;
    }
}

/// `FlushQueue`: draws what is in it.
fn flush(host: &mut impl Host, index: usize) {
    let Backend { device, draw: Drawing { queues, buffers, .. }, .. } = host.backend();
    let queue = &queues.queues[index];
    if queue.indices.is_empty() {
        return;
    }
    let (texture, spec) = (queue.texture, LegacySpec::split(queue.spec));
    queues.upload_vertices(&*device.gl, buffers);
    if index == LAST {
        // One may see the others through it.
        flush_all(host, LAST);
    }
    apply(host, texture, spec, Input::Screen);

    let Backend { device, draw, shaders, .. } = host.backend();
    let Drawing { queues, buffers, state, record, .. } = draw;
    let indices = &mut queues.queues[index].indices;
    if buffers.screen_array == 0 || buffers.vertices == 0 || buffers.indices == 0 {
        indices.clear();
        return;
    }
    device.bind_array(buffers.screen_array);
    // The next mesh has to bind its own.
    state.forget();
    let gl = &*device.gl;
    let target = names::ELEMENT_ARRAY_BUFFER;
    gl.bind_buffer(target, buffers.indices);
    let fits = indices.len() + queues.indices_used <= INDEX_COUNT;
    let first = if fits && !queues.starts_indices {
        queues.indices_used
    } else {
        queues.starts_indices = false;
        gl.buffer_room(target, INDEX_COUNT * size_of::<u16>(), names::DYNAMIC_DRAW);
        0
    };
    let offset = first * size_of::<u16>();
    gl.buffer_sub_indices(target, offset, indices);
    queues.indices_used = first + indices.len();
    gl.bind_buffer(names::ARRAY_BUFFER, buffers.vertices);
    shaders.constants.flush_vertex(gl);
    shaders.constants.flush_pixel(gl);
    gl.draw_elements(names::TRIANGLES, indices.len() as i32, names::UNSIGNED_SHORT, offset);
    indices.clear();
    record.add_queue(spec);
    host.count_draw();
}

/// `FlushAllQueues`: draws what is in all except one, and keeps them.
fn flush_all(host: &mut impl Host, skip: usize) {
    let mut start = 0;
    while let Some(i) = host.backend().draw.queues.next_used(start) {
        if i != skip {
            flush(host, i);
        }
        start = i + 1;
    }
}

/// `FlushAndFreeAllQueues`: draws everything that is queued. Queues without triangles may keep their
/// texture.
pub fn flush_queues(host: &mut impl Host, keep_empty: bool) {
    let mut start = 0;
    while let Some(i) = host.backend().draw.queues.next_used(start) {
        if !(keep_empty && host.backend().draw.queues.queues[i].indices.is_empty()) {
            flush_and_free(host, i);
        }
        start = i + 1;
    }
}

fn flush_and_free(host: &mut impl Host, index: usize) {
    flush(host, index);
    host.backend().draw.queues.used &= !(1 << index);
}

/// `CloseAllQueues`, at the end of a frame.
pub fn close_queues(host: &mut impl Host) {
    flush_queues(host, false);
    let queues = &mut host.backend().draw.queues;
    queues.clock = 0;
    queues.starts_vertices = true;
}

/// `EnableReorderQueues`
pub fn set_reorder(host: &mut impl Host, enable: bool) {
    let queues = &mut host.backend().draw.queues;
    if std::mem::replace(&mut queues.may_reorder, enable) && !enable {
        flush_queues(host, false);
    }
}

/// `SwitchRenderMode`
pub(super) fn set_mode(host: &mut impl Host, mode: Mode) {
    if host.backend().draw.queues.mode != mode {
        flush_queues(host, false);
        host.backend().draw.queues.mode = mode;
    }
}

/// `QueuePrepareTriangle`: chooses the queue for the next triangles.
pub(super) fn select(host: &mut impl Host, picture: &Picture) {
    let set = if picture.is_alpha || !host.backend().draw.queues.may_reorder {
        flush_all(host, LAST);
        ONLY_LAST
    } else {
        !ONLY_LAST
    };
    let queues = &mut host.backend().draw.queues;
    let mut index = queues.allocate(picture, set);
    if index.is_none() {
        // The one that was not needed for the longest time.
        let others = if set == ONLY_LAST { 0..0 } else { 0..LAST };
        let oldest = others.min_by_key(|&i| queues.queues[i].last_used).unwrap_or(LAST);
        flush_and_free(host, oldest);
        index = host.backend().draw.queues.allocate(picture, set);
    }
    host.backend().draw.queues.current = index;
}

/// `PrepareTriangle`: the next triangles come from a mesh.
pub fn prepare_triangles(host: &mut impl Host, picture: &Picture) {
    set_mode(host, Mode::Mesh);
    super::begin_screen_pass(host);
    select(host, picture);
}

/// `AddVertices`: lets `write` make the vertices that the next triangles refer to.
pub(super) fn add_with(
    host: &mut impl Host,
    count: usize,
    write: impl FnOnce(&mut [ScreenVertex]),
) {
    let Backend { device, draw, .. } = host.backend();
    if count == 0 || draw.buffers.vertices == 0 {
        return;
    }
    if count > VERTEX_COUNT {
        let text = format_args!("Needed {count} vertices, {VERTEX_COUNT} available");
        device.log(Level::Error, text);
        return;
    }
    draw.record.counts.vertex_calls += 1;
    draw.record.counts.vertices += count as i32;
    let queues = &mut draw.queues;
    if queues.vertices.is_empty() {
        queues.vertices.resize(VERTEX_COUNT, ScreenVertex::default());
    }
    if queues.starts_vertices || queues.vertices_used + count > VERTEX_COUNT {
        queues.starts_vertices = false;
        flush_queues(host, false);
        let Backend { device, draw, .. } = host.backend();
        device.gl.bind_buffer(names::ARRAY_BUFFER, draw.buffers.vertices);
        let size = VERTEX_COUNT * size_of::<ScreenVertex>();
        device.gl.buffer_room(names::ARRAY_BUFFER, size, names::DYNAMIC_DRAW);
        (draw.queues.vertices_uploaded, draw.queues.vertices_used) = (0, 0);
    }
    let queues = &mut host.backend().draw.queues;
    queues.base = queues.vertices_used;
    queues.vertices_used += count;
    write(&mut queues.vertices[queues.base..queues.vertices_used]);
}

pub fn add_vertices(host: &mut impl Host, vertices: &[ScreenVertex]) {
    add_with(host, vertices.len(), |to| to.copy_from_slice(vertices));
}

/// `QueueAdd`: the queue for `count` more indices, which has room for them now. `None` if none was
/// chosen.
fn make_room(host: &mut impl Host, count: usize) -> Option<usize> {
    let Drawing { queues, instances, .. } = &mut host.backend().draw;
    // DIVERGENCE: C++ writes to a queue before the first one if none was chosen.
    let index = queues.current?;
    if instances.count > 1 {
        instances.is_impure = true;
    }
    // DIVERGENCE: C++ writes past the end of the queue if there are more than fit into an empty one.
    if queues.queues[index].indices.len() + count > QUEUE_SIZE {
        flush(host, index);
    }
    Some(index)
}

/// Adds the triangles of a polygon, where `index` gives the vertex of a corner.
fn push_fan(indices: &mut Vec<u16>, count: usize, index: impl Fn(usize) -> u16) {
    // Nearly all are triangles and squares.
    match count {
        3 => indices.extend_from_slice(&[0, 1, 2].map(index)),
        4 => indices.extend_from_slice(&[0, 1, 2, 0, 2, 3].map(index)),
        _ => (2..count).for_each(|i| indices.extend_from_slice(&[0, i - 1, i].map(&index))),
    }
}

/// `QueueFan`: the triangles of a polygon, whose corners are numbers of vertices that were added
/// last.
#[inline]
pub fn queue_fan(host: &mut impl Host, corners: &[i16]) {
    let count = fan_index_count(corners.len() as i32);
    if count == 0 {
        return;
    }
    let Some(index) = make_room(host, count as usize) else {
        return;
    };
    let Drawing { queues, record, .. } = &mut host.backend().draw;
    record.counts.fans += 1;
    record.counts.fan_indices += count;
    let base = queues.base as u16;
    let indices = &mut queues.queues[index].indices;
    push_fan(indices, corners.len(), |i| base.wrapping_add(corners[i] as u16));
}

/// The faces of a shape from `range.start` to before `range.end`. Like [`Faces::range`], but it only
/// reads the corners.
///
/// [`Faces::range`]: crate::shape::faces::Faces::range
pub fn queue_faces(host: &mut impl Host, words: &[i16], layout: Layout, range: Range<usize>) {
    let Some(count_at) = layout.corners.checked_sub(1) else {
        return;
    };
    let mut start = range.start;
    while start < range.end {
        let Some(&count) = words.get(start + count_at) else {
            return;
        };
        let count = usize::try_from(count).unwrap_or(0);
        let first = start + layout.corners;
        // DIVERGENCE: C++ reads past the end of faces that are cut off.
        let Some(corners) = words.get(first..first + count) else {
            return;
        };
        queue_fan(host, corners);
        start += layout.size.max(layout.corners) + count;
    }
}

/// `Queue2DPoly`: the triangles of a polygon that is all of the vertices that were added last.
pub(super) fn queue_polygon(host: &mut impl Host, count: usize) {
    let Some(index) = make_room(host, count.saturating_sub(2) * 3) else {
        return;
    };
    let queues = &mut host.backend().draw.queues;
    let base = queues.base as u16;
    let indices = &mut queues.queues[index].indices;
    if count < 2 {
        // C++ makes the queue shorter. DIVERGENCE: if it is empty, C++ gives it a negative length.
        let len = indices.len().saturating_sub(3 * (2 - count));
        indices.truncate(len);
    }
    push_fan(indices, count, |i| base.wrapping_add(i as u16));
}
