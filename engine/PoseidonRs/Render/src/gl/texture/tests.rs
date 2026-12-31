use std::rc::Rc;

use super::*;
use crate::gl::fake::{device, Calls};
use crate::gl::Backend;

const FILES: usize = 100;

struct Bank {
    backend: Backend,
    calls: Rc<Calls>,
}

/// Levels of 16 bits per pixel, as from a file.
fn levels(side: i16) -> Vec<Level> {
    let level = |i| {
        let (width, height) = (side >> i, side >> i);
        Level { width, height, pitch: 0, source: 0, format: 0, start: 0 }
    };
    (0..7).map(level).collect()
}

impl Bank {
    fn new() -> Self {
        let (device, calls) = device();
        let mut backend = Backend::new(device);
        backend.textures.start(&backend.device);
        // Smaller than the levels that the tests use.
        backend.textures.small_pixels = 64;
        calls.take();
        Self { backend, calls }
    }

    /// A card with so many megabytes that are left.
    fn set_memory(&mut self, megabytes: i32) {
        self.backend.textures.limit = megabytes << 20;
    }

    fn load(&mut self, source: TextureFormat, side: i16) -> (TextureId, Vec<Level>) {
        let Backend { device, textures, .. } = &mut self.backend;
        let id = textures.add(FILES);
        textures.set_unlimited(id);
        textures.choose_max_size(id, b"a.paa", 4096);
        let mut levels = levels(side);
        textures.set_levels(device, id, &mut levels, source, true, b"a.paa");
        (id, levels)
    }

    fn request(&mut self, request: &Request, byte: u8) -> i32 {
        let mut step = self.backend.use_texture(request);
        loop {
            match step {
                Step::Done(level) => return level,
                Step::Read(mut load) => {
                    load.read(request, &mut |_, _, _, pixels| {
                        pixels.fill(byte);
                        byte != 0xee
                    });
                    step = self.backend.upload(request, load);
                }
            }
        }
    }

    fn use_level(&mut self, (texture, levels): &(TextureId, Vec<Level>), level: i32) -> i32 {
        let (texture, has_file) = (*texture, true);
        self.request(&Request { texture, level, top: level, has_file, levels, mix: None }, 0)
    }

    fn calls(&self, name: &str) -> Vec<String> {
        self.calls.take().into_iter().filter(|call| call.starts_with(name)).collect()
    }
}

#[test]
fn small_memory_is_not_believed() {
    let (device, _) = device();
    let mut textures = Textures::default();
    // The fake names no extension.
    textures.start(&device);
    assert_eq!(textures.memory(), Memory { allocated: 0, budget: 256 << 20 });
    assert_eq!(textures.small_pixels, 8192);
}

#[test]
fn loads_all_smaller_levels() {
    let mut bank = Bank::new();
    let texture = bank.load(TextureFormat::Argb4444, 256);
    assert_eq!(bank.backend.textures.level_count(texture.0), 7);
    assert_eq!(bank.use_level(&texture, 1), 1);
    assert_eq!(bank.calls("tex_sub_image_2d").len(), 6);
    let size = (0..6).map(|i| (128 >> i) * (128 >> i) * 2).sum::<i32>();
    assert_eq!(bank.backend.textures.memory().allocated, size);
    // It is there already.
    assert_eq!(bank.use_level(&texture, 3), 1);
    assert_eq!(bank.calls(""), [""; 0]);
    // The shape is not the same, so the old one is kept for others.
    assert_eq!(bank.use_level(&texture, 0), 0);
    assert_eq!(bank.backend.textures.released.len(), 1);
    let other = bank.load(TextureFormat::Argb4444, 128);
    assert_eq!(bank.use_level(&other, 0), 0);
    assert!(bank.backend.textures.released.is_empty());
}

#[test]
fn few_changes_in_a_frame() {
    let mut bank = Bank::new();
    let textures: Vec<_> = (0..11).map(|_| bank.load(TextureFormat::Dxt1, 64)).collect();
    let used =
        |bank: &mut Bank| textures.iter().filter(|texture| bank.use_level(texture, 1) == 1).count();
    // The last ones are still loaded, since there is nothing else to use.
    assert_eq!(used(&mut bank), 11);
    assert_eq!(bank.use_level(&textures[0], 0), 1);
    bank.backend.textures.boost(1);
    assert_eq!(bank.use_level(&textures[0], 0), 0);
    let Backend { device, textures: all, .. } = &mut bank.backend;
    all.start_frame(device);
    assert_eq!(bank.use_level(&textures[1], 0), 0);
}

#[test]
fn old_textures_go_first() {
    let mut bank = Bank::new();
    let old = bank.load(TextureFormat::Argb8888, 512);
    let new = bank.load(TextureFormat::Argb8888, 512);
    let newest = bank.load(TextureFormat::Argb8888, 512);
    bank.use_level(&old, 0);
    for _ in 0..2 {
        assert!(!bank.backend.textures.finish_frame().is_empty());
        bank.backend.textures.changes = 0;
    }
    assert!(bank.backend.textures.finish_frame().is_empty());
    bank.use_level(&new, 0);
    // Not enough for a third one: the first is deleted, or here its surface is taken over.
    bank.set_memory(3);
    let handle = bank.backend.textures.handle(old.0);
    assert_eq!(bank.use_level(&newest, 0), 0);
    assert_eq!(bank.backend.textures.handle(newest.0), handle);
    assert_eq!(bank.backend.textures.handle(old.0), 0);
    assert_ne!(bank.backend.textures.handle(new.0), 0);

    bank.backend.textures.finish_frame();
    bank.backend.textures.finish_frame();
    bank.backend.textures.finish_frame();
    // Another shape cannot be taken over.
    let other = bank.load(TextureFormat::Argb8888, 256);
    bank.set_memory(1);
    assert_eq!(bank.use_level(&other, 0), 0);
    assert_eq!(bank.backend.textures.handle(new.0), 0);
    assert_eq!(bank.backend.textures.handle(newest.0), 0);
}

#[test]
fn released_surfaces() {
    let mut bank = Bank::new();
    let (a, b) = (bank.load(TextureFormat::Dxt5, 64), bank.load(TextureFormat::Dxt5, 64));
    bank.use_level(&a, 0);
    let handle = bank.backend.textures.handle(a.0);
    let Backend { device, textures, .. } = &mut bank.backend;
    textures.release(device, a.0);
    let allocated = textures.memory().allocated;
    assert_eq!(bank.use_level(&b, 0), 0);
    let Backend { device, textures, .. } = &mut bank.backend;
    assert_eq!((textures.handle(b.0), textures.memory().allocated), (handle, allocated));
    textures.remove(device, b.0);
    assert_eq!(textures.memory().allocated, 0);
    assert_eq!(bank.calls("delete_texture").len(), 1);
    let Backend { device, textures, .. } = &mut bank.backend;
    textures.release_all(device);
    textures.stop(device);
    assert_eq!(textures.add(0), b.0);
}

#[test]
fn a_failed_file_is_black() {
    let mut bank = Bank::new();
    let (texture, levels) = bank.load(TextureFormat::Argb1555, 8);
    let request = Request {
        texture,
        level: 0,
        top: 0,
        has_file: true,
        levels: &levels,
        mix: Some(Mix { texture, factor: 0.5, levels: &[] }),
    };
    let Step::Read(mut load) = bank.backend.use_texture(&request) else { panic!() };
    assert_eq!(bank.backend.textures.get(texture).unwrap().in_use, 2);
    load.read(&request, &mut |_, _, _, pixels| {
        pixels.fill(1);
        false
    });
    assert_eq!(load.pixels, [0; 128]);
    assert_eq!(bank.request(&request, 0xee), 0);
}

#[test]
fn garbled_rows() {
    let mut bank = Bank::new();
    let (texture, mut levels) = bank.load(TextureFormat::Argb1555, 8);
    levels[0].width = 5;
    levels[0].pitch = 16;
    let request = Request { texture, level: 0, top: 0, has_file: true, levels: &levels, mix: None };
    let Step::Read(mut load) = bank.backend.use_texture(&request) else { panic!() };
    let mut room = 0;
    load.read(&request, &mut |part, index, level, pixels| {
        assert_eq!((part, index, level.pitch), (Part::Texture, 0, 16));
        room = pixels.len();
        true
    });
    assert_eq!((room, card_bytes(&levels[0])), (128, 80));
}

fn card_bytes(level: &Level) -> i32 {
    level_size(level.format(), level.width.into(), level.height.into())
}

#[test]
fn painted() {
    let mut bank = Bank::new();
    let Backend { device, textures, .. } = &mut bank.backend;
    let id = textures.add(7);
    assert!(textures.paint(device, id, (4, 2), &[0; 32], true));
    assert_eq!((textures.level_count(id), textures.max_size(id)), (3, 4));
    assert_eq!(textures.painted_size(id), 32);
    textures.repaint(device, id, &[1; 32]);
    let levels = [];
    let request =
        Request { texture: id, level: 5, top: 5, has_file: false, levels: &levels, mix: None };
    assert_eq!(bank.request(&request, 0), 0);
    assert_eq!(bank.calls("generate_mipmap").len(), 2);
    let Backend { device, textures, .. } = &mut bank.backend;
    textures.remove(device, id);
    assert_eq!(textures.memory().allocated, -32);
    assert_eq!((textures.handle(id), textures.painted_size(id)), (0, 0));
}

#[test]
fn limits() {
    let mut bank = Bank::new();
    let (id, levels) = bank.load(TextureFormat::Dxt1, 256);
    let textures = &mut bank.backend.textures;
    textures.limit_max_size(id, 64);
    textures.limit_max_size(id, 128);
    assert_eq!(textures.max_size(id), 64);
    textures.set_level_count(id, 2, &levels);
    assert_eq!((textures.level_count(id), textures.max_size(id)), (2, 128));
    textures.set_level_range(id, -3, 9);
    assert_eq!(textures.level_count(id), 2);
    textures.set_level_range(id, 1, 0);
    assert_eq!((textures.level_count(id), textures.get(id).unwrap().largest), (1, 0));
    textures.set_level_count(id, 0, &levels);
    assert_eq!(bank.use_level(&(id, levels), 0), -1);
}

#[test]
fn pixels() {
    let level = |format: TextureFormat, pitch| Level {
        width: 4,
        height: 4,
        pitch,
        source: 0,
        format: format as u8,
        start: 0,
    };
    let read = |level: &Level| {
        let mut size = 0;
        let color = read_pixel(level, (0.5, 0.5), &mut |_, pixels| {
            size = pixels.len();
            pixels.fill(0xff);
            true
        });
        (color, size)
    };
    assert_eq!(read(&level(TextureFormat::Argb4444, 8)), (Some(0xffff_ffff), 32));
    // C++ has no memory for it.
    assert_eq!(read(&level(TextureFormat::Dxt5, 0)), (None, 16));
}
