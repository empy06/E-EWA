//! Voice choice and volume. The C++ side is in `oracle/ops/audio_scene.cpp`.

use std::path::Path;

use poseidon_audio::budget::{self, Frame, Voices};
use poseidon_audio::loudness::{accommodate, fade, LoudnessHistory};
use poseidon_audio::math;
use poseidon_audio::pcm_cache::{PcmCache, MAX_ENTRY_BYTES};
use poseidon_audio::Vec3;
use poseidon_core::sort::qsort;

use super::script::{hex, random, Script};
use crate::dump::Dump;
use crate::ops::{no_setup, Op};

pub const BUDGET: Op = Op {
    name: "audio_budget",
    extension: "bin",
    seeds: budget_seeds,
    prepare: no_setup,
    run: run_budget,
};

/// The C++ side runs the real `SoundScene::AdvanceAll`; here, `Scene` stands for what stays C++.
pub const SCENE: Op = Op {
    name: "audio_scene",
    extension: "bin",
    seeds: scene_seeds,
    prepare: no_setup,
    run: run_scene,
};

pub const MATH: Op = Op {
    name: "audio_math",
    extension: "bin",
    seeds: || Ok(random(&[600; 12])),
    prepare: no_setup,
    run: run_math,
};

pub const SORT: Op = Op {
    name: "audio_sort",
    extension: "bin",
    seeds: sort_seeds,
    prepare: no_setup,
    run: run_sort,
};

pub const CACHE: Op = Op {
    name: "audio_cache",
    extension: "bin",
    seeds: || Ok(random(&[60, 200, 400, 600])),
    prepare: no_setup,
    run: run_cache,
};

fn budget_seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = random(&[0, 40, 200, 500, 500, 500, 700, 700, 900, 900]);
    // Many waves that are all equally loud, all alive, with budgets around their number.
    for budget in [0, 36, 70, 100] {
        let mut seed = vec![79];
        for _ in 0..79 {
            seed.extend([0x60, 88, 0, 255]);
        }
        for paused in [0, 2] {
            seed.extend([paused, 88, 88, 30, budget, 88, 88, 88]);
            seed.extend([paused | 1, 88, 88, 30]);
        }
        seeds.push(seed);
    }
    Ok(seeds)
}

fn scene_seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = random(&[100, 300, 600, 1000, 1500, 2000]);
    // A few steady waves and a fade, then many frames, so that the history fills up and the ear
    // gets used to it.
    for volume in [24, 40, 88, 255] {
        let mut seed = Vec::new();
        for kind in [0, 0, 1, 1] {
            seed.extend([kind, 0x60, volume, 0, 255]);
        }
        seed.extend([3, 1, 0x60, volume, 0, 255, 88, 88]);
        seed.extend([2, 0, 1, 0x60, volume, 1, 255]);
        seed.extend([4, 30, 200, 5, 50, 120]);
        (0..150).for_each(|i| seed.extend([9, (i % 7 == 0).into(), 60 + i % 5, 1 + i % 3]));
        seeds.push(seed);
    }
    // Loud for a moment, then quiet, at some hundred frames per second, which is more than the
    // history can hold.
    for step in [4, 12, 20] {
        let mut seed = vec![0, 0x60, 40, 0, 255];
        for loud in 0..3 {
            seed.extend([2, 0, 1, 0x60, 200 - loud * 30, 0, 255]);
            (0..10).for_each(|_| seed.extend([9, 1, step, 1]));
            seed.extend([2, 0, 0]);
            (0..700).for_each(|_| seed.extend([9, 1, step, 1]));
        }
        seeds.push(seed);
    }
    Ok(seeds)
}

fn sort_seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = Vec::new();
    for mask in [0, 1, 3, 0x70, 0xff] {
        for length in [1, 2, 8, 9, 10, 33, 200, 1000] {
            let mut seed = random(&[length]).remove(0);
            seed[0] = mask;
            seeds.push(seed.clone());
            seed[1..].sort_unstable();
            seeds.push(seed);
        }
    }
    Ok(seeds)
}

/// Answers what the script says, and writes down every call.
struct Wave {
    id: i32,
    sticky: bool,
    waiting: bool,
    no_channel: bool,
    accommodates: bool,
    terminated: bool,
    volume: f32,
    position: Vec3,
    distance: f32,
    polls: i32,
}

impl Wave {
    fn new(id: i32, script: &mut Script) -> Self {
        let flags = script.byte();
        let volume = script.float();
        let position = if flags & 0x80 != 0 {
            [script.float() * 8.0, script.float(), script.float() * 8.0]
        } else {
            [0.0; 3]
        };
        Self {
            id,
            sticky: flags & 1 != 0,
            waiting: flags & 6 == 6,
            no_channel: flags & 0x18 == 0x18,
            accommodates: flags & 0x60 != 0,
            terminated: false,
            volume,
            position,
            distance: 1.0 + script.below(3) as f32,
            polls: script.byte(),
        }
    }
}

#[derive(Default)]
struct Waves {
    all: Vec<Wave>,
    calls: Vec<String>,
}

impl Waves {
    fn call(&mut self, voice: usize, what: &str) -> &Wave {
        let wave = &self.all[voice];
        self.calls.push(format!("{} {what}", wave.id));
        wave
    }

    fn call_with(&mut self, voice: usize, what: &str, value: f32) {
        self.call(voice, &format!("{what} {}", hex(value)));
    }

    fn write(&mut self, out: &mut Dump) {
        self.calls.drain(..).for_each(|call| out.text("call", call.as_bytes()));
    }
}

impl Voices for Waves {
    type Voice = usize;

    fn count(&mut self) -> usize {
        self.all.len()
    }
    fn at(&mut self, index: usize) -> usize {
        index
    }
    fn volume(&mut self, voice: usize) -> f32 {
        self.call(voice, "volume?").volume
    }
    fn position(&mut self, voice: usize) -> Vec3 {
        self.call(voice, "position?").position
    }
    fn distance_2d(&mut self, voice: usize) -> f32 {
        self.call(voice, "distance?").distance
    }
    fn is_sticky(&mut self, voice: usize) -> bool {
        self.all[voice].sticky
    }
    fn is_waiting(&mut self, voice: usize) -> bool {
        self.call(voice, "waiting?").waiting
    }
    fn is_terminated(&mut self, voice: usize) -> bool {
        self.call(voice, "terminated?");
        let wave = &mut self.all[voice];
        if wave.terminated || wave.polls > 100 {
            return wave.terminated;
        }
        wave.polls -= 1;
        if wave.polls < 0 {
            wave.terminated = true;
            if wave.id < 100 {
                let id = wave.id + 100;
                self.all.push(Wave::new(id, &mut Script::new(b"\x60\x58\x00\xff")));
            }
            return true;
        }
        false
    }
    fn is_stopped(&mut self, voice: usize) -> bool {
        self.call(voice, "stopped?").no_channel
    }
    fn accommodation_enabled(&mut self, voice: usize) -> bool {
        self.call(voice, "accommodates?").accommodates
    }
    fn set_accommodation(&mut self, voice: usize, accommodation: f32) {
        self.call_with(voice, "accommodation", accommodation);
    }
    fn play(&mut self, voice: usize) {
        self.call(voice, "play");
    }
    fn pause(&mut self, voice: usize) {
        self.call(voice, "pause");
    }
    fn stop(&mut self, voice: usize) {
        self.call(voice, "stop");
    }
    fn skip(&mut self, voice: usize, delta_t: f32) {
        self.call_with(voice, "skip", delta_t);
    }
    fn advance(&mut self, voice: usize, delta_t: f32) {
        self.call_with(voice, "advance", delta_t);
    }
}

fn read_vector(script: &mut Script) -> Vec3 {
    [script.float(), script.float(), script.float()]
}

fn run_budget(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script::new(data);
    let mut waves = Waves::default();
    let count = script.below(80);
    waves.all.extend((0..count).map(|id| Wave::new(id, &mut script)));
    for frame in 0..8 {
        if frame > 0 && script.done() {
            break;
        }
        let flags = script.byte();
        let frame = Frame {
            ear_accommodation: script.float(),
            sound_volume: script.float(),
            game_paused: flags & 2 != 0,
            delta_t: script.float(),
        };
        if flags & 1 != 0 {
            let result = budget::apply_2d(&mut waves, &frame);
            waves.write(out);
            out.int("active", result.active);
            out.int("paused", result.paused);
            out.text("loudness", hex(result.total_loudness).as_bytes());
        } else {
            let budget = script.byte() - 20;
            let listener = read_vector(&mut script);
            let result = budget::apply_3d(&mut waves, listener, budget, &frame);
            waves.write(out);
            out.int("audible", result.audible);
            out.int("evicted", result.evicted);
            out.int("paused", result.paused);
            out.int("loud", result.loud);
            out.text("loudness", hex(result.total_loudness).as_bytes());
        }
    }
}

/// A volume with where it goes, and when it has to be there.
struct Volume {
    now: f32,
    target: f32,
    time: i32,
}

impl Volume {
    const START: Self = Self { now: 1.0, target: 1.0, time: 0 };

    fn fade(&mut self, time: i32, delta_t: f32) {
        let rest = (time < self.time).then(|| 1e-3 * (self.time - time) as f32);
        self.now = fade(self.now, self.target, rest, delta_t);
    }
}

struct Scene {
    waves_3d: Waves,
    waves_2d: Waves,
    env: [Option<Wave>; 8],
    /// Wave, volume and frequency.
    music_track: (Option<Wave>, f32, f32),
    music: Volume,
    sound: Volume,
    time: i32,
    listener: Vec3,
    ear: f32,
    history: LoudnessHistory,
}

impl Scene {
    fn advance_all(&mut self, delta_t: f32, paused: bool, out: &mut Dump) {
        let frame = Frame {
            ear_accommodation: self.ear,
            sound_volume: self.sound.now,
            game_paused: paused,
            delta_t,
        };
        let voices = budget::apply_3d(&mut self.waves_3d, self.listener, 16, &frame);
        self.waves_3d.write(out);
        let mut loudness = voices.total_loudness;
        let voices_2d = budget::apply_2d(&mut self.waves_2d, &frame);
        self.waves_2d.write(out);
        loudness += voices_2d.total_loudness;

        let (track, volume, frequency) = &self.music_track;
        if !paused || track.as_ref().is_some_and(|track| track.sticky) {
            self.music.fade(self.time, delta_t);
        }
        if !paused {
            self.sound.fade(self.time, delta_t);
        }
        if let Some(track) = track {
            let mut call = |what, value| {
                out.text("call", format!("{} {what} {}", track.id, hex(value)).as_bytes());
            };
            call("volume", volume * self.music.now);
            call("frequency", *frequency);
        }
        for wave in self.env.iter().flatten() {
            out.text("call", format!("{} volume?", wave.id).as_bytes());
            out.text("call", format!("{} distance?", wave.id).as_bytes());
            loudness += wave.volume / (wave.distance * wave.distance);
        }
        let max = self.history.advance(loudness, delta_t);
        self.ear = accommodate(self.ear, max, delta_t);

        out.int("evicted", voices.evicted);
        out.int("paused", voices.paused + voices_2d.paused);
        out.text("music", hex(self.music.now).as_bytes());
        out.text("sound", hex(self.sound.now).as_bytes());
        out.text("ear", hex(self.ear).as_bytes());
    }
}

fn run_scene(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script::new(data);
    let mut scene = Scene {
        waves_3d: Waves::default(),
        waves_2d: Waves::default(),
        env: Default::default(),
        music_track: (None, 1.0, 1.0),
        music: Volume::START,
        sound: Volume::START,
        time: 0,
        listener: [0.0; 3],
        ear: 0.5,
        history: LoudnessHistory::default(),
    };
    let mut id = 0;
    for _ in 0..4000 {
        if script.done() {
            break;
        }
        match script.below(10) {
            kind @ (0 | 1) => {
                if id < 60 {
                    let waves = if kind == 0 { &mut scene.waves_3d } else { &mut scene.waves_2d };
                    waves.all.push(Wave::new(id, &mut script));
                    id += 1;
                }
            }
            2 => {
                let place = script.below(8) as usize;
                scene.env[place] = script.flag().then(|| Wave::new(200, &mut script));
            }
            3 => {
                let track = script.flag().then(|| Wave::new(300, &mut script));
                scene.music_track = (track, script.float(), script.float());
            }
            kind @ (4 | 5) => {
                let volume = if kind == 4 { &mut scene.music } else { &mut scene.sound };
                volume.target = script.float();
                volume.time = scene.time + script.byte() * 10;
            }
            6 => scene.listener = read_vector(&mut script),
            _ => {
                let long = script.below(4) == 0;
                let ms = if long { script.byte() * 20 } else { script.byte() / 4 };
                scene.time += ms;
                scene.advance_all(ms as f32 * 0.001, script.below(8) == 0, out);
            }
        }
    }
}

fn run_math(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script::new(data);
    for _ in 0..40 {
        let [a, b, c] = read_vector(&mut script);
        let frequency = if script.flag() { 22050 } else { script.bits() as i32 };
        let position = script.bits() as i32;
        let flag = script.flag();
        let size = if script.below(5) == 0 { 0 } else { (script.bits() >> 8) + 100 };
        let values = [
            math::gain_2d(a, flag.then_some(b), c),
            math::gain_3d(a),
            math::reference_distance(a, b),
            math::max_distance(a),
            math::exponential_volume(a),
            math::mixer_adjust(a, b),
            math::listener_gain(a),
            math::pitch_ratio(a * 1000.0, frequency.into()),
            math::device_preview_offset(position as u32, frequency as u32, a),
        ];
        out.text("floats", values.map(hex).join(" ").as_bytes());
        out.int("time", math::time_to_position(a, frequency.into(), script.below(5)));
        out.int("ends", math::should_terminate(position, size, flag));
        out.int("wrapped", math::wrap_position(position, size, flag));
    }
}

fn run_sort(_: &Path, data: &[u8], out: &mut Dump) {
    let mask = data.first().copied().unwrap_or(0);
    let mut items: Vec<_> = data.iter().map(|byte| byte & mask).enumerate().collect();
    qsort(&mut items, |a, b| a.1.cmp(&b.1));
    items.iter().for_each(|item| out.int("from", item.0 as i64));
}

fn run_cache(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script::new(data);
    let cache = PcmCache::default();
    for step in 0..200 {
        if script.done() {
            break;
        }
        let kind = script.below(12);
        let number = script.below(30);
        let folder = if number % 2 != 0 { "Voice/Rob\\" } else { "sound\\" };
        let mut name = format!("{folder}{}", number / 2);
        if script.flag() {
            name = name.to_ascii_uppercase().replace('/', "\\");
        }
        let name = name.as_bytes();
        match kind {
            0..=5 => {
                let mut size = script.byte() as usize * 20000;
                if size > 5_000_000 {
                    size = MAX_ENTRY_BYTES + size % 3;
                }
                out.int("inserted", cache.insert(name, &vec![step as u8; size]));
            }
            6..=8 => {
                let found = cache.find(name);
                out.int("found", found.as_ref().map_or(-1, |pcm| pcm.len() as i64));
                out.int("first", found.map_or(-1, |pcm| pcm[0].into()));
            }
            9 => out.int("contains", cache.contains(name)),
            10 => out.int("evicted", cache.evict(script.byte() as usize * 100_000) as i64),
            _ => {
                if script.below(4) == 0 {
                    cache.clear();
                }
            }
        }
        let stats = cache.stats();
        for value in [stats.entries as u64, stats.bytes as u64, stats.hits, stats.misses] {
            out.int("stat", value as i64);
        }
        out.int("stat", stats.inserts as i64);
        out.int("stat", stats.evictions as i64);
    }
}
