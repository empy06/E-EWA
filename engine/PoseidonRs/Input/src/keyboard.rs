//! Keys: how long each was down in a frame, which went down, double taps, and typed cheats.
//! Replaces `Input/KeyboardState.cpp`.
//!
//! Left out: the queue of events, which belongs to the C++ class, and the message about a cheat.

use poseidon_core::text::eq_ignore_case;

/// `SDL_SCANCODE_COUNT`. Keys are SDL scan codes.
pub const KEYS: usize = 512;

const DOUBLE_TAP_MS: u32 = 400;

/// `KeyboardState::KeyEvent`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct KeyEvent {
    pub key: i32,
    pub down: bool,
    /// Milliseconds, with the origin of the times given to [`Keyboard::update`]. They wrap.
    pub time: u32,
}

/// The arrays of `KeyboardState`, one entry per key.
pub struct Keyboard<'a> {
    /// When the key went down, 0 while it is up.
    pub pressed: &'a mut [u32; KEYS],
    /// When it last went down.
    pub last_pressed: &'a mut [u32; KEYS],
    /// The part of the frame for which it was down.
    pub held: &'a mut [f32; KEYS],
    /// It went down in this frame.
    pub edges: &'a mut [bool; KEYS],
    /// It went down for the second time.
    pub double_edges: &'a mut [bool; KEYS],
    /// It is down for the second time.
    pub double_held: &'a mut [bool; KEYS],
}

impl Keyboard<'_> {
    /// Applies the events of a frame that lasted `delta` milliseconds and ends `now`.
    ///
    /// `names` has the name of the key of each event; it is only used while a cheat is typed.
    /// Returns the text of a cheat that was completed.
    pub fn update(
        &mut self,
        cheats: &mut CheatEntry,
        events: &[KeyEvent],
        names: &[&[u8]],
        now: u32,
        delta: u32,
        enabled: bool,
    ) -> Option<Vec<u8>> {
        self.held.fill(0.0);
        self.edges.fill(false);
        self.double_edges.fill(false);
        if !enabled {
            return None;
        }

        let per_ms = if delta > 0 { 1.0 / delta as f32 } else { 1000.0 };
        let mut completed = None;
        for (i, event) in events.iter().enumerate() {
            let Some(key) = usize::try_from(event.key).ok().filter(|&key| key < KEYS) else {
                continue; // C++ does not queue these
            };
            if event.down {
                if self.pressed[key] != 0 {
                    continue;
                }
                let last = self.last_pressed[key];
                if last != 0 && event.time.wrapping_sub(last) <= DOUBLE_TAP_MS {
                    self.double_edges[key] = true;
                    self.double_held[key] = true;
                }
                self.last_pressed[key] = event.time;
                self.pressed[key] = event.time;
                if cheats.waiting {
                    if cheats.key(event.key, names.get(i).copied().unwrap_or_default()) {
                        completed = Some(cheats.typed.clone());
                    }
                } else {
                    self.edges[key] = true;
                }
            } else if self.pressed[key] != 0 {
                let start = self.pressed[key].max(now.wrapping_sub(delta));
                self.pressed[key] = 0;
                self.double_held[key] = false;
                self.held[key] += event.time.wrapping_sub(start) as f32 * per_ms;
            }
        }

        for (held, &pressed) in self.held.iter_mut().zip(self.pressed.iter()) {
            if pressed != 0 {
                let time = now.wrapping_sub(pressed);
                if time >= delta {
                    *held = 1.0;
                } else {
                    *held += time as f32 * per_ms;
                }
            }
        }

        if cheats.trigger {
            cheats.waiting = true;
            cheats.typed.clear();
        }
        completed
    }

    pub fn forget(&mut self) {
        self.pressed.fill(0);
        self.last_pressed.fill(0);
        self.held.fill(0.0);
        self.edges.fill(false);
        self.double_edges.fill(false);
        self.double_held.fill(false);
    }
}

/// Numbers of the C++ `CheatCode`.
#[repr(i32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cheat {
    UnlockCampaign = 1,
    ExportMap,
    WinMission,
    SaveGame,
    GodMode,
    Crash,
    Freeze,
}

const CHEATS: [(&[u8], Cheat); 7] = [
    (b"CAMPAIGN", Cheat::UnlockCampaign),
    (b"TOPOGRAPHY", Cheat::ExportMap),
    (b"ENDMISSION", Cheat::WinMission),
    (b"SAVEGAME", Cheat::SaveGame),
    (b"IWILLBETHEONE", Cheat::GodMode),
    (b"CRASH", Cheat::Crash),
    (b"FREEZE", Cheat::Freeze),
];

/// A cheat is typed after its key combination, and keys do nothing else meanwhile.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CheatEntry {
    /// The combination is held.
    pub trigger: bool,
    pub waiting: bool,
    pub typed: Vec<u8>,
    /// The last one typed, until it is served.
    pub active: Option<Cheat>,
}

impl CheatEntry {
    /// Returns whether this completed a cheat.
    fn key(&mut self, key: i32, name: &[u8]) -> bool {
        match u8::try_from(key) {
            // The scan codes of the letters, of 1 to 9, and of 0.
            Ok(key @ 4..=29) => self.typed.push(b'A' + (key - 4)),
            Ok(key @ 30..=38) => self.typed.push(b'1' + (key - 30)),
            Ok(39) => self.typed.push(b'0'),
            _ => self.typed.extend(name),
        }
        if let Some((_, cheat)) = CHEATS.iter().find(|(name, _)| eq_ignore_case(name, &self.typed))
        {
            self.active = Some(*cheat);
            self.waiting = false;
            return true;
        }
        self.waiting = CHEATS.iter().any(|(name, _)| {
            name.get(..self.typed.len()).is_some_and(|start| eq_ignore_case(start, &self.typed))
        });
        false
    }
}

/// The storage behind a [`Keyboard`].
pub struct KeyboardState {
    pub pressed: [u32; KEYS],
    pub last_pressed: [u32; KEYS],
    pub held: [f32; KEYS],
    pub edges: [bool; KEYS],
    pub double_edges: [bool; KEYS],
    pub double_held: [bool; KEYS],
}

impl Default for KeyboardState {
    fn default() -> Self {
        Self {
            pressed: [0; KEYS],
            last_pressed: [0; KEYS],
            held: [0.0; KEYS],
            edges: [false; KEYS],
            double_edges: [false; KEYS],
            double_held: [false; KEYS],
        }
    }
}

impl KeyboardState {
    pub fn view(&mut self) -> Keyboard<'_> {
        Keyboard {
            pressed: &mut self.pressed,
            last_pressed: &mut self.last_pressed,
            held: &mut self.held,
            edges: &mut self.edges,
            double_edges: &mut self.double_edges,
            double_held: &mut self.double_held,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: i32 = 26;

    fn key(key: i32, down: bool, time: u32) -> KeyEvent {
        KeyEvent { key, down, time }
    }

    fn update(state: &mut KeyboardState, events: &[KeyEvent], now: u32, delta: u32) {
        state.view().update(&mut CheatEntry::default(), events, &[], now, delta, true);
    }

    #[test]
    fn held_for_a_part_of_the_frame() {
        let mut state = KeyboardState::default();
        update(&mut state, &[key(W, true, 150)], 200, 100);
        assert_eq!((state.held[26], state.edges[26]), (0.5, true));
        update(&mut state, &[], 300, 100);
        assert_eq!((state.held[26], state.edges[26]), (1.0, false));
        update(&mut state, &[key(W, false, 325)], 400, 100);
        assert_eq!((state.held[26], state.pressed[26]), (0.25, 0));
    }

    #[test]
    fn double_tap_lasts_until_release() {
        let mut state = KeyboardState::default();
        update(&mut state, &[key(W, true, 100), key(W, false, 150)], 200, 100);
        update(&mut state, &[key(W, true, 500)], 600, 100);
        assert!(state.double_edges[26] && state.double_held[26]);
        update(&mut state, &[], 700, 100);
        assert!(!state.double_edges[26] && state.double_held[26]);
        update(&mut state, &[key(W, false, 750), key(W, true, 901)], 1000, 100);
        assert!(!state.double_held[26]);
    }

    #[test]
    fn typing_a_cheat() {
        let mut state = KeyboardState::default();
        let mut cheats = CheatEntry { trigger: true, ..Default::default() };
        state.view().update(&mut cheats, &[], &[], 100, 100, true);
        assert!(cheats.waiting);
        cheats.trigger = false;
        // C, R, A, S, H
        let events: Vec<_> = [6, 21, 4, 22, 11].iter().map(|&k| key(k, true, 150)).collect();
        let completed = state.view().update(&mut cheats, &events, &[], 200, 100, true);
        assert_eq!(completed.as_deref(), Some(&b"CRASH"[..]));
        assert_eq!(cheats.active, Some(Cheat::Crash));
        assert!(!cheats.waiting && !state.edges[6]);

        cheats.waiting = true;
        cheats.typed.clear();
        state.view().forget();
        let events = [key(6, true, 300), key(44, true, 301), key(21, true, 302)];
        let names: [&[u8]; 3] = [b"", b"Space", b""];
        assert_eq!(state.view().update(&mut cheats, &events, &names, 400, 100, true), None);
        assert!(!cheats.waiting && state.edges[21]);
        assert_eq!(cheats.typed, b"CSpace");
    }

    #[test]
    fn nothing_without_input() {
        let mut state = KeyboardState::default();
        let mut cheats = CheatEntry { trigger: true, ..Default::default() };
        let events = [key(W, true, 150), key(-1, true, 150), key(512, true, 150)];
        state.view().update(&mut cheats, &events, &[], 200, 100, false);
        assert!(!cheats.waiting && state.pressed[26] == 0);
        update(&mut state, &events, 200, 0);
        assert_eq!(state.held[26], 1.0);
    }
}
