use std::fs;
use std::path::PathBuf;

use super::cache::{self, StoredProgram, StoredPrograms};
use super::*;
use crate::gl::{fake, names};
use crate::light::Material;

/// A folder of its own for each test, which goes away with it.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("gl33-{test}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// How the engine writes it.
    fn name(&self) -> Vec<u8> {
        format!("{}/", self.0.display()).into_bytes()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn count(calls: &[String], name: &str) -> usize {
    calls.iter().filter(|call| call.split(' ').next() == Some(name)).count()
}

fn started(folder: &Folder) -> (Shaders, Device, std::rc::Rc<fake::Calls>) {
    let (device, calls) = fake::device();
    let mut shaders = Shaders::default();
    shaders.init_vertex_shaders(&device);
    shaders.init_pixel_shaders(&device, &folder.name(), Color::WHITE);
    (shaders, device, calls)
}

#[test]
fn every_text_is_found() {
    let names = "vsScreen vsTransform vsShadow psNormal psDetail psGrass psWater psFlat psShadow \
                 vsGamma psGamma";
    for name in names.split_whitespace() {
        let text = source::text(name);
        assert!(text.starts_with("#version 330 core\n"), "{name}");
        assert!(text.ends_with("}\n") && text.contains("void main()"), "{name}");
        assert_eq!(text.matches("#version").count(), 1, "{name}");
    }
    assert_eq!(source::text("psNothing"), "");
}

#[test]
fn program_file() {
    let program = |format, data: &[u8]| StoredProgram { format, data: data.into() };
    let programs = StoredPrograms::from([(1, program(7, b"abc")), (0x0201_0105, program(8, b""))]);
    let file = cache::write(5, &programs);
    assert_eq!(&file[..20], b"HCHS\x01\0\0\0\x05\0\0\0\0\0\0\0\x02\0\0\0");
    assert_eq!(&file[20..35], b"\x01\0\0\0\x07\0\0\0\x03\0\0\0abc");

    let read = |file: &[u8], hash| {
        let mut programs = StoredPrograms::new();
        (cache::read(&mut &file[..], hash, &mut programs), programs)
    };
    assert_eq!(read(&file, 5), (true, programs));
    assert_eq!(read(&file, 6), (false, StoredPrograms::new()));
    assert_eq!(read(&file[..10], 5), (false, StoredPrograms::new()));
    // The first program is kept.
    let (is_good, rest) = read(&file[..file.len() - 1], 5);
    assert!(!is_good && rest.len() == 1);
    let mut too_large = file.clone();
    too_large[28..32].copy_from_slice(&0x0100_0001u32.to_le_bytes());
    assert_eq!(read(&too_large, 5), (false, StoredPrograms::new()));
}

#[test]
fn hash_is_fnv() {
    assert_eq!(cache::hash([]), 0xcbf2_9ce4_8422_2325);
    assert_eq!(cache::hash(["foo", "bar"]), 0x8594_4171_f739_67e8);
}

#[test]
fn programs_come_from_the_file_the_second_time() {
    let folder = Folder::new("second");
    let first = started(&folder).2.take();
    // One program for each vertex shader, with and without shine, day and night, pixel shader.
    assert_eq!((count(&first, "link_program"), count(&first, "compile_shader")), (72, 9));
    let second = started(&folder).2.take();
    assert_eq!((count(&second, "link_program"), count(&second, "compile_shader")), (0, 3));
    assert_eq!(count(&second, "program_binary"), 72);
}

#[test]
fn failures_are_logged() {
    let folder = Folder::new("failures");
    let (device, calls) = fake::device();
    calls.integers.borrow_mut().insert(names::COMPILE_STATUS, [0; 4]);
    let mut shaders = Shaders::default();
    shaders.init_vertex_shaders(&device);
    shaders.init_pixel_shaders(&device, &folder.name(), Color::WHITE);
    assert_eq!(calls.log.borrow()[0], "Error: GL33: Shader compile error [vsScreen]: shader log");
    let calls = calls.take();
    assert_eq!((count(&calls, "delete_shader"), count(&calls, "create_program")), (3, 0));
    assert_eq!(count(&calls, "use_program"), 0);
    assert!(!folder.0.join("gl33_shaders.bin").exists());
}

#[test]
fn overrides() {
    let folder = Folder::new("overrides");
    fs::write(folder.0.join("vsShadow.glsl"), b"\xffabc\0def").unwrap();
    let (device, calls) = fake::device();
    let mut shaders = Shaders::default();
    shaders.set_overrides(&device, &folder.name());
    shaders.init_vertex_shaders(&device);
    let calls = calls.take();
    let sizes: Vec<_> = calls.iter().filter(|call| call.starts_with("shader_source")).collect();
    assert_eq!(sizes[2], "shader_source 3 4 bytes");
    assert_eq!(*sizes[0], format!("shader_source 1 {} bytes", source::text("vsScreen").len()));
}

#[test]
fn selection() {
    let folder = Folder::new("selection");
    let (mut shaders, mut device, calls) = started(&folder);
    calls.take();
    shaders.select_vertex_shader(&mut device, VertexShader::Screen, 5, None);
    let normal = calls.take();
    assert_eq!((&*normal[0], normal.len()), ("bind_vertex_array 5", 2));
    shaders.select_vertex_shader(&mut device, VertexShader::Screen, 5, None);
    shaders.select_pixel_shader(&device, PixelShader::Normal, None);
    assert!(calls.take().is_empty());

    // The direction of the sun is only for water.
    shaders.select_pixel_shader(&device, PixelShader::Water, Some(Vector3::UP));
    assert_eq!(count(&calls.take(), "buffer_sub_data"), 1);
    shaders.select_pixel_shader(&device, PixelShader::Detail, Some(Vector3::ASIDE));
    shaders.select_pixel_shader(&device, PixelShader::Water, None);
    assert_eq!(count(&calls.take(), "buffer_sub_data"), 0);
}

#[test]
fn grass_is_uploaded_when_it_is_used() {
    let folder = Folder::new("grass");
    let (mut shaders, device, calls) = started(&folder);
    calls.take();
    shaders.set_grass(&device, [0.5, 0.25, 0.0, 0.0]);
    assert!(calls.take().is_empty());
    shaders.select_pixel_shader(&device, PixelShader::Grass, None);
    assert_eq!(count(&calls.take(), "buffer_sub_data"), 2);
    shaders.set_grass(&device, [0.5005, 0.25, 0.0, 0.0]);
    assert!(calls.take().is_empty());
    shaders.set_grass(&device, [0.6, 0.25, 0.0, 0.0]);
    assert_eq!(count(&calls.take(), "buffer_sub_data"), 1);
}

#[test]
fn pixel_constants_are_uploaded_if_they_have_changed() {
    let folder = Folder::new("constants");
    let (mut shaders, device, calls) = started(&folder);
    calls.take();
    let gl = &*device.gl;
    let constants = &mut shaders.constants;
    constants.set_pixel(gl, pixel_slot::ALPHA_REF, &[0.0; 4]);
    assert!(calls.take().is_empty());
    // Other bits, even though it is the same number.
    constants.set_pixel(gl, pixel_slot::ALPHA_REF, &[-0.0, 0.0, 0.0, 0.0]);
    assert_eq!(count(&calls.take(), "buffer_sub_data"), 1);
    constants.set_pixel(gl, usize::MAX, &[1.0; 4]);
    constants.set_pixel(gl, 27, &[1.0; 4]);
    assert!(calls.take().is_empty());
    // A new buffer is empty.
    shaders.deinit_pixel_shaders(&device);
    shaders.init_pixel_shaders(&device, &folder.name(), Color::WHITE);
    assert_eq!(count(&calls.take(), "buffer_sub_data"), 1);
}

#[test]
fn night_eye() {
    let folder = Folder::new("night");
    let (mut shaders, device, calls) = started(&folder);
    calls.take();
    assert!(!shaders.night_eye_changes(0.005) && shaders.night_eye_changes(0.5));
    shaders.set_night_eye(&device, 0.5, None);
    assert_eq!(shaders.selected().time, Time::Night);
    let calls = calls.take();
    assert_eq!((count(&calls, "use_program"), count(&calls, "buffer_sub_data")), (1, 1));
}

#[test]
fn a_material_is_set_once() {
    let folder = Folder::new("material");
    let (mut shaders, device, _calls) = started(&folder);
    let material = Material { specular_power: 10, ..Material::normal(Color::WHITE) };
    let light = MaterialLight {
        diffuse: Color::WHITE,
        ambient: Color::BLACK,
        night: 0.0,
        camera: [0.0; 3],
    };
    let key = MaterialKey { without_sun: false, lamps: 3 };
    assert!(!shaders.is_material_set(&material, key));
    shaders.set_material(&device, &material, key, &[], &light, None);
    assert!(shaders.is_material_set(&material, key));
    assert_eq!(shaders.selected().specular, Specular::With);
    assert!(!shaders.is_material_set(&material, MaterialKey { without_sun: true, ..key }));
    assert!(!shaders.is_material_set(&material, MaterialKey { lamps: 4, ..key }));
    shaders.forget_material();
    assert!(!shaders.is_material_set(&material, key));
    shaders.start_material();
    let black = Material { specular_power: 10, ..Material::normal(Color::BLACK) };
    assert!(shaders.is_material_set(&black, key));
}

#[test]
fn gamma_that_cannot_be_made_is_not_tried_again() {
    let folder = Folder::new("gamma");
    let (mut shaders, mut device, calls) = started(&folder);
    calls.take();
    assert!(!shaders.apply_gamma(&mut device, 1.0, [640, 480], 1));
    assert!(!shaders.apply_gamma(&mut device, 2.0, [0, 480], 1));
    assert!(calls.take().is_empty());
    assert!(shaders.apply_gamma(&mut device, 2.0, [640, 480], 1));
    assert_eq!(shaders.selected().pixel, None);
    let first = calls.take();
    assert_eq!((count(&first, "link_program"), count(&first, "tex_image_2d")), (1, 1));
    assert!(shaders.apply_gamma(&mut device, 2.0, [640, 480], 1));
    let second = calls.take();
    assert_eq!((count(&second, "link_program"), count(&second, "tex_image_2d")), (0, 0));

    shaders.gamma.destroy(&mut device);
    calls.integers.borrow_mut().insert(names::LINK_STATUS, [0; 4]);
    calls.take();
    assert!(!shaders.apply_gamma(&mut device, 2.0, [640, 480], 1));
    assert_eq!(count(&calls.take(), "delete_shader"), 2);
    assert!(!shaders.apply_gamma(&mut device, 2.0, [640, 480], 1));
    assert!(calls.take().is_empty());
}

#[test]
fn frame_without_fog_range() {
    let view = View {
        inverse: [[1.0; 3]; 4],
        projection: [[1.0; 3]; 4],
        camera: Vector3::UP,
        size: [640, 480],
        fog_start: 5.0,
        fog_end: 5.0,
        fog_color: Color::WHITE,
        sun_direction: Vector3::FORWARD,
        sun_enabled: true,
    };
    let frame = FrameState::new(&view);
    assert_eq!(frame.fog, [5.0, 0.0, 1.0, 0.0]);
    assert_eq!((frame.view[0], frame.view[3]), ([1.0, 1.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]));
    let frame = FrameState::new(&View { fog_end: 7.0, ..view });
    assert_eq!(frame.fog, [5.0, 0.5, 1.0, 0.0]);
}
