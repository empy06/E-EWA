use std::rc::Rc;

use super::*;
use crate::clip_2d::Rect2d;
use crate::color::{Color, PackedColor};
use crate::gl::fake::{device, Calls};
use crate::mesh::ScreenVertex;
use crate::pass::{Backend as Flags, LegacySpec};

const WINDOW: [i32; 2] = [640, 480];
const EVERYWHERE: Rect2d = Rect2d { x: 0.0, y: 0.0, w: 640.0, h: 480.0 };
const WORLD: crate::matrix::Transform =
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [5.0, 6.0, 7.0]];

struct Game {
    backend: Backend,
    calls: Rc<Calls>,
    crop: Crop,
    draw_calls: u32,
    loaded: Vec<SecondTexture>,
}

impl Host for Game {
    fn backend(&mut self) -> &mut Backend {
        &mut self.backend
    }
    fn settings(&mut self) -> Settings {
        Settings { size: WINDOW, is_multitexturing: true, ..Default::default() }
    }
    fn scene(&mut self) -> Option<Scene> {
        Some(Scene { view: Default::default(), shadows: None })
    }
    fn crop(&mut self) -> Crop {
        self.crop
    }
    fn second_texture(&mut self, kind: SecondTexture) -> Option<TextureId> {
        self.loaded.push(kind);
        None
    }
    fn count_draw(&mut self) {
        self.draw_calls += 1;
    }
}

fn game() -> Game {
    let (device, calls) = device();
    let crop = Crop { window: WINDOW, left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };
    let mut game =
        Game { backend: Backend::new(device), calls, crop, draw_calls: 0, loaded: Vec::new() };
    game.backend.make_white();
    game.backend.make_queue_buffers();
    game.backend.start_state(WINDOW);
    start_passes(&mut game);
    game.calls.take();
    game
}

impl Game {
    /// The calls since the last time that start with one of `names`.
    fn calls(&self, names: &[&str]) -> Vec<String> {
        let mut calls = self.calls.take();
        calls.retain(|call| names.iter().any(|name| call.split(' ').next() == Some(name)));
        calls
    }
}

fn picture(texture: TextureId) -> Picture {
    Picture { texture: Some(texture), ..Default::default() }
}

fn triangle(game: &mut Game, picture: &Picture) {
    add_vertices(game, &[ScreenVertex::default(); 3]);
    prepare_triangles(game, picture);
    queue_fan(game, &[0, 1, 2]);
}

const DRAWS: &[&str] = &["buffer_sub_indices", "draw_elements", "draw_elements_instanced"];

#[test]
fn triangles_with_the_same_texture_are_one_draw() {
    let mut game = game();
    set_reorder(&mut game, true);
    for texture in [1, 2, 1] {
        triangle(&mut game, &picture(texture));
    }
    assert!(game.calls(DRAWS).is_empty());
    flush_queues(&mut game, true);
    assert_eq!(
        game.calls(DRAWS),
        [
            "buffer_sub_indices 34963 0 [0, 1, 2, 6, 7, 8]",
            "draw_elements 4 6 5123 0",
            "buffer_sub_indices 34963 12 [3, 4, 5]",
            "draw_elements 4 3 5123 12"
        ]
    );
    assert_eq!((game.draw_calls, game.backend.draw.record.draws().len()), (2, 2));
    let counts = game.backend.draw.record.take_counts();
    let expected =
        Counts { vertex_calls: 3, vertices: 9, fans: 3, fan_indices: 9, ..Default::default() };
    assert_eq!(counts, expected);
    assert_eq!(game.backend.draw.record.take_counts(), Counts::default());
}

#[test]
fn what_is_transparent_is_drawn_in_order() {
    let mut game = game();
    set_reorder(&mut game, true);
    triangle(&mut game, &picture(1));
    triangle(&mut game, &Picture { is_alpha: true, ..picture(2) });
    // The first one can be seen through the second one.
    assert_eq!(
        game.calls(DRAWS),
        ["buffer_sub_indices 34963 0 [0, 1, 2]", "draw_elements 4 3 5123 0"]
    );
    triangle(&mut game, &Picture { is_alpha: true, ..picture(3) });
    assert_eq!(game.calls(DRAWS).len(), 2);
    set_reorder(&mut game, false);
    assert_eq!(game.calls(DRAWS).len(), 2);
    set_reorder(&mut game, false);
    assert!(game.calls(DRAWS).is_empty());
}

#[test]
fn queues_and_buffers_that_are_full() {
    let mut game = game();
    set_reorder(&mut game, true);
    for texture in 0..32 {
        triangle(&mut game, &picture(texture));
    }
    // There is no queue for the last one, so that of the first one was drawn.
    assert_eq!(game.calls(DRAWS)[0], "buffer_sub_indices 34963 0 [0, 1, 2]");
    flush_queues(&mut game, false);
    assert_eq!(game.draw_calls, 32);

    prepare_triangles(&mut game, &picture(0));
    for _ in 0..683 {
        queue_fan(&mut game, &[0, 1, 2]);
    }
    assert_eq!(game.draw_calls, 33);
    game.calls.take();
    let many = vec![ScreenVertex::default(); 32768];
    add_vertices(&mut game, &many);
    let calls = game.calls(&["draw_elements", "buffer_room"]);
    assert_eq!(calls, ["draw_elements 4 3 5123 4284", "buffer_room 34962 1310720 35048"]);
    add_vertices(&mut game, &[many, vec![ScreenVertex::default()]].concat());
    assert_eq!(game.calls.log.take(), ["Error: Needed 32769 vertices, 32768 available"]);
}

#[test]
fn strange_polygons() {
    let mut game = game();
    // Nothing was chosen yet.
    queue_fan(&mut game, &[0, 1, 2]);
    flush_queues(&mut game, false);
    assert!(game.calls(DRAWS).is_empty());

    triangle(&mut game, &picture(1));
    queue_fan(&mut game, &[]);
    queue_fan(&mut game, &[0, 1]);
    queue_fan(&mut game, &[4, 5, 6, 7, -1]);
    flush_queues(&mut game, false);
    assert_eq!(
        game.calls(DRAWS)[0],
        "buffer_sub_indices 34963 0 [0, 1, 2, 4, 5, 6, 4, 6, 7, 4, 7, 65535]"
    );

    let corner = Vertex2d { x: 1.0, y: 1.0, ..Default::default() };
    let draw =
        |game: &mut _, count| draw_poly(game, &picture(1), &vec![corner; count], &EVERYWHERE, None);
    draw(&mut game, 0);
    draw(&mut game, 4);
    draw(&mut game, 1);
    flush_queues(&mut game, false);
    assert_eq!(game.calls(DRAWS)[1], "draw_elements 4 3 5123 24");
    draw(&mut game, 40);
    flush_queues(&mut game, false);
    assert_eq!(game.calls(DRAWS)[1], "draw_elements 4 90 5123 30");
    draw(&mut game, 1);
    flush_queues(&mut game, false);
    assert!(game.calls(DRAWS).is_empty());
}

#[test]
fn polygons_are_cut() {
    let mut game = game();
    let corner = |x, y| Vertex2d { x, y, ..Default::default() };
    let corners = [corner(-10.0, 10.0), corner(10.0, 10.0), corner(10.0, 30.0)];
    draw_poly(&mut game, &picture(1), &corners, &EVERYWHERE, Some([100.0, 0.0]));
    flush_queues(&mut game, false);
    let vertices = game.calls(&["buffer_sub_vertices"]);
    assert_eq!(
        vertices,
        ["buffer_sub_vertices 34962 0 [(100.0, 20.0, 0.5, \"0\"), (100.0, 10.0, 0.5, \"0\"), \
          (110.0, 10.0, 0.5, \"0\"), (110.0, 30.0, 0.5, \"0\")]"]
    );
    let outside = Rect2d { x: 20.0, ..EVERYWHERE };
    draw_poly(&mut game, &picture(1), &corners, &outside, None);
    flush_queues(&mut game, false);
    assert!(game.calls(DRAWS).is_empty());

    // Without an offset, -0 stays.
    draw_poly(&mut game, &picture(1), &[corner(-0.0, 1.0); 3], &EVERYWHERE, None);
    flush_queues(&mut game, false);
    assert!(game.calls(&["buffer_sub_vertices"])[0].contains("(-0.0, 1.0"));
}

#[test]
fn points_share_their_light() {
    let mut game = game();
    let mut point = ScreenVertex { color: PackedColor(0x0700_1122), ..Default::default() };
    point.position.x = 3.25;
    point.position.y = 6.0;
    let visible = ScreenVertex { color: PackedColor(0x8000_1122), ..point };
    prepare_triangles(&mut game, &Picture::default());
    draw_point(&mut game, &point);
    assert_eq!(game.backend.draw.record.take_counts().vertices, 0);
    // Like in C++, a point is lost if its vertices start the buffer again: that frees the queue.
    draw_point(&mut game, &visible);
    flush_queues(&mut game, false);
    assert!(game.calls(DRAWS).is_empty());
    prepare_triangles(&mut game, &Picture::default());
    draw_point(&mut game, &visible);
    flush_queues(&mut game, false);
    assert_eq!(
        game.calls(&["buffer_sub_vertices"]),
        ["buffer_sub_vertices 34962 0 [(3.5, 6.5, 0.0, \"60001122\"), \
          (5.5, 6.5, 0.0, \"20001122\"), (5.5, 8.5, 0.0, \"1122\"), (3.5, 8.5, 0.0, \"1122\"), \
          (3.5, 6.5, 0.0, \"60001122\"), (5.5, 6.5, 0.0, \"20001122\"), \
          (5.5, 8.5, 0.0, \"1122\"), (3.5, 8.5, 0.0, \"1122\")]"]
    );
}

fn spec(backend: Flags) -> LegacySpec {
    LegacySpec { backend, ..Default::default() }
}

#[test]
fn state_is_only_set_if_it_changes() {
    let mut game = game();
    prepare_mesh(&mut game, &WORLD, LegacySpec::default(), None);
    prepare_section(&mut game, None, LegacySpec::default());
    game.calls.take();
    prepare_section(&mut game, None, LegacySpec::default());
    assert!(game.calls(&["depth_func", "bind_sampler", "bind_texture"]).is_empty());
    game.backend.draw.state.set_flat(true);
    prepare_section(&mut game, None, LegacySpec::default());
    assert_eq!(game.calls(&["depth_func", "bind_sampler"]).len(), 2);

    // White, because the game has no such texture. It is only asked for once.
    let detail = spec(Flags::DETAIL_TEXTURE);
    prepare_section(&mut game, None, detail);
    prepare_section(&mut game, None, detail);
    assert_eq!(game.loaded, [SecondTexture::Detail]);
    assert_eq!(game.backend.draw.state.second_handle, game.backend.draw.state.white());
}

#[test]
fn a_mesh_after_a_queue_gets_its_own_array() {
    let mut game = game();
    prepare_mesh(&mut game, &WORLD, LegacySpec::default(), None);
    prepare_section(&mut game, None, LegacySpec::default());
    triangle(&mut game, &picture(1));
    flush_queues(&mut game, false);
    let screen = format!("bind_vertex_array {}", game.backend.draw.buffers.screen_array);
    assert_eq!(game.calls(&["bind_vertex_array"]).last(), Some(&screen));
    prepare_mesh(&mut game, &WORLD, LegacySpec::default(), None);
    prepare_section(&mut game, None, LegacySpec::default());
    let mesh = format!("bind_vertex_array {}", game.backend.draw.buffers.mesh_array);
    assert_eq!(game.calls(&["bind_vertex_array"]).last(), Some(&mesh));
}

#[test]
fn instances() {
    let mut game = game();
    let range = crate::gl::buffer::MeshRange { array: 9, first: 3, count: 6 };
    for _ in 0..MAX_INSTANCES {
        assert!(game.backend.add_instance(&WORLD));
    }
    assert!(!game.backend.add_instance(&WORLD));
    game.backend.begin_instances();
    emit(&mut game, &Default::default(), range, [0, 0]);
    assert_eq!(game.calls(DRAWS), ["draw_elements_instanced 4 6 5123 6 256"]);
    assert!(game.backend.end_instances());
    game.backend.begin_instances();
    triangle(&mut game, &picture(1));
    assert!(!game.backend.end_instances());
    game.backend.clear_instances();
    emit(&mut game, &Default::default(), range, [0, 0]);
    let nothing = crate::gl::buffer::MeshRange { count: 0, ..range };
    emit(&mut game, &Default::default(), nothing, [0, 0]);
    assert_eq!(game.calls(DRAWS), ["draw_elements 4 6 5123 6"]);
    assert_eq!(game.draw_calls, 2);
}

#[test]
fn the_world_in_a_part_of_the_window() {
    let mut game = game();
    game.crop = Crop { left: 0.25, right: 0.75, top: 0.5, ..game.crop };
    prepare_mesh(&mut game, &WORLD, LegacySpec::default(), None);
    assert_eq!(game.calls(&["viewport"]), ["viewport 160 0 320 240"]);
    begin_screen_pass(&mut game);
    assert_eq!(
        game.calls(&["viewport", "scissor", "clear"]),
        [
            "viewport 0 0 640 480",
            "scissor 0 0 160 480",
            "clear 16384",
            "scissor 480 0 160 480",
            "clear 16384",
            "scissor 0 240 640 240",
            "clear 16384"
        ]
    );
    end_crop(&mut game);
    assert!(game.calls.take().is_empty());
}

#[test]
fn passes_and_colors_of_objects() {
    let mut game = game();
    let red = Some(Color { r: 1.0, g: 0.0, b: 0.0, a: 0.5 });
    prepare_mesh(&mut game, &WORLD, spec(Flags::IS_LIGHT), red);
    assert!(game.backend.draw.pass.is_in_3d());
    assert_eq!(
        game.calls(&["push_debug_group", "pop_debug_group"]),
        ["pop_debug_group", "push_debug_group 33354 0 Light"]
    );
    prepare_mesh(&mut game, &WORLD, spec(Flags::IS_LIGHT), red);
    assert!(game.calls(&["push_debug_group", "pop_debug_group"]).is_empty());
    assert!(set_bias(&mut game.backend, 5));
    assert!(!set_bias(&mut game.backend, 5));
    begin_screen_pass(&mut game);
    assert!(!set_bias(&mut game.backend, 6));
    assert!(!game.backend.draw.pass.is_in_3d());
}

#[test]
fn without_opengl() {
    let (device, calls) = device();
    let mut backend = Backend::new(device);
    assert_eq!(backend.viewport(), None);
    backend.set_fog_color(Color::WHITE);
    backend.apply_gamma(2.0, WINDOW);
    assert!(calls.take().is_empty());
}
