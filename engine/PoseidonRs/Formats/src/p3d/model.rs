use super::flags::{special, vertex};

pub type Vec3 = [f32; 3];
pub type Vec2 = [f32; 2];
/// Rows of a 3x4 matrix; the last column is the translation.
pub type Transform = [[f32; 4]; 3];

const IDENTITY: Transform = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoundingBox {
    pub min: Vec3,
    pub max: Vec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoundingSphere {
    pub center: Vec3,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    /// [`super::flags::vertex`]
    pub flags: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Polygon<const N: usize> {
    pub indices: [u32; N],
    /// Index into [`Mesh::materials`]; `u32::MAX` for none.
    pub material: u32,
    /// [`super::flags::face`]
    pub flags: u32,
    /// Position in the file's face list, which mixes triangles and quads. MLOD does not count
    /// faces of other sizes, ODOL does.
    pub original_index: u32,
}

pub type Triangle = Polygon<3>;
pub type Quad = Polygon<4>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Material {
    pub name: Vec<u8>,
    pub texture_path: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedSelection {
    pub name: Vec<u8>,
    pub vertex_indices: Vec<u32>,
    /// Parallel to `vertex_indices`. ODOL only.
    pub vertex_weights: Vec<u8>,
    /// ODOL: as stored. MLOD: positions in the face list, with a quad counted as two triangles.
    pub triangle_indices: Vec<u32>,
    /// Byte offsets into the engine's face stream. ODOL only.
    pub face_selection_offsets: Vec<u32>,
    /// Sections that lie completely in this selection. ODOL only.
    pub section_indices: Vec<u32>,
    pub needs_sections: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedProperty {
    pub name: Vec<u8>,
    pub value: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Proxy {
    pub name: Vec<u8>,
    pub transform: Transform,
    pub selection_index: u32,
    /// Sequence number from the file, -1 if generated.
    pub id: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Section {
    /// `u32::MAX` for none.
    pub material: u32,
    /// Generated sections count triangles here. Sections from ODOL files hold byte offsets
    /// into the engine's face stream instead.
    pub start_triangle: u32,
    pub triangle_count: u32,
    /// [`super::flags::hints`]
    pub hints: u32,
    /// ODOL only.
    pub special_material: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimationFrame {
    pub time: f32,
    pub positions: Vec<Vec3>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub triangles: Vec<Triangle>,
    pub quads: Vec<Quad>,
    pub materials: Vec<Material>,
    pub selections: Vec<NamedSelection>,
    pub properties: Vec<NamedProperty>,
    pub proxies: Vec<Proxy>,
    pub sections: Vec<Section>,
    /// Edges by point of the original MLOD. ODOL only.
    pub mlod_edges: Vec<u16>,
    /// Edges by vertex. ODOL only.
    pub vertex_edges: Vec<u16>,
    pub frames: Vec<AnimationFrame>,

    pub bounding_box: BoundingBox,
    /// Filled by [`Model::compile`] for both formats.
    pub bounding_sphere: BoundingSphere,
    /// Bounding sphere from the file. ODOL only.
    pub center: Vec3,
    pub radius: f32,
    pub or_hints: u32,
    pub and_hints: u32,
    /// [`super::flags::special`]
    pub special: u32,
    pub icon_color: u32,
    pub selected_color: u32,
}

impl Mesh {
    pub fn has_geometry(&self) -> bool {
        !self.vertices.is_empty() && !self.triangles.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty() && self.triangles.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lod {
    /// Viewing distance in metres, or a large code for special LODs.
    pub resolution: f32,
    pub mesh: Mesh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceFormat {
    Mlod,
    Odol,
}

/// Index of each special LOD in [`Model::lods`], -1 if there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpecialLods {
    pub memory: i8,
    pub geometry: i8,
    pub geometry_fire: i8,
    pub geometry_view: i8,
    pub geometry_view_pilot: i8,
    pub geometry_view_gunner: i8,
    pub geometry_view_commander: i8,
    pub geometry_view_cargo: i8,
    pub land_contact: i8,
    pub roadway: i8,
    pub paths: i8,
    pub hitpoints: i8,
}

impl Default for SpecialLods {
    fn default() -> Self {
        Self {
            memory: -1,
            geometry: -1,
            geometry_fire: -1,
            geometry_view: -1,
            geometry_view_pilot: -1,
            geometry_view_gunner: -1,
            geometry_view_commander: -1,
            geometry_view_cargo: -1,
            land_contact: -1,
            roadway: -1,
            paths: -1,
            hitpoints: -1,
        }
    }
}

/// A model of either format. MLOD files fill only `lods`; [`Model::compile`] adds the bounds.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    /// In file order.
    pub lods: Vec<Lod>,
    pub source_format: SourceFormat,
    pub source_version: u32,

    pub bounding_box: BoundingBox,
    /// ODOL files give only the radius.
    pub bounding_sphere: BoundingSphere,
    pub geometry_radius: f32,
    pub bounding_center: Vec3,
    pub geometry_center: Vec3,
    pub aiming_center: Vec3,

    pub mass: f32,
    pub inv_mass: f32,
    pub armor: f32,
    pub inv_armor: f32,
    pub center_of_mass: Vec3,
    pub inv_inertia: [f32; 9],
    pub mass_array: Vec<f32>,

    pub and_hints: u32,
    pub or_hints: u32,
    pub can_occlude: bool,
    pub can_be_occluded: bool,
    pub allow_animation: bool,
    pub lock_auto_center: bool,
    pub auto_center: bool,
    /// Sign-extended from a byte.
    pub map_type: u32,
    pub special_lods: SpecialLods,

    pub color: u32,
    pub color_top: u32,
    pub view_density: f32,
    /// An integer in the file, but a float in the engine's model. Large values are rounded.
    pub special: f32,
    pub remarks: i32,
}

impl Model {
    pub(super) fn new(source_format: SourceFormat, source_version: u32, lods: Vec<Lod>) -> Self {
        Self {
            lods,
            source_format,
            source_version,
            bounding_box: BoundingBox::default(),
            bounding_sphere: BoundingSphere::default(),
            geometry_radius: 0.0,
            bounding_center: [0.0; 3],
            geometry_center: [0.0; 3],
            aiming_center: [0.0; 3],
            mass: 0.0,
            inv_mass: 0.0,
            armor: 0.0,
            inv_armor: 0.0,
            center_of_mass: [0.0; 3],
            inv_inertia: [0.0; 9],
            mass_array: Vec::new(),
            and_hints: 0,
            or_hints: 0,
            can_occlude: false,
            can_be_occluded: false,
            allow_animation: false,
            lock_auto_center: false,
            auto_center: true,
            map_type: 0,
            special_lods: SpecialLods::default(),
            color: u32::MAX,
            color_top: u32::MAX,
            view_density: 1.0,
            special: 0.0,
            remarks: 0,
        }
    }

    /// Compute what the file did not contain: bounds, sections, proxies and, for MLOD, the
    /// centering of all vertices.
    ///
    /// Returns false if there are no LODs or a mesh is invalid. The LODs before the invalid
    /// one stay compiled, and some callers use the model regardless.
    pub fn compile(&mut self) -> bool {
        if self.lods.is_empty() {
            return false;
        }
        for Lod { mesh, .. } in &mut self.lods {
            // Only x is looked at, so a flat box from an ODOL file is replaced as well.
            let bounds = &mut mesh.bounding_box;
            if !mesh.vertices.is_empty() && bounds.min[0] == 0.0 && bounds.max[0] == 0.0 {
                *bounds = BoundingBox::of(&mesh.vertices);
            }
        }

        let mlod = self.source_format == SourceFormat::Mlod;
        let has_vertices = self.lods.iter().any(|lod| !lod.mesh.vertices.is_empty());
        if mlod && has_vertices {
            self.merge_bounds();
            if self.wants_auto_center() {
                self.center_vertices();
            }
        }

        for Lod { mesh, .. } in &mut self.lods {
            if mesh.is_empty() {
                continue;
            }
            if mesh.bounding_sphere.radius <= 0.0 {
                mesh.bounding_sphere = mesh.bounding_box.sphere();
            }
            if mesh.sections.is_empty() {
                mesh.sections = generate_sections(&mesh.triangles);
            }
            if mesh.proxies.is_empty() {
                mesh.proxies = generate_proxies(&mesh.vertices, &mesh.selections);
            }
            if mesh.has_geometry() && !is_valid(mesh) {
                return false;
            }
        }

        if mlod && has_vertices {
            self.bounding_sphere = self.bounding_box.sphere();
        }
        true
    }

    pub fn is_compiled(&self) -> bool {
        // A NaN radius passes for a mesh but fails for the model.
        let with_geometry = || self.lods.iter().map(|lod| &lod.mesh).filter(|m| m.has_geometry());
        !self.lods.is_empty()
            && !with_geometry().any(|mesh| mesh.bounding_sphere.radius <= 0.0)
            && (with_geometry().next().is_none() || self.bounding_sphere.radius > 0.0)
    }

    fn merge_bounds(&mut self) {
        let mut boxes =
            self.lods.iter().filter(|l| !l.mesh.vertices.is_empty()).map(|l| l.mesh.bounding_box);
        let Some(mut all) = boxes.next() else { return };
        for one in boxes {
            all.include(one.min, one.max);
        }
        self.bounding_box = all;
    }

    /// Only the first LOD's properties count.
    fn wants_auto_center(&self) -> bool {
        !self.lods[0].mesh.properties.iter().any(|p| p.name == b"autocenter" && p.value == b"0")
    }

    fn center_vertices(&mut self) {
        let mut center = self.bounding_box.center();
        // Models that lie on the ground keep their height. MLOD files never set these fields.
        let first = &self.lods[0].mesh;
        if first.and_hints & vertex::LAND_ON != 0 && first.special & special::ON_SURFACE != 0 {
            center[1] = 0.0;
        }
        for Lod { mesh, .. } in &mut self.lods {
            if mesh.vertices.is_empty() {
                continue;
            }
            for vertex in &mut mesh.vertices {
                vertex.position = sub(vertex.position, center);
            }
            mesh.bounding_box.move_by_negative(center);
        }
        self.bounding_box.move_by_negative(center);
    }
}

impl BoundingBox {
    fn of(vertices: &[Vertex]) -> Self {
        let mut bounds = Self { min: [f32::MAX; 3], max: [f32::MIN; 3] };
        for vertex in vertices {
            bounds.include(vertex.position, vertex.position);
        }
        bounds
    }

    /// `std::min` and `std::max`: unlike `f32::min`, they keep the old value when either is
    /// NaN, and when both are zeros of different sign.
    fn include(&mut self, min: Vec3, max: Vec3) {
        for i in 0..3 {
            if min[i] < self.min[i] {
                self.min[i] = min[i];
            }
            if self.max[i] < max[i] {
                self.max[i] = max[i];
            }
        }
    }

    fn move_by_negative(&mut self, offset: Vec3) {
        self.min = sub(self.min, offset);
        self.max = sub(self.max, offset);
    }

    fn center(&self) -> Vec3 {
        std::array::from_fn(|i| (self.min[i] + self.max[i]) * 0.5)
    }

    fn sphere(&self) -> BoundingSphere {
        let extent = sub(self.max, self.min).map(|size| size * 0.5);
        BoundingSphere { center: self.center(), radius: length(extent) }
    }
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn length(v: Vec3) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// `v` scaled to length 1, or `fallback` if it is very short or NaN.
fn normalized_or(v: Vec3, fallback: Vec3) -> Vec3 {
    let len = length(v);
    if len > 0.0001 {
        v.map(|x| x / len)
    } else {
        fallback
    }
}

/// One section per run of triangles with the same material. Quads are not covered.
fn generate_sections(triangles: &[Triangle]) -> Vec<Section> {
    let mut start = 0;
    triangles
        .chunk_by(|a, b| a.material == b.material)
        .map(|run| {
            let count = run.len() as u32;
            start += count;
            Section {
                material: run[0].material,
                start_triangle: start - count,
                triangle_count: count,
                ..Section::default()
            }
        })
        .collect()
}

/// Proxies are selections of three vertices with a name like `proxy:cargo.01`.
fn generate_proxies(vertices: &[Vertex], selections: &[NamedSelection]) -> Vec<Proxy> {
    let mut proxies = Vec::new();
    for (i, selection) in selections.iter().enumerate() {
        if let ([a, b, c], true) =
            (&selection.vertex_indices[..], selection.name.starts_with(b"proxy:"))
        {
            let corners = [a, b, c].map(|&v| vertices.get(v as usize).map(|v| v.position));
            proxies.push(Proxy {
                name: selection.name.clone(),
                transform: match corners {
                    [Some(a), Some(b), Some(c)] => proxy_transform(a, b, c),
                    _ => IDENTITY,
                },
                selection_index: i as u32,
                id: -1,
            });
        }
    }
    proxies
}

fn proxy_transform(origin: Vec3, b: Vec3, c: Vec3) -> Transform {
    let edge = sub(b, origin);
    let right = normalized_or(edge, [1.0, 0.0, 0.0]);
    let forward = normalized_or(cross(edge, sub(c, origin)), [0.0, 0.0, 1.0]);
    let rows = [right, cross(forward, right), forward];
    std::array::from_fn(|i| [rows[i][0], rows[i][1], rows[i][2], origin[i]])
}

fn is_valid(mesh: &Mesh) -> bool {
    let known = |&index: &u32| (index as usize) < mesh.vertices.len();
    // Not `> 0.0`: a NaN radius is accepted.
    let flat = mesh.bounding_sphere.radius <= 0.0;
    !flat && mesh.triangles.iter().flat_map(|t| &t.indices).all(known)
}
