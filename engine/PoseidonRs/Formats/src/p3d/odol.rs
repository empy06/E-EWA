//! Compiled models: `P3DStructures.hpp` and `ODOLLoader.hpp`.

use super::model::{self, Material, Mesh, Model, Polygon, SourceFormat, SpecialLods, Vertex};
use super::{
    invalid, AnimationFrame, BoundingBox, NamedProperty, ReadError, Reader, Result, Vec2, Vec3,
};

/// A model file as stored, before conversion to a [`Model`].
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub version: u32,
    pub lods: Vec<Lod>,
    /// One per LOD.
    pub resolutions: Vec<f32>,
    pub special: i32,
    pub bounding_radius: f32,
    pub geometry_radius: f32,
    pub remarks: i32,
    pub and_hints: i32,
    pub or_hints: i32,
    pub aiming_center: Vec3,
    pub color: u32,
    pub color_top: u32,
    pub view_density: f32,
    pub bounding_box: BoundingBox,
    pub bounding_center: Vec3,
    pub geometry_center: Vec3,
    pub center_of_mass: Vec3,
    pub inv_inertia: [f32; 9],
    pub auto_center: bool,
    pub lock_auto_center: bool,
    pub can_occlude: bool,
    pub can_be_occluded: bool,
    pub allow_animation: bool,
    pub map_type: i8,
    pub mass_array: Vec<f32>,
    pub mass: f32,
    pub inv_mass: f32,
    pub armor: f32,
    pub inv_armor: f32,
    pub special_lods: SpecialLods,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lod {
    /// The vertex table: four arrays that may differ in length.
    pub clip_flags: Vec<u32>,
    pub uvs: Vec<Vec2>,
    pub points: Vec<Vec3>,
    pub normals: Vec<Vec3>,

    pub or_hints: i32,
    pub and_hints: i32,
    pub bounding_box: BoundingBox,
    pub center: Vec3,
    pub radius: f32,

    pub textures: Vec<Vec<u8>>,
    pub mlod_edges: Vec<u16>,
    pub vertex_edges: Vec<u16>,
    pub offset_to_sections: u32,
    pub faces: Vec<Face>,
    pub sections: Vec<Section>,
    pub selections: Vec<NamedSelection>,
    pub properties: Vec<NamedProperty>,
    pub frames: Vec<AnimationFrame>,
    pub color_top: u32,
    pub color: u32,
    pub special: u32,
    pub proxies: Vec<Proxy>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub flags: u32,
    /// Index into [`Lod::textures`]; negative for none.
    pub texture: i16,
    pub vertices: Vec<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    /// Range of byte offsets into the engine's face stream.
    pub begin: u32,
    pub end: u32,
    pub material: i32,
    pub texture: i16,
    pub special: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedSelection {
    pub name: Vec<u8>,
    pub faces: Vec<u16>,
    pub face_weights: Vec<u8>,
    pub face_offsets: Vec<u32>,
    pub needs_sections: bool,
    pub sections: Vec<u32>,
    pub vertices: Vec<u16>,
    pub vertex_weights: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Proxy {
    pub name: Vec<u8>,
    /// Aside, up, direction, position.
    pub transform: [Vec3; 4],
    pub sequence_id: u32,
    pub selection_index: u32,
}

/// `ODOLLoader::loadFromBuffer`.
pub fn load(data: &[u8]) -> Result<Model> {
    Ok(File::parse(data)?.into_model())
}

/// Each element takes at least one byte, so a larger count than bytes left is an error.
///
/// DIVERGENCE: C++ then reserves memory for all elements. The engine's allocator returns null
/// from 256 MiB up, and C++ writes to it. Here only the elements that are read take memory.
fn list_count(r: &mut Reader<'_>) -> Result<u32> {
    let count: u32 = r.read()?;
    if count as usize > r.remaining() {
        return Err(ReadError::ArrayTooLarge(count));
    }
    Ok(count)
}

fn list<'a, T>(r: &mut Reader<'a>, item: impl Fn(&mut Reader<'a>) -> Result<T>) -> Result<Vec<T>> {
    let count = list_count(r)?;
    (0..count).map(|_| item(r)).collect()
}

impl File {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let r = &mut Reader::new(data);
        let signature: [u8; 4] = r.read()?;
        let version = r.read()?;
        let lod_count: u32 = r.read()?;
        if signature != *b"ODOL" {
            return invalid("not an ODOL file");
        }
        if version != 7 {
            return invalid(format!("unsupported ODOL version {version}"));
        }
        if !(1..=100).contains(&lod_count) {
            return invalid(format!("invalid LOD count {lod_count}"));
        }
        // Struct fields are evaluated, and so read, in the order written.
        Ok(Self {
            version,
            lods: (0..lod_count).map(|_| Lod::read(r)).collect::<Result<_>>()?,
            resolutions: (0..lod_count).map(|_| r.read()).collect::<Result<_>>()?,
            special: r.read()?,
            bounding_radius: r.read()?,
            geometry_radius: r.read()?,
            remarks: r.read()?,
            and_hints: r.read()?,
            or_hints: r.read()?,
            aiming_center: r.read()?,
            color: r.read()?,
            color_top: r.read()?,
            view_density: r.read()?,
            bounding_box: BoundingBox { min: r.read()?, max: r.read()? },
            bounding_center: r.read()?,
            geometry_center: r.read()?,
            center_of_mass: r.read()?,
            inv_inertia: r.read()?,
            auto_center: r.read()?,
            lock_auto_center: r.read()?,
            can_occlude: r.read()?,
            can_be_occluded: r.read()?,
            allow_animation: r.read()?,
            map_type: r.read()?,
            mass_array: r.compressed_array()?,
            mass: r.read()?,
            inv_mass: r.read()?,
            armor: r.read()?,
            inv_armor: r.read()?,
            special_lods: SpecialLods {
                memory: r.read()?,
                geometry: r.read()?,
                geometry_fire: r.read()?,
                geometry_view: r.read()?,
                geometry_view_pilot: r.read()?,
                geometry_view_gunner: r.read()?,
                geometry_view_commander: r.read()?,
                geometry_view_cargo: r.read()?,
                land_contact: r.read()?,
                roadway: r.read()?,
                paths: r.read()?,
                hitpoints: r.read()?,
            },
        })
    }

    /// Selection face weights and faces that are neither triangles nor quads are dropped.
    pub fn into_model(self) -> Model {
        let lods = self
            .lods
            .into_iter()
            .zip(self.resolutions)
            .map(|(lod, resolution)| model::Lod { resolution, mesh: lod.into_mesh() })
            .collect();
        let mut model = Model::new(SourceFormat::Odol, self.version, lods);
        model.bounding_box = self.bounding_box;
        model.bounding_sphere.radius = self.bounding_radius;
        model.geometry_radius = self.geometry_radius;
        model.bounding_center = self.bounding_center;
        model.geometry_center = self.geometry_center;
        model.aiming_center = self.aiming_center;
        model.mass = self.mass;
        model.inv_mass = self.inv_mass;
        model.armor = self.armor;
        model.inv_armor = self.inv_armor;
        model.center_of_mass = self.center_of_mass;
        model.inv_inertia = self.inv_inertia;
        model.mass_array = self.mass_array;
        model.and_hints = self.and_hints as u32;
        model.or_hints = self.or_hints as u32;
        model.can_occlude = self.can_occlude;
        model.can_be_occluded = self.can_be_occluded;
        model.allow_animation = self.allow_animation;
        model.lock_auto_center = self.lock_auto_center;
        model.auto_center = self.auto_center;
        model.map_type = self.map_type as u32;
        model.special_lods = self.special_lods;
        model.color = self.color;
        model.color_top = self.color_top;
        model.view_density = self.view_density;
        model.special = self.special as f32;
        model.remarks = self.remarks;
        model
    }
}

impl Lod {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        let clip_flags = r.compressed_array()?;
        let uvs = r.compressed_array()?;
        let points = r.array()?;
        let normals = r.array()?;
        let or_hints = r.read()?;
        let and_hints = r.read()?;
        let bounding_box = BoundingBox { min: r.read()?, max: r.read()? };
        let center = r.read()?;
        let radius = r.read()?;
        let textures = list(r, Reader::asciiz)?;
        let mlod_edges = r.compressed_array()?;
        let vertex_edges = r.compressed_array()?;
        // The face count is checked before the offset that follows it is read.
        let face_count = list_count(r)?;
        let offset_to_sections = r.read()?;
        let faces = (0..face_count).map(|_| Face::read(r)).collect::<Result<_>>()?;
        Ok(Self {
            clip_flags,
            uvs,
            points,
            normals,
            or_hints,
            and_hints,
            bounding_box,
            center,
            radius,
            textures,
            mlod_edges,
            vertex_edges,
            offset_to_sections,
            faces,
            sections: list(r, Section::read)?,
            selections: list(r, NamedSelection::read)?,
            properties: list(r, |r| Ok(NamedProperty { name: r.asciiz()?, value: r.asciiz()? }))?,
            frames: list(r, |r| {
                Ok(AnimationFrame { time: r.read()?, positions: list(r, Reader::read)? })
            })?,
            color_top: r.read()?,
            color: r.read()?,
            special: r.read()?,
            proxies: list(r, Proxy::read)?,
        })
    }

    fn into_mesh(self) -> Mesh {
        let vertices = self
            .points
            .iter()
            .enumerate()
            .map(|(i, &position)| Vertex {
                position,
                normal: self.normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]),
                uv: self.uvs.get(i).copied().unwrap_or_default(),
                flags: self.clip_flags.get(i).copied().unwrap_or(0),
            })
            .collect();

        let mut triangles = Vec::new();
        let mut quads = Vec::new();
        for (i, face) in self.faces.iter().enumerate() {
            match face.vertices[..] {
                [a, b, c] => triangles.push(face.polygon([a, b, c], i)),
                [a, b, c, d] => quads.push(face.polygon([a, b, c, d], i)),
                _ => {}
            }
        }

        let transform = |[aside, up, dir, pos]: [Vec3; 4]| {
            let rows = [aside, up, dir];
            std::array::from_fn(|i| [rows[i][0], rows[i][1], rows[i][2], pos[i]])
        };
        let widen = |indices: Vec<u16>| indices.into_iter().map(u32::from).collect();

        Mesh {
            vertices,
            triangles,
            quads,
            materials: self
                .textures
                .into_iter()
                .map(|path| Material { name: path.clone(), texture_path: path })
                .collect(),
            selections: self
                .selections
                .into_iter()
                .map(|s| model::NamedSelection {
                    name: s.name,
                    vertex_indices: widen(s.vertices),
                    vertex_weights: s.vertex_weights,
                    triangle_indices: widen(s.faces),
                    face_selection_offsets: s.face_offsets,
                    section_indices: s.sections,
                    needs_sections: s.needs_sections,
                })
                .collect(),
            properties: self.properties,
            proxies: self
                .proxies
                .into_iter()
                .map(|p| model::Proxy {
                    name: p.name,
                    transform: transform(p.transform),
                    selection_index: p.selection_index,
                    id: p.sequence_id as i32,
                })
                .collect(),
            sections: self
                .sections
                .iter()
                .map(|s| model::Section {
                    material: material_index(s.texture),
                    start_triangle: s.begin,
                    triangle_count: s.end.wrapping_sub(s.begin),
                    hints: s.special as u32,
                    special_material: s.material,
                })
                .collect(),
            mlod_edges: self.mlod_edges,
            vertex_edges: self.vertex_edges,
            frames: self.frames,
            bounding_box: self.bounding_box,
            center: self.center,
            radius: self.radius,
            or_hints: self.or_hints as u32,
            and_hints: self.and_hints as u32,
            special: self.special,
            // As in C++: the "top" colour becomes the icon colour.
            icon_color: self.color_top,
            selected_color: self.color,
            ..Mesh::default()
        }
    }
}

fn material_index(texture: i16) -> u32 {
    u32::try_from(texture).unwrap_or(u32::MAX)
}

impl Face {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        let flags = r.read()?;
        let texture = r.read()?;
        let count: u8 = r.read()?;
        let vertices = (0..count).map(|_| r.read()).collect::<Result<_>>()?;
        Ok(Self { flags, texture, vertices })
    }

    fn polygon<const N: usize>(&self, vertices: [u16; N], index: usize) -> Polygon<N> {
        Polygon {
            indices: vertices.map(u32::from),
            material: material_index(self.texture),
            flags: self.flags,
            original_index: index as u32,
        }
    }
}

impl Section {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            begin: r.read()?,
            end: r.read()?,
            material: r.read()?,
            texture: r.read()?,
            special: r.read()?,
        })
    }
}

impl NamedSelection {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            name: r.asciiz()?,
            faces: r.compressed_array()?,
            face_weights: r.compressed_array()?,
            face_offsets: r.compressed_array()?,
            needs_sections: r.read()?,
            sections: r.compressed_array()?,
            vertices: r.compressed_array()?,
            vertex_weights: r.compressed_array()?,
        })
    }
}

impl Proxy {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            name: r.asciiz()?,
            transform: r.read()?,
            sequence_id: r.read()?,
            selection_index: r.read()?,
        })
    }
}
