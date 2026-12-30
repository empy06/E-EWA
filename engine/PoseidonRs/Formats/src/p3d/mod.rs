//! P3D models: `engine/Poseidon/Asset/Formats/P3D/{MLODLoader,MLODStructures,ODOLLoader,
//! P3DStructures}.hpp` and `engine/Poseidon/World/Model/{Model,ModelComputation,ModelFlags}.hpp`
//! with `Model.cpp`.
//!
//! MLOD is the editable form: points, normals and faces, plus tagged extra data. ODOL (version
//! 7) is the compiled form with everything precomputed. [`mlod`] and [`odol`] read each into
//! its own structures and convert those to the common [`Model`]. [`Model::compile`] then fills
//! in what is missing.
//!
//! Left out: loading by file name (`std::fs::read` does that), and with it `sourcePath`, which
//! only repeats the caller's argument; members of the C++ `Model`, `Mesh` and `Material` that no
//! code sets or reads (`metadata`, `*LODIndex`, the LOD name strings, `autoCenter`,
//! `Mesh::color`, `Material::roughness` and the like); and the unused helpers `GetLODAtDistance`,
//! `GetHighestLOD`, `extractUniqueMaterialIndices` and `computeBoundingSphere(vertices)`.

pub mod flags;
pub mod mlod;
mod model;
pub mod odol;

pub use model::{
    AnimationFrame, BoundingBox, BoundingSphere, Lod, Material, Mesh, Model, NamedProperty,
    NamedSelection, Polygon, Proxy, Quad, Section, SourceFormat, SpecialLods, Transform, Triangle,
    Vec2, Vec3, Vertex,
};
pub use poseidon_core::ReadError;

type Reader<'a> = poseidon_core::BinaryReader<'a>;
type Result<T> = std::result::Result<T, ReadError>;

fn invalid<T>(message: impl Into<String>) -> Result<T> {
    Err(ReadError::Invalid(message.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/");
        std::fs::read(format!("{dir}{name}")).unwrap()
    }

    fn vehicle() -> Model {
        let mut model = mlod::load(&fixture("mlod/complex_vehicle_mlod.p3d")).unwrap();
        assert!(!model.is_compiled());
        assert!(model.compile());
        model
    }

    /// An MLOD file with one LOD. `points` are at (i, 2i, 3i); every face uses points 0 to 3.
    fn mlod_file(points: i32, faces: &[(&[u8], i32)], tags: &[(&[u8], i32, &[u8])]) -> Vec<u8> {
        let mut file = b"MLOD\x01\x01\0\0\x01\0\0\0SP3X".to_vec();
        let counts = [28, 0, points, 0, faces.len() as i32, 0];
        file.extend(counts.iter().flat_map(|v| v.to_le_bytes()));
        for i in 0..points {
            let i = i as f32;
            file.extend([i, 2.0 * i, 3.0 * i, 0.0].iter().flat_map(|v| v.to_le_bytes()));
        }
        for &(texture, corners) in faces {
            let mut name = texture.to_vec();
            name.resize(32, 0);
            file.extend(name);
            file.extend(corners.to_le_bytes());
            for point in 0..4 {
                file.extend([point, -1, 0, 0].iter().flat_map(|v: &i32| v.to_le_bytes()));
            }
            file.extend([0; 4]);
        }
        file.extend(b"TAGG");
        for (name, size, data) in tags.iter().chain(&[(&b"#EndOfFile#"[..], 0, &[][..])]) {
            let mut name = name.to_vec();
            name.resize(64, 0);
            file.extend(name);
            file.extend(size.to_le_bytes());
            file.extend(*data);
        }
        file.extend(1.0f32.to_le_bytes());
        file
    }

    #[test]
    fn mlod_structures() {
        let file = mlod::File::parse(&fixture("mlod/complex_vehicle_mlod.p3d")).unwrap();
        assert_eq!((file.version_major, file.version_minor, file.padding), (1, 1, 0));
        assert_eq!(file.lods.len(), 3);
        let lod = &file.lods[0];
        assert_eq!((lod.head_size, lod.points.len(), lod.normals.len()), (28, 9, 9));
        assert_eq!(lod.points[8].position, [0.0, 0.0, 1.8]);
        assert_eq!(lod.faces[0].texture, b"data\\synthetic_red.paa");
        assert_eq!(lod.faces.iter().map(|f| f.corner_count).collect::<Vec<_>>(), [4, 4, 3, 3]);
        let names: Vec<_> = lod.selections.iter().map(|s| &s.name[..]).collect();
        assert_eq!(names, [&b"main_body"[..], b"turret_proxy", b"memory_axis"]);
        assert_eq!(lod.selections[1].point_weights, [0, 255, 255, 0, 0, 0, 0, 0, 255]);
        assert_eq!(lod.selections[1].faces, [false, false, false, true]);
        assert_eq!(lod.properties[0].name, b"fixture");
        assert_eq!(lod.properties[0].value, b"synthetic");
        assert_eq!(lod.mass, Some(vec![1.0; 9]));
        assert_eq!(lod.resolution, 1.0);
    }

    #[test]
    fn mlod_model() {
        let model = vehicle();
        assert!(model.is_compiled());
        assert_eq!((model.source_format, model.source_version), (SourceFormat::Mlod, 11));
        assert_eq!(model.lods.len(), 3);
        assert!(model.lods.iter().all(|lod| lod.resolution >= 0.0));
        assert!(model.bounding_sphere.radius > 0.0);

        let mesh = &model.lods[0].mesh;
        assert!(mesh.vertices.len() >= 11);
        assert_eq!((mesh.triangles.len(), mesh.quads.len()), (2, 2));
        let max = mesh.vertices.len() as u32;
        assert!(mesh.triangles.iter().flat_map(|t| t.indices).all(|i| i < max));
        assert_eq!(mesh.materials.len(), 4);
        assert_eq!(mesh.materials[2].name, b"#default#");
        assert!(mesh.materials[2].texture_path.is_empty());
        assert!(!mesh.sections.is_empty());
        assert!(mesh.sections.iter().all(|s| s.triangle_count > 0));
        assert_eq!(mesh.selections.len(), 3);
        assert!(mesh.proxies.is_empty());
        let bounds = mesh.bounding_box;
        assert!((0..3).all(|i| bounds.min[i] < bounds.max[i]));
        assert!(mesh.bounding_sphere.radius > 0.0);
    }

    #[test]
    fn mlod_proxies_come_from_selections() {
        let mut model = mlod::load(&fixture("mlod/animated_marker_mlod.p3d")).unwrap();
        assert!(model.compile());
        let [proxy] = &model.lods[0].mesh.proxies[..] else { panic!("one proxy expected") };
        assert_eq!((&proxy.name[..], proxy.selection_index), (&b"proxy:test_proxy.01"[..], 0));
        assert_eq!(proxy.id, -1);
    }

    #[test]
    fn mlod_with_only_points() {
        let selection: (&[u8], i32, &[u8]) = (b"memory", 2, &[0, 9]);
        let model = mlod::load(&mlod_file(2, &[], &[selection])).unwrap();
        let mesh = &model.lods[0].mesh;
        assert_eq!((mesh.vertices.len(), mesh.triangles.len(), mesh.quads.len()), (2, 0, 0));
        assert_eq!(mesh.vertices[1].position, [1.0, 2.0, 3.0]);
        assert_eq!(mesh.vertices[1].flags, flags::vertex::CLIP_ALL);
        assert_eq!(mesh.selections[0].vertex_indices, [1]);
    }

    #[test]
    fn untextured_faces_use_the_first_material() {
        let file = mlod_file(4, &[(b"a.paa", 3), (b"", 3), (b"", 5), (b"b.paa", 4)], &[]);
        let model = mlod::load(&file).unwrap();
        let mesh = &model.lods[0].mesh;
        assert_eq!(mesh.materials.len(), 3);
        assert_eq!([mesh.triangles[0].material, mesh.triangles[1].material], [0, 0]);
        assert_eq!(mesh.quads[0].material, 2);
        assert_eq!(mesh.quads[0].original_index, 2, "the face with 5 corners is not counted");
        assert_eq!(mesh.vertices.len(), 4, "corners are shared");
        assert_eq!(mesh.triangles[0].indices, [1, 0, 2]);
        assert_eq!(mesh.quads[0].indices, [1, 0, 3, 2]);
    }

    #[test]
    fn auto_center() {
        let mut property = [0; 128];
        property[..10].copy_from_slice(b"autocenter");
        property[64] = b'0';
        let first_vertex = |tags: &[(&[u8], i32, &[u8])]| {
            let mut model = mlod::load(&mlod_file(3, &[(b"", 3)], tags)).unwrap();
            assert!(model.compile());
            model.lods[0].mesh.vertices[0].position
        };
        assert_eq!(first_vertex(&[]), [-1.0, -2.0, -3.0]);
        assert_eq!(first_vertex(&[(b"#Property#", 128, &property)]), [0.0; 3]);

        let mut model = mlod::load(&mlod_file(3, &[(b"", 3)], &[])).unwrap();
        model.lods[0].mesh.and_hints = flags::vertex::LAND_ON;
        model.lods[0].mesh.special = flags::special::ON_SURFACE;
        assert!(model.compile());
        assert_eq!(model.lods[0].mesh.vertices[0].position, [-1.0, 0.0, -3.0]);
    }

    #[test]
    fn mlod_text_without_terminator() {
        let tags: [(&[u8], i32, &[u8]); 2] =
            [(b"#Property#", 0, &[b'x'; 128]), (&[b's'; 64], 1, &[1])];
        let file = mlod::File::parse(&mlod_file(1, &[], &tags)).unwrap();
        assert_eq!(file.lods[0].properties[0].name, [b'x'; 64]);
        assert_eq!(file.lods[0].properties[0].value, [b'x'; 64]);
        assert_eq!(file.lods[0].selections[0].name, [b's'; 64]);
    }

    #[test]
    fn bad_mlod_is_an_error() {
        for name in ["fuzz_shape_lod_oob", "fuzz_shape_serializebin_oob", "fuzz_tagg_oob"] {
            assert!(mlod::load(&fixture(&format!("mlod/{name}.p3d"))).is_err());
        }
        let mut huge = mlod_file(0, &[], &[]);
        huge[24..28].copy_from_slice(&i32::MAX.to_le_bytes());
        assert_eq!(mlod::load(&huge), Err(ReadError::ArrayTooLarge(i32::MAX as u32)));
        // Leads back to itself.
        let endless = mlod_file(0, &[], &[(b"-skipped", -68, &[])]);
        assert!(matches!(mlod::load(&endless), Err(ReadError::Invalid(_))));
        assert!(mlod::load(&fixture("p3d/animated_morph_odol.p3d")).is_err());
    }

    #[test]
    fn odol_model() {
        let data = fixture("p3d/animated_morph_odol.p3d");
        let file = odol::File::parse(&data).unwrap();
        assert_eq!((file.version, file.lods.len()), (7, 1));
        assert_eq!(file.lods[0].uvs[2], [1.0, 1.0]);
        assert_eq!(file.lods[0].selections[0].face_weights, [255]);

        let mut model = odol::load(&data).unwrap();
        assert_eq!((model.source_format, model.source_version), (SourceFormat::Odol, 7));
        assert_eq!(model.special_lods, SpecialLods::default());
        assert!(model.allow_animation && !model.auto_center);
        let mesh = &model.lods[0].mesh;
        assert_eq!((mesh.vertices.len(), mesh.triangles.len(), mesh.quads.len()), (4, 0, 1));
        assert_eq!(mesh.quads[0].material, u32::MAX);
        assert_eq!(mesh.vertex_edges, [0, 1, 2, 3]);
        assert_eq!(mesh.selections[0].name, b"synthetic_panel");
        assert_eq!(mesh.selections[0].vertex_indices, [0, 1, 2, 3]);
        assert_eq!(mesh.frames.len(), 3);
        assert_eq!(mesh.frames[1].time, 0.5);
        assert_eq!(mesh.frames[1].positions[0][1], 0.45);
        assert_eq!(mesh.frames[1].positions[1][1], -0.35);

        let before = model.lods[0].mesh.vertices.clone();
        assert!(model.compile() && model.is_compiled());
        assert_eq!(model.lods[0].mesh.vertices, before, "already centered");
        assert!(model.lods[0].mesh.bounding_sphere.radius > 0.0);
    }

    #[test]
    fn bad_odol_is_an_error() {
        let words = |words: [u32; 3]| words.iter().flat_map(|v| v.to_le_bytes()).collect();
        let load = |rest: Vec<u8>| odol::load(&[b"ODOL".to_vec(), rest].concat());
        assert_eq!(load(words([7, 1, 0x0800_0000])), Err(ReadError::ArrayTooLarge(0x0800_0000)));
        assert!(matches!(load(words([8, 1, 0])), Err(ReadError::Invalid(_))));
        assert!(matches!(load(words([7, 0, 0])), Err(ReadError::Invalid(_))));
        assert!(matches!(load(words([7, 101, 0])), Err(ReadError::Invalid(_))));
        let data = fixture("p3d/animated_morph_odol.p3d");
        assert!((0..data.len()).all(|n| odol::load(&data[..n]).is_err()));
    }

    #[test]
    fn compile_stops_at_a_bad_index() {
        let mut model = vehicle();
        model.lods[0].mesh.triangles[0].indices[2] = 1000;
        assert!(!model.compile());
        model.lods.clear();
        assert!(!model.compile() && !model.is_compiled());
    }
}
