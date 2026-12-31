//! Where a frame is drawn: a framebuffer of its own, with more pixels than the window (supersampling)
//! or several samples for each (multisampling), which is shown at the end. And reading pixels back.

use crate::gl::{names, Device, Level};

/// Width and height.
type Size = [i32; 2];

/// Without a framebuffer of its own, the frame goes right into the window. That is so before the
/// first frame, or if OpenGL cannot make one.
pub struct FrameTarget {
    /// 0 if there is none, as for the others.
    framebuffer: u32,
    color: u32,
    depth: u32,
    /// Of the same size, with one sample. No single blit can both resolve samples and shrink.
    resolved_framebuffer: u32,
    resolved_color: u32,
    size: Size,
    scale: f32,
    samples: i32,
    antialiased: bool,
    /// What the next frame gets.
    wanted_scale: f32,
    wanted_samples: i32,
}

impl Default for FrameTarget {
    fn default() -> Self {
        Self {
            framebuffer: 0,
            color: 0,
            depth: 0,
            resolved_framebuffer: 0,
            resolved_color: 0,
            size: [0; 2],
            scale: 1.0,
            samples: 0,
            antialiased: false,
            wanted_scale: 1.0,
            wanted_samples: 0,
        }
    }
}

/// `pixels` is RGBA from the bottom to the top, `rgb` goes from the top to the bottom.
fn flip(pixels: &[u8], width: usize, rgb: &mut [u8]) {
    let rows = pixels.chunks_exact(width * 4).rev().zip(rgb.chunks_exact_mut(width * 3));
    for (from, to) in rows {
        for (from, to) in from.chunks_exact(4).zip(to.chunks_exact_mut(3)) {
            to.copy_from_slice(&from[..3]);
        }
    }
}

impl FrameTarget {
    fn is_active(&self) -> bool {
        self.framebuffer != 0
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn samples(&self) -> i32 {
        self.samples
    }

    /// Whether pixels have several samples, which alpha to coverage needs.
    pub fn is_antialiased(&self) -> bool {
        self.antialiased
    }

    pub fn set_scale(&mut self, scale: f32) {
        self.wanted_scale = scale.clamp(1.0, 2.0);
    }

    pub fn set_samples(&mut self, samples: i32) {
        self.wanted_samples = match samples {
            8.. => 8,
            4.. => 4,
            2.. => 2,
            _ => 0,
        };
    }

    /// `RenderTargetSize`. `window` is the size of the window in pixels, here and below.
    pub fn size(&self, window: Size) -> Size {
        if self.is_active() {
            self.size
        } else {
            window
        }
    }

    /// `DestroySSAATarget`.
    pub fn delete(&mut self, device: &Device) {
        let gl = &device.gl;
        for framebuffer in [&mut self.framebuffer, &mut self.resolved_framebuffer] {
            if *framebuffer != 0 {
                gl.delete_framebuffer(*framebuffer);
            }
            *framebuffer = 0;
        }
        for renderbuffer in [&mut self.color, &mut self.depth, &mut self.resolved_color] {
            if *renderbuffer != 0 {
                gl.delete_renderbuffer(*renderbuffer);
            }
            *renderbuffer = 0;
        }
        self.size = [0; 2];
    }

    /// `ApplyPendingRenderScale`: makes the framebuffer anew if something has changed. If the driver
    /// has fewer samples than wanted, that is every time, as in C++.
    pub fn apply(&mut self, device: &Device, window: Size) {
        let scale = if self.wanted_scale < 1.001 { 1.0 } else { self.wanted_scale };
        // DIVERGENCE: a scale that is no number has no defined size in C++. Here it is 0.
        let size = window.map(|size| (size as f32 * scale + 0.5) as i32);
        let is_right =
            size == self.size && scale == self.scale && self.wanted_samples == self.samples;
        if self.is_active() && is_right {
            return;
        }
        self.delete(device);
        let samples = device.gl.get_integer(names::MAX_SAMPLES).min(self.wanted_samples);
        let states = self.make(device, size, samples);

        let ([width, height], [window_width, window_height]) = (size, window);
        if states != [names::FRAMEBUFFER_COMPLETE; 2] {
            let [state, resolved_state] = states;
            device.log(
                Level::Warning,
                format_args!(
                    "GL33: frame target {width}x{height} incomplete (0x{state:x}/0x{resolved_state:x}) \
                     — rendering directly to the window (no MSAA/SSAA)"
                ),
            );
            self.delete(device);
            self.scale = 1.0;
            self.wanted_scale = 1.0;
            self.antialiased = false;
            return;
        }
        self.size = size;
        self.scale = scale;
        self.samples = samples;
        self.antialiased = samples > 1;
        device.log(
            Level::Info,
            format_args!(
                "GL33: frame target {width}x{height} ({samples}x MSAA, render scale {scale}), window \
                 {window_width}x{window_height}"
            ),
        );
    }

    /// Returns the status of both framebuffers.
    fn make(&mut self, device: &Device, [width, height]: Size, samples: i32) -> [u32; 2] {
        const TARGET: u32 = names::FRAMEBUFFER;
        const BUFFER: u32 = names::RENDERBUFFER;
        let gl = &device.gl;
        let room = |format| {
            let id = gl.gen_renderbuffer();
            gl.bind_renderbuffer(BUFFER, id);
            gl.renderbuffer_storage_multisample(BUFFER, samples, format, width, height);
            id
        };
        self.color = room(names::RGBA8);
        self.depth = room(names::DEPTH24_STENCIL8);
        self.framebuffer = gl.gen_framebuffer();
        gl.bind_framebuffer(TARGET, self.framebuffer);
        gl.framebuffer_renderbuffer(TARGET, names::COLOR_ATTACHMENT0, BUFFER, self.color);
        gl.framebuffer_renderbuffer(TARGET, names::DEPTH_STENCIL_ATTACHMENT, BUFFER, self.depth);
        let state = gl.check_framebuffer_status(TARGET);

        self.resolved_color = gl.gen_renderbuffer();
        gl.bind_renderbuffer(BUFFER, self.resolved_color);
        gl.renderbuffer_storage(BUFFER, names::RGBA8, width, height);
        self.resolved_framebuffer = gl.gen_framebuffer();
        gl.bind_framebuffer(TARGET, self.resolved_framebuffer);
        gl.framebuffer_renderbuffer(TARGET, names::COLOR_ATTACHMENT0, BUFFER, self.resolved_color);
        let resolved_state = gl.check_framebuffer_status(TARGET);
        gl.bind_framebuffer(TARGET, 0);
        gl.bind_renderbuffer(BUFFER, 0);
        [state, resolved_state]
    }

    /// `ResolveSSAAToDefault`: shows the frame in the window, which can be read afterwards.
    pub fn resolve(&self, device: &Device, window: Size) {
        if !self.is_active() {
            return;
        }
        let gl = &device.gl;
        let ([width, height], [window_width, window_height]) = (self.size, window);
        let blit = |to_width, to_height, filter| {
            let mask = names::COLOR_BUFFER_BIT;
            gl.blit_framebuffer(0, 0, width, height, 0, 0, to_width, to_height, mask, filter);
        };
        gl.bind_framebuffer(names::READ_FRAMEBUFFER, self.framebuffer);
        gl.bind_framebuffer(names::DRAW_FRAMEBUFFER, self.resolved_framebuffer);
        blit(width, height, names::NEAREST);
        gl.bind_framebuffer(names::READ_FRAMEBUFFER, self.resolved_framebuffer);
        gl.bind_framebuffer(names::DRAW_FRAMEBUFFER, 0);
        blit(window_width, window_height, names::LINEAR);
        gl.bind_framebuffer(names::READ_FRAMEBUFFER, 0);
        gl.viewport(0, 0, window_width, window_height);
    }

    /// `BindFrameRenderTarget`: what is drawn next belongs to the frame.
    pub fn bind(&self, device: &Device, window: Size) {
        device.gl.bind_framebuffer(names::FRAMEBUFFER, self.framebuffer);
        let [width, height] = self.size(window);
        device.gl.viewport(0, 0, width, height);
    }

    /// `CaptureScreenshotIfPending`: the picture in the window from the top to the bottom, 3 bytes for
    /// each pixel, for as many as have room in `rgb`. False if the window has no pixels.
    pub fn capture(&self, device: &Device, window: Size, rgb: &mut [u8]) -> bool {
        // At the end of a frame, the window already has the frame and what is drawn on top, and showing
        // the frame again would remove that.
        let drawing_to = device.gl.get_integer(names::DRAW_FRAMEBUFFER_BINDING);
        let in_frame = self.is_active() && drawing_to != 0;
        if in_frame {
            self.resolve(device, window);
        }
        device.gl.bind_framebuffer(names::READ_FRAMEBUFFER, 0);
        let [width, height] = window.map(|size| usize::try_from(size).unwrap_or(0));
        if width == 0 || height == 0 {
            return false;
        }
        let mut pixels = vec![0; width * height * 4];
        device.gl.read_pixels([0; 2], window, names::RGBA, names::UNSIGNED_BYTE, &mut pixels);
        flip(&pixels, width, rgb);
        if in_frame {
            self.bind(device, window);
        }
        true
    }

    /// The width and height of the viewport after showing the frame. `None` if one is 0.
    fn show(&self, device: &Device, window: Size) -> Option<Size> {
        self.resolve(device, window);
        let [_, _, width, height] = device.gl.get_integers(names::VIEWPORT);
        (width > 0 && height > 0).then_some([width, height])
    }

    fn pixel(device: &Device, at: Size) -> [u8; 3] {
        let mut pixel = [0; 4];
        device.gl.read_pixels(at, [1; 2], names::RGBA, names::UNSIGNED_BYTE, &mut pixel);
        let [red, green, blue, _] = pixel;
        [red, green, blue]
    }

    /// `SampleBackBufferNonBlack`: how many of 256 pixels all over the window are not black.
    pub fn count_not_black(&self, device: &Device, window: Size) -> Option<i32> {
        // As in C++, a frame without pixels does not get bound again.
        let [width, height] = self.show(device, window)?;
        let grid = (0..16).flat_map(|y| (0..16).map(move |x| [width * x / 16, height * y / 16]));
        let not_black =
            grid.filter(|&at| Self::pixel(device, at).iter().any(|&part| part > 2)).count();
        if self.is_active() {
            self.bind(device, window);
        }
        Some(not_black as i32)
    }

    /// `SamplePixel`: the color at `x` and `y`, counted from the top left corner.
    pub fn sample(&self, device: &Device, window: Size, [x, y]: [i32; 2]) -> Option<[u8; 3]> {
        // As in C++, the frame does not get bound again for a pixel outside.
        let [width, height] = self.show(device, window)?;
        if !(0..width).contains(&x) || !(0..height).contains(&y) {
            return None;
        }
        let pixel = Self::pixel(device, [x, height - 1 - y]);
        if self.is_active() {
            self.bind(device, window);
        }
        Some(pixel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gl::fake::device;

    #[test]
    fn is_made_when_something_changes() {
        let (device, calls) = device();
        calls.integers.borrow_mut().insert(names::MAX_SAMPLES, [4; 4]);
        let mut target = FrameTarget::default();
        assert_eq!(target.size([30, 20]), [30, 20]);
        target.set_scale(1.5);
        target.set_samples(5);
        target.apply(&device, [31, 20]);
        assert_eq!(target.size([31, 20]), [47, 30]);
        assert_eq!((target.scale(), target.samples(), target.is_antialiased()), (1.5, 4, true));
        assert!(calls
            .take()
            .contains(&"renderbuffer_storage_multisample 36161 4 32856 47 30".into()));

        target.apply(&device, [31, 20]);
        assert!(calls.take().is_empty());
        target.set_scale(9.0);
        target.apply(&device, [31, 20]);
        assert_eq!(target.size([31, 20]), [62, 40]);
        assert_eq!(calls.take()[..2], ["delete_framebuffer 3", "delete_framebuffer 5"]);
    }

    #[test]
    fn frames_go_to_the_window_if_the_driver_cannot() {
        let (device, calls) = device();
        calls.integers.borrow_mut().insert(names::FRAMEBUFFER_COMPLETE, [0; 4]);
        let mut target = FrameTarget::default();
        target.set_scale(2.0);
        target.apply(&device, [30, 20]);
        assert_eq!((target.size([30, 20]), target.scale()), ([30, 20], 1.0));
        assert!(calls.log.take()[0].contains("60x40 incomplete (0x0/0x0)"));
        calls.take();
        target.resolve(&device, [30, 20]);
        assert!(calls.take().is_empty());
        target.bind(&device, [30, 20]);
        assert_eq!(calls.take(), ["bind_framebuffer 36160 0", "viewport 0 0 30 20"]);
    }

    #[test]
    fn samples_are_rounded_down() {
        let mut target = FrameTarget::default();
        for (samples, expected) in [(-1, 0), (1, 0), (2, 2), (3, 2), (7, 4), (8, 8), (99, 8)] {
            target.set_samples(samples);
            assert_eq!(target.wanted_samples, expected);
        }
    }

    #[test]
    fn pictures_are_read_from_the_bottom() {
        let (device, _) = device();
        let mut rgb = [0; 12];
        assert!(FrameTarget::default().capture(&device, [2, 2], &mut rgb));
        assert_eq!(rgb, [8, 9, 10, 12, 13, 14, 0, 1, 2, 4, 5, 6]);
        assert!(!FrameTarget::default().capture(&device, [0, 2], &mut rgb));
    }

    #[test]
    fn pixels_count_from_the_top() {
        let (device, calls) = device();
        calls.integers.borrow_mut().insert(names::VIEWPORT, [0, 0, 10, 8]);
        let target = FrameTarget::default();
        assert_eq!(target.sample(&device, [10, 8], [3, 1]), Some([0, 1, 2]));
        assert_eq!(calls.take()[1], "read_pixels [3, 6] [1, 1] 6408 5121");
        assert_eq!(target.sample(&device, [10, 8], [10, 1]), None);
        // Every pixel is 0, 1, 2 there.
        assert_eq!(target.count_not_black(&device, [10, 8]), Some(0));
    }
}
