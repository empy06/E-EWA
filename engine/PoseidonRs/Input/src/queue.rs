//! What waits for the menus until the next frame: keys, characters and actions of a controller.
//! Replaces what `InputProcessingSdl.cpp` keeps for `SDLInput_DispatchUIKeys`.
//!
//! C++ takes one after the other out and gives it to the world, which may queue more meanwhile.

use crate::menu::{self, Dispatch, UiAction};
use crate::scene::Scene;

const LIMIT: usize = 64;

/// Entries that were taken count for the limit until all are.
#[derive(Debug)]
struct Queue<T> {
    items: Vec<T>,
    taken: usize,
}

impl<T: Copy> Queue<T> {
    const fn new() -> Self {
        Self { items: Vec::new(), taken: 0 }
    }

    /// Adds all of `items` or, without space, none.
    fn push(&mut self, items: &[T]) -> bool {
        let fits = self.items.len() + items.len() <= LIMIT;
        if fits {
            self.items.extend_from_slice(items);
        }
        fits
    }

    fn next(&mut self) -> Option<T> {
        let item = self.items.get(self.taken).copied();
        if item.is_some() {
            self.taken += 1;
        } else {
            *self = Self::new();
        }
        item
    }
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UiKey {
    /// A key code of SDL.
    pub key: u32,
    pub down: bool,
}

/// An action of a controller. With `fallback`, it is sent as a key if nothing handles it.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Intent {
    pub action: UiAction,
    pub fallback: bool,
}

/// What happens with an action of a controller.
#[repr(i32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    /// The scene has no use for it.
    Drop,
    /// It is a mouse button.
    Pointer,
    /// The world is asked first.
    World,
}

pub fn route(scene: &Scene, action: UiAction) -> Route {
    if !scene.accepts(action) {
        return Route::Drop;
    }
    match action {
        UiAction::PrimaryDown | UiAction::PrimaryUp | UiAction::PrimaryClick => Route::Pointer,
        _ => Route::World,
    }
}

#[derive(Debug)]
pub struct UiQueue {
    keys: Queue<UiKey>,
    chars: Queue<u32>,
    intents: Queue<Intent>,
    /// A click is released in the frame after.
    release: bool,
}

impl Default for UiQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl UiQueue {
    pub const fn new() -> Self {
        Self { keys: Queue::new(), chars: Queue::new(), intents: Queue::new(), release: false }
    }

    /// Returns whether the key was taken; the test recorder wants to know.
    pub fn push_key(&mut self, key: u32, down: bool) -> bool {
        key != 0 && self.keys.push(&[UiKey { key, down }])
    }

    pub fn push_intent(&mut self, intent: Intent) {
        self.intents.push(&[intent]);
    }

    pub fn push_text(&mut self, mut text: &[u8]) {
        while let Some((code, size)) = decode_utf8(text) {
            if !self.chars.push(&[code]) {
                break;
            }
            text = &text[size..];
        }
    }

    /// Whether the left mouse button has to be released now.
    pub fn take_release(&mut self) -> bool {
        std::mem::take(&mut self.release)
    }

    pub fn clear(&mut self) {
        *self = Self { release: self.release, ..Self::new() };
    }

    pub fn next_key(&mut self) -> Option<UiKey> {
        self.keys.next()
    }

    pub fn next_char(&mut self) -> Option<u32> {
        self.chars.next()
    }

    pub fn next_intent(&mut self) -> Option<Intent> {
        self.intents.next()
    }

    /// Queues what an action stands for. Returns whether the left mouse button goes down or up,
    /// if it does.
    pub fn send(&mut self, action: UiAction, route: Route) -> Option<bool> {
        let dispatch = match route {
            Route::Drop => Dispatch::None,
            Route::Pointer => menu::in_editor(action),
            Route::World => menu::in_menu(action),
        };
        match dispatch {
            Dispatch::KeyTap(key) => {
                self.keys.push(&[UiKey { key, down: true }, UiKey { key, down: false }]);
                None
            }
            Dispatch::PrimaryDown | Dispatch::PrimaryClick => {
                self.release = dispatch == Dispatch::PrimaryClick;
                Some(true)
            }
            Dispatch::PrimaryUp => {
                self.release = false;
                Some(false)
            }
            _ => None,
        }
    }
}

/// `DecodeUtf8Codepoint`: a character and its size, or `None` at the end. It takes overlong and
/// impossible ones, and U+FFFD for a sequence that is cut off.
fn decode_utf8(text: &[u8]) -> Option<(u32, usize)> {
    let lead = text.first().copied().filter(|&lead| lead != 0)?;
    let (size, bits) = match lead {
        0..=0x7f => return Some((lead.into(), 1)),
        0xc0..=0xdf => (2, lead & 0x1f),
        0xe0..=0xef => (3, lead & 0x0f),
        0xf0..=0xf7 => (4, lead & 0x07),
        _ => return Some((0xfffd, 1)),
    };
    let rest = text[1..].iter().take(size - 1).take_while(|&byte| byte & 0xc0 == 0x80);
    let (code, found) = rest.fold((u32::from(bits), 1), |(code, found), &byte| {
        (code << 6 | u32::from(byte & 0x3f), found + 1)
    });
    Some((if found == size { code } else { 0xfffd }, found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::scene_kind;

    #[test]
    fn text_becomes_characters() {
        let mut queue = UiQueue::new();
        queue.push_text(b"a\xc5\x99\xe2\x82\xac\xf0\x9f\x98\x80\xff\xe2\x82z\0b");
        let chars: Vec<_> = std::iter::from_fn(|| queue.next_char()).collect();
        assert_eq!(chars, [0x61, 0x159, 0x20ac, 0x1f600, 0xfffd, 0xfffd, 0x7a]);
        queue.push_text(&[b'x'; 100]);
        assert_eq!(std::iter::from_fn(|| queue.next_char()).count(), LIMIT);
    }

    #[test]
    fn a_tap_needs_space_for_both() {
        let mut queue = UiQueue::new();
        assert!(!queue.push_key(0, true));
        for _ in 0..63 {
            assert!(queue.push_key(1, true));
        }
        assert_eq!(queue.send(UiAction::Up, Route::World), None);
        assert!(queue.push_key(2, true) && !queue.push_key(3, true));
        assert_eq!(std::iter::from_fn(|| queue.next_key()).count(), LIMIT);
    }

    #[test]
    fn a_click_is_released_later() {
        let mut queue = UiQueue::new();
        assert_eq!(queue.send(UiAction::PrimaryClick, Route::Pointer), Some(true));
        assert!(queue.take_release() && !queue.take_release());
        queue.send(UiAction::PrimaryClick, Route::Pointer);
        assert_eq!(queue.send(UiAction::PrimaryUp, Route::Pointer), Some(false));
        assert!(!queue.take_release());
    }

    #[test]
    fn routes() {
        let scene = |kind| Scene::new(kind, -1).expect("a kind with a scene");
        assert_eq!(route(&scene(scene_kind::MENU), UiAction::PrimaryUp), Route::Drop);
        assert_eq!(route(&scene(scene_kind::MENU), UiAction::Up), Route::World);
        assert_eq!(route(&scene(scene_kind::EDITOR_MAP), UiAction::PrimaryUp), Route::Pointer);
    }
}
