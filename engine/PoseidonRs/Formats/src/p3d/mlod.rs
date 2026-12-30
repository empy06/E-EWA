//! Editable models: `MLODStructures.hpp` and `MLODLoader.hpp`.

use std::collections::{HashMap, HashSet};

use poseidon_core::text;

use super::flags::vertex;
use super::model::{self, Material, Mesh, Model, Polygon, SourceFormat, Vertex};
use super::{invalid, AnimationFrame, NamedProperty, ReadError, Reader, Result, Vec3};

/// Name of the material of faces without a texture.
const DEFAULT_MATERIAL: &[u8] = b"#default#";

/// A model file as stored, before conversion to a [`Model`].
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub version_major: u8,
    pub version_minor: u8,
    pub padding: u16,
    pub lods: Vec<Lod>,
}

/// One `SP3X` section and the `TAGG` data after it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lod {
    pub head_size: i32,
    pub version: i32,
    pub flags: i32,
    pub points: Vec<Point>,
    pub normals: Vec<Vec3>,
    pub faces: Vec<Face>,

    pub selections: Vec<NamedSelection>,
    pub properties: Vec<NamedProperty>,
    pub animation_phases: Vec<AnimationFrame>,
    /// Mass of each point.
    pub mass: Option<Vec<f32>>,
    /// Ambient, diffuse, specular, emissive.
    pub material_index: Option<[i32; 4]>,
    pub resolution: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub position: Vec3,
    /// `POINT_*` values of `Data3D.h`.
    pub flags: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corner {
    pub point: i32,
    pub normal: i32,
    pub uv: [f32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub texture: Vec<u8>,
    /// Number of corners in use. Only faces with 3 or 4 end up in the mesh.
    pub corner_count: i32,
    pub corners: [Corner; 4],
    pub flags: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedSelection {
    pub name: Vec<u8>,
    /// Per point; 0 is not selected.
    pub point_weights: Vec<u8>,
    /// Per face.
    pub faces: Vec<bool>,
}

/// `MLODLoader::loadFromBuffer`.
pub fn load(data: &[u8]) -> Result<Model> {
    Ok(File::parse(data)?.into_model())
}

/// A NUL-padded text field that may fill its whole width.
fn field(r: &mut Reader<'_>, width: usize) -> Result<Vec<u8>> {
    Ok(text::until_nul(r.bytes(width)?).to_vec())
}

/// Each element takes at least one byte, so a larger count than bytes left is an error.
fn checked_count(r: &Reader<'_>, count: i32) -> Result<usize> {
    match usize::try_from(count) {
        Ok(n) if n <= r.remaining() => Ok(n),
        _ => Err(ReadError::ArrayTooLarge(count as u32)),
    }
}

fn list<'a, T>(
    r: &mut Reader<'a>,
    count: i32,
    item: impl Fn(&mut Reader<'a>) -> Result<T>,
) -> Result<Vec<T>> {
    (0..checked_count(r, count)?).map(|_| item(r)).collect()
}

impl File {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let r = &mut Reader::new(data);
        let signature: [u8; 4] = r.read()?;
        let version_major = r.read()?;
        let version_minor = r.read()?;
        let padding = r.read()?;
        let lod_count: u32 = r.read()?;
        if signature != *b"MLOD" {
            return invalid("not an MLOD file");
        }
        if !(1..=10).contains(&version_major) {
            return invalid(format!("invalid MLOD version {version_major}.{version_minor}"));
        }
        if !(1..=100).contains(&lod_count) {
            return invalid(format!("invalid LOD count {lod_count}"));
        }
        let lods = (0..lod_count).map(|_| Lod::read(r)).collect::<Result<_>>()?;
        Ok(Self { version_major, version_minor, padding, lods })
    }

    /// Masses, animation phases and material indices are dropped.
    pub fn into_model(self) -> Model {
        let version = u32::from(self.version_major) * 10 + u32::from(self.version_minor);
        let lods = self
            .lods
            .into_iter()
            .map(|lod| model::Lod { resolution: lod.resolution, mesh: lod.into_mesh() })
            .collect();
        Model::new(SourceFormat::Mlod, version, lods)
    }
}

impl Lod {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        const HEADER_SIZE: i32 = 28;
        let signature: [u8; 4] = r.read()?;
        let [head_size, version, point_count, normal_count, face_count, flags]: [i32; 6] =
            r.read()?;
        if head_size > HEADER_SIZE {
            r.seek_relative(head_size - HEADER_SIZE);
        }
        if signature != *b"SP3X" {
            return invalid("missing SP3X section");
        }

        let mut lod = Self { head_size, version, flags, ..Self::default() };
        lod.points = list(r, point_count, |r| Ok(Point { position: r.read()?, flags: r.read()? }))?;
        lod.normals = list(r, normal_count, Reader::read)?;
        lod.faces = list(r, face_count, Face::read)?;

        if r.read::<[u8; 4]>()? != *b"TAGG" {
            return invalid("missing TAGG section");
        }
        let mut tags = HashSet::new();
        // DIVERGENCE: the size of a skipped tag can be negative. If that leads back to an earlier
        // tag, C++ loops until it is killed or out of memory; here it is an error.
        while tags.insert(r.tell()) {
            if !lod.read_tag(r, point_count, face_count)? {
                lod.resolution = r.read()?;
                return Ok(lod);
            }
        }
        invalid("endless loop of tags")
    }

    /// False at the end marker. `size` is ignored by tags that do not mention it here.
    fn read_tag(&mut self, r: &mut Reader<'_>, points: i32, faces: i32) -> Result<bool> {
        let name = field(r, 64)?;
        let size: i32 = r.read()?;
        match &name[..] {
            b"#EndOfFile#" => return Ok(false),
            b"#Property#" => {
                self.properties.push(NamedProperty { name: field(r, 64)?, value: field(r, 64)? });
            }
            b"#Mass#" => self.mass = Some(list(r, points, Reader::read)?),
            b"#Animation#" => {
                if i64::from(size) != 4 + 12 * i64::from(points) {
                    return invalid("wrong size of #Animation# tag");
                }
                let time = r.read()?;
                let positions = list(r, points, Reader::read)?;
                self.animation_phases.push(AnimationFrame { time, positions });
            }
            b"#MaterialIndex#" => self.material_index = Some(r.read()?),
            [b'#' | b'-' | b'.', ..] => r.seek_relative(size),
            // Anything else, even an empty name, is a selection.
            _ => {
                if i64::from(size) != i64::from(points) + i64::from(faces) {
                    return invalid("wrong size of named selection");
                }
                let point_weights = checked_count(r, points).and_then(|n| r.bytes(n))?.to_vec();
                let faces = checked_count(r, faces).and_then(|n| r.bytes(n))?;
                let faces = faces.iter().map(|&b| b != 0).collect();
                self.selections.push(NamedSelection { name, point_weights, faces });
            }
        }
        Ok(true)
    }

    fn into_mesh(self) -> Mesh {
        let mut pool = VertexPool::new(&self);
        let mut mesh = Mesh::default();
        if self.faces.is_empty() {
            for (i, point) in self.points.iter().enumerate() {
                let vertex = Vertex {
                    position: point.position,
                    flags: clip_flags(point.flags as u32),
                    ..Vertex::default()
                };
                pool.push(i as i32, vertex);
            }
        }

        let mut materials = HashMap::new();
        for face in &self.faces {
            let name = if face.texture.is_empty() { DEFAULT_MATERIAL } else { &face.texture };
            let next = mesh.materials.len() as u32;
            let index = *materials.entry(name).or_insert(next);
            if index == next {
                mesh.materials
                    .push(Material { name: name.to_vec(), texture_path: face.texture.clone() });
            }
            // Looks like a bug in C++, but kept: untextured faces get material 0, whichever
            // that is, and not the default material made for them.
            let material = if face.texture.is_empty() { 0 } else { index };

            let polygon_count = mesh.triangles.len() + mesh.quads.len();
            // Winding is reversed.
            match face.corner_count {
                3 => {
                    let [a, b, c, _] = face.corners;
                    let [a, b, c] = [a, b, c].map(|corner| pool.add(&corner));
                    mesh.triangles.push(face.polygon([b, a, c], material, polygon_count));
                }
                4 => {
                    let [a, b, c, d] = face.corners.map(|corner| pool.add(&corner));
                    mesh.quads.push(face.polygon([b, a, d, c], material, polygon_count));
                }
                _ => {}
            }
        }

        let (vertices, new_index) = pool.sort();
        let remap = |i: &mut u32| *i = new_index[*i as usize];
        mesh.triangles.iter_mut().flat_map(|t| &mut t.indices).for_each(remap);
        mesh.quads.iter_mut().flat_map(|q| &mut q.indices).for_each(remap);
        mesh.vertices = vertices;

        for selection in &self.selections {
            let mut converted = self.convert_selection(selection, &pool.by_point);
            converted.vertex_indices.iter_mut().for_each(remap);
            mesh.selections.push(converted);
        }
        mesh.properties = self.properties;
        mesh
    }

    fn convert_selection(
        &self,
        selection: &NamedSelection,
        vertices_by_point: &[Vec<u32>],
    ) -> model::NamedSelection {
        let vertex_indices = selection
            .point_weights
            .iter()
            .zip(vertices_by_point)
            .filter(|(&weight, _)| weight > 0)
            .flat_map(|(_, vertices)| vertices)
            .copied()
            .collect();

        let mut triangle_indices = Vec::new();
        let mut next = 0;
        for (&selected, face) in selection.faces.iter().zip(&self.faces) {
            // A face with an odd corner count takes up an index only if it is not selected.
            let triangles = match face.corner_count {
                4 => 2,
                3 => 1,
                _ => u32::from(!selected),
            };
            if selected {
                triangle_indices.extend(next..next + triangles);
            }
            next += triangles;
        }

        model::NamedSelection {
            name: selection.name.clone(),
            vertex_indices,
            triangle_indices,
            ..model::NamedSelection::default()
        }
    }
}

impl Face {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        let texture = field(r, 32)?;
        let corner_count = r.read()?;
        let mut corners = [Corner::default(); 4];
        for corner in &mut corners {
            *corner = Corner { point: r.read()?, normal: r.read()?, uv: r.read()? };
        }
        Ok(Self { texture, corner_count, corners, flags: r.read()? })
    }

    fn polygon<const N: usize>(
        &self,
        indices: [u32; N],
        material: u32,
        index: usize,
    ) -> Polygon<N> {
        Polygon { indices, material, flags: self.flags as u32, original_index: index as u32 }
    }
}

/// Builds the vertices: one for each different combination of point, normal and UV.
struct VertexPool<'a> {
    points: &'a [Point],
    normals: &'a [Vec3],
    /// Each vertex with its point, -1 if the file gave an index out of range.
    vertices: Vec<(i32, Vertex)>,
    by_point: Vec<Vec<u32>>,
}

impl<'a> VertexPool<'a> {
    fn new(lod: &'a Lod) -> Self {
        Self {
            points: &lod.points,
            normals: &lod.normals,
            vertices: Vec::new(),
            by_point: vec![Vec::new(); lod.points.len()],
        }
    }

    fn push(&mut self, point: i32, vertex: Vertex) -> u32 {
        let index = self.vertices.len() as u32;
        self.vertices.push((point, vertex));
        if let Ok(point) = usize::try_from(point) {
            self.by_point[point].push(index);
        }
        index
    }

    /// Reuse the first vertex of the same point that is close enough, or make a new one.
    fn add(&mut self, corner: &Corner) -> u32 {
        let mut vertex = Vertex { uv: corner.uv, ..Vertex::default() };
        if let Some(&normal) = usize::try_from(corner.normal).ok().and_then(|i| self.normals.get(i))
        {
            vertex.normal = normal;
        }
        let Some((at, point)) =
            usize::try_from(corner.point).ok().and_then(|i| Some((i, self.points.get(i)?)))
        else {
            return self.push(-1, vertex);
        };
        vertex.position = point.position;
        vertex.flags = clip_flags(point.flags as u32);

        let known = self.by_point[at]
            .iter()
            .copied()
            .find(|&i| is_same(&self.vertices[i as usize].1, &vertex));
        known.unwrap_or_else(|| self.push(corner.point, vertex))
    }

    /// Order by material flags, then point. Returns the vertices and the new index of each.
    fn sort(&self) -> (Vec<Vertex>, Vec<u32>) {
        const PRIORITY_MASK: u32 = 0x0FFF_0000;
        let mut order: Vec<_> = (0..self.vertices.len()).collect();
        order.sort_by_key(|&i| {
            let (point, vertex) = self.vertices[i];
            (vertex.flags & PRIORITY_MASK, point)
        });
        let mut new_index = vec![0; order.len()];
        for (new, &old) in order.iter().enumerate() {
            new_index[old] = new as u32;
        }
        (order.iter().map(|&i| self.vertices[i].1).collect(), new_index)
    }
}

/// Whether two vertices of the same point are near enough to be one. NaN differences count as
/// equal. C++ also compares position and flags, but those belong to the point.
fn is_same(a: &Vertex, b: &Vertex) -> bool {
    const NORMAL_2: f32 = 0.05 * 0.05;
    const UV: f32 = 0.005;
    let [x, y, z] = std::array::from_fn(|i| a.normal[i] - b.normal[i]);
    let differs = x * x + y * y + z * z > NORMAL_2
        || (a.uv[0] - b.uv[0]).abs() > UV
        || (a.uv[1] - b.uv[1]).abs() > UV;
    !differs
}

/// Translate `POINT_*` flags of `Data3D.h` to `ClipFlags` of `Core/Types.hpp`.
fn clip_flags(point_flags: u32) -> u32 {
    const KNOWN: u32 = 0x0FFF_33FF;
    /// `ClipUserStep`. The top bits select one of the `MaterialSection` materials.
    const USER_STEP: u32 = 0x0010_0000;
    const SHINING: u32 = 200;
    const IN_SHADOW: u32 = 201;
    const HALF_LIGHTED: u32 = 202;
    const FULL_LIGHTED: u32 = 203;

    if point_flags & !KNOWN != 0 {
        return vertex::CLIP_ALL;
    }
    // Of each group, the first flag that is set wins.
    let first = |choices: &[(u32, u32)]| {
        choices.iter().find(|(flag, _)| point_flags & flag != 0).map_or(0, |&(_, value)| value)
    };
    let land = first(&[
        (0x1, vertex::LAND_ON),
        (0x2, vertex::LAND_UNDER),
        (0x4, vertex::LAND_ABOVE),
        (0x8, vertex::LAND_KEEP),
    ]);
    let decal = first(&[(0x100, vertex::DECAL_NORMAL), (0x200, vertex::DECAL_VERTICAL)]);
    let light = first(&[
        (0x10, SHINING * USER_STEP),
        (0x40, FULL_LIGHTED * USER_STEP),
        (0x80, HALF_LIGHTED * USER_STEP),
        (0x20, IN_SHADOW * USER_STEP),
    ]);
    let fog = first(&[(0x1000, vertex::FOG_DISABLE), (0x2000, vertex::FOG_SKY)]);
    // The user value is merged into the light bits.
    let user = ((point_flags >> 16) & 0xFF) * USER_STEP;
    vertex::CLIP_ALL | land | decal | light | fog | user
}
