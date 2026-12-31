//! The viewer of models: what mouse and keys ask for, and how that moves the model and the
//! camera. Replaces `Input/ViewerController.cpp` and `Input/ViewerControlsApply.cpp`.

/// The inputs of a frame.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct ViewerInput {
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub wheel: f32,
    pub left: bool,
    pub right: bool,
    pub middle: bool,
    /// `[` and `]`.
    pub scrub_back: bool,
    pub scrub_forward: bool,
    /// F1, or Shift and `/`, which is `?` on American keyboards.
    pub help_key: bool,
    pub slash: bool,
    pub shift: bool,
    /// Keys that went down.
    pub play_pause: bool,
    pub reset_animation: bool,
    pub open_animation: bool,
    pub reload_textures: bool,
    pub toggle_cursor_lock: bool,
    pub reset_viewer: bool,
    pub exit: bool,
}

/// `ViewerControls`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct ViewerControls {
    pub translate_x: f32,
    pub translate_y: f32,
    pub rotate_x: f32,
    pub rotate_y: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
    pub scrub: f32,
    pub play_pause: bool,
    pub reset_animation: bool,
    pub open_animation: bool,
    pub reload_textures: bool,
    pub toggle_help: bool,
    pub toggle_cursor_lock: bool,
    pub reset_viewer: bool,
    pub exit: bool,
}

/// `ViewerController::Poll`. `help_held` is its state.
pub fn poll(input: &ViewerInput, help_held: &mut bool) -> ViewerControls {
    let drag = |held| if held { (input.mouse_x, input.mouse_y) } else { (0.0, 0.0) };
    let (translate_x, translate_y) = drag(input.left);
    let (rotate_x, rotate_y) = drag(input.right);
    let (pan_x, pan_y) = drag(input.middle);
    let one = |held| f32::from(u8::from(held));
    let help = input.help_key || (input.slash && input.shift);
    let help_before = std::mem::replace(help_held, help);
    ViewerControls {
        translate_x,
        translate_y,
        rotate_x,
        rotate_y,
        pan_x,
        pan_y,
        zoom: input.wheel,
        scrub: one(input.scrub_forward) - one(input.scrub_back),
        play_pause: input.play_pause,
        reset_animation: input.reset_animation,
        open_animation: input.open_animation,
        reload_textures: input.reload_textures,
        toggle_help: help && !help_before,
        toggle_cursor_lock: input.toggle_cursor_lock,
        reset_viewer: input.reset_viewer,
        exit: input.exit,
    }
}

type Vector = [f32; 3];
/// The axes aside, up and forward of an object.
type Matrix = [Vector; 3];

/// `ViewerStateIO`, without the direction of the camera, which nothing uses, and the flags, which
/// are those of the controls.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ViewerState {
    pub position: Vector,
    pub orientation: Matrix,
    pub phase: f32,
    pub speed: f32,
    pub camera: Vector,
    pub camera_aside: Vector,
    pub camera_up: Vector,
}

/// Per pixel.
const TRANSLATE: f32 = 0.01;
const ROTATE: f32 = 0.005;
/// Per notch of the wheel.
const ZOOM: f32 = 0.85;
const NEAREST: f32 = 0.10;
const FARTHEST: f32 = 500.0;
/// Almost straight up or down.
#[allow(clippy::approx_constant)] // a little less than a right angle on purpose
const STEEPEST: f32 = 1.5707;

impl ViewerState {
    /// `ApplyViewerControls`. Animations that start get `default_speed`.
    pub fn apply(&mut self, controls: &ViewerControls, delta: f32, default_speed: f32) {
        let c = controls;
        if c.translate_x != 0.0 || c.translate_y != 0.0 {
            let aside = scaled(self.camera_aside, c.translate_x * TRANSLATE);
            let up = scaled(self.camera_up, -c.translate_y * TRANSLATE);
            self.position = sum(sum(self.position, aside), up);
        }
        if c.rotate_x != 0.0 || c.rotate_y != 0.0 {
            let [x, y, z] = self.orientation[2];
            let head = -x.atan2(z) + c.rotate_x * ROTATE;
            let level = (x * x + z * z).sqrt();
            let dive = -y.atan2(level) - c.rotate_y * ROTATE;
            let dive = crate::saturate(dive, -STEEPEST, STEEPEST);
            self.orientation = product(&around_y(head), &around_x(dive));
        }
        if c.zoom != 0.0 {
            let away = std::array::from_fn(|i| self.camera[i] - self.position[i]);
            let distance = size(away);
            if distance > 1e-4 {
                let direction = scaled(away, 1.0 / distance);
                let distance = distance * ZOOM.powf(c.zoom);
                let distance = crate::saturate(distance, NEAREST, FARTHEST);
                self.camera = sum(self.position, scaled(direction, distance));
            }
        }

        if c.scrub != 0.0 {
            let phase = self.phase + c.scrub * delta;
            self.phase = phase - phase.floor();
        }
        if c.play_pause {
            self.speed = if self.speed > 0.001 { 0.0 } else { default_speed };
        }
        if c.reset_animation {
            (self.phase, self.speed) = (0.0, 0.0);
        }
        if c.open_animation {
            (self.phase, self.speed) = (1.0, 0.0);
        }
    }
}

fn sum(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] + b[i])
}

fn scaled(a: Vector, factor: f32) -> Vector {
    a.map(|a| a * factor)
}

/// `Vector3::Size`.
fn size([x, y, z]: Vector) -> f32 {
    let square = x * x + y * y + z * z;
    if square == 0.0 {
        0.0
    } else {
        square * inv_sqrt(square)
    }
}

/// `InvSqrt` of `Foundation/Math/MathOpt.cpp`: a seed from a table, then one step of Newton's
/// method. This computes the one element of the table that it needs.
fn inv_sqrt(x: f32) -> f32 {
    const ONE: u32 = 4096;
    let i = x.to_bits() >> 11 & 0x1fff;
    let seed = if i == ONE {
        0xffff
    } else {
        let root = 1.0 / f32::from_bits(126 << 23 | i << 11).sqrt();
        (root.to_bits() + (1 << 5)) >> 7 & 0xffff
    };
    let exponent = (3 * 127 - 1 - (x.to_bits() >> 23 & 0xff)) >> 1;
    let r = f32::from_bits(exponent << 23 | seed << 7);
    ((3.0 - f64::from(r * r * x)) * f64::from(r) * 0.5) as f32
}

/// `Matrix3::SetRotationX`.
fn around_x(angle: f32) -> Matrix {
    let (s, c) = angle.sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, s], [0.0, -s, c]]
}

/// `Matrix3::SetRotationY`.
fn around_y(angle: f32) -> Matrix {
    let (s, c) = angle.sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

/// DIVERGENCE: after a turn by an infinite angle, the sign of the NaNs here can be another one than in
/// C++, where it depends on the order that the compiler adds in.
fn product(a: &Matrix, b: &Matrix) -> Matrix {
    let row = |i: usize, b: &Vector| a[0][i] * b[0] + a[1][i] * b[1] + a[2][i] * b[2];
    std::array::from_fn(|j| std::array::from_fn(|i| row(i, &b[j])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> ViewerState {
        ViewerState {
            position: [0.0; 3],
            orientation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            phase: 0.25,
            speed: 0.0,
            camera: [0.0, 0.0, -10.0],
            camera_aside: [1.0, 0.0, 0.0],
            camera_up: [0.0, 1.0, 0.0],
        }
    }

    #[test]
    fn help_toggles_once_per_press() {
        let mut held = false;
        let mut toggles = |slash, shift, help_key| {
            poll(&ViewerInput { slash, shift, help_key, ..Default::default() }, &mut held)
                .toggle_help
        };
        assert!(!toggles(true, false, false) && toggles(true, true, false));
        assert!(!toggles(true, true, false) && !toggles(false, false, true));
        assert!(!toggles(false, false, false) && toggles(false, false, true));
    }

    #[test]
    fn dragging() {
        let input = ViewerInput { mouse_x: 3.0, mouse_y: 2.0, right: true, ..Default::default() };
        let controls = poll(&input, &mut false);
        assert_eq!((controls.rotate_x, controls.rotate_y), (3.0, 2.0));
        assert_eq!((controls.translate_x, controls.pan_x), (0.0, 0.0));

        let mut state = state();
        let controls = ViewerControls { translate_x: 100.0, translate_y: 200.0, ..controls };
        state.apply(&ViewerControls { rotate_y: 1000.0, ..controls }, 0.1, 1.0);
        assert_eq!(state.position, [1.0, -2.0, 0.0]);
        assert!(state.orientation[2][1] > 0.999);
    }

    #[test]
    fn zoom_keeps_its_distance() {
        let mut state = state();
        state.apply(&ViewerControls { zoom: 1.0, ..Default::default() }, 0.1, 1.0);
        assert!((state.camera[2] + 8.5).abs() < 1e-4);
        state.apply(&ViewerControls { zoom: 100.0, ..Default::default() }, 0.1, 1.0);
        assert!((state.camera[2] + 0.1).abs() < 1e-6);
    }

    #[test]
    fn animation() {
        let mut state = state();
        let play = ViewerControls { play_pause: true, ..Default::default() };
        state.apply(&ViewerControls { scrub: -1.0, ..play }, 0.5, 2.0);
        assert_eq!((state.phase, state.speed), (0.75, 2.0));
        state.apply(&play, 0.5, 2.0);
        assert_eq!(state.speed, 0.0);
        state.apply(&ViewerControls { open_animation: true, ..play }, 0.5, 2.0);
        assert_eq!((state.phase, state.speed), (1.0, 0.0));
    }

    #[test]
    fn inverse_roots() {
        for x in [1.0f32, 0.5, 2.0, 100.0, 1e-3, 12345.0] {
            assert!((inv_sqrt(x) * x.sqrt() - 1.0).abs() < 1e-6, "{x}");
        }
    }
}
