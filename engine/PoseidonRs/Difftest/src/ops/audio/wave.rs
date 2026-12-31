//! The OpenAL backend: the list of calls it makes. The C++ side is in `oracle/ops/audio_wave.cpp`.
//!
//! [`Shell`] and [`Sound`] stand for what stays C++ in `WaveOAL` and `SoundSystemOAL`.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::{Rc, Weak};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use poseidon_audio::efx;
use poseidon_audio::fake::FakeAl;
use poseidon_audio::pcm_cache::PcmCache;
use poseidon_audio::stream::{Pumped, Samples, Shared};
use poseidon_audio::system::{Environment, Listener, Opened, Place, Reverb, System};
use poseidon_audio::wave::{File, Kind, Step, Wave, WaveState};
use poseidon_audio::Vec3;
use poseidon_formats::wave::WaveFormat;

use super::script::{hex, random, Script};
use crate::dump::Dump;
use crate::ops::{no_setup, Op};

pub const WAVE: Op =
    Op { name: "audio_wave", extension: "bin", seeds, prepare: no_setup, run: run_wave };

pub const EFX: Op =
    Op { name: "audio_efx", extension: "bin", seeds: efx_seeds, prepare: no_setup, run: run_efx };

/// Steps of the script.
const PLAY: u8 = 10;
const COMMIT: u8 = 40;
const PUMP: u8 = 45;
const ADVANCE: u8 = 49;
const FAIL: u8 = 52;

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = random(&[300, 1000, 2000, 3000, 3000, 3000, 3000, 3000]);
    // A sound that plays while it is treated in every way: from file, streamed, from memory.
    let header = [&[1][..], &[88; 12]].concat();
    for (create, sizes) in [(0, 1), (3, 80), (3, 5), (7, 1), (3, 200), (8, 1)] {
        for is_3d in [0, 1] {
            for treatment in 14..40 {
                let mut seed = header.clone();
                // Whole chunks fit into streamed files 23 and 41; 41 ends early, 16 is empty.
                let which = match (create, treatment % 6) {
                    (3, 0) => 23,
                    (3, 1) => 41,
                    (3, 2) => 16,
                    _ => 1 + is_3d * 2,
                };
                seed.extend([create, 0, which, is_3d]);
                if create != 7 {
                    seed.push(sizes);
                }
                seed.extend([27, 0, 88, 88, 88, 88, 88, 88]);
                if treatment % 2 == 0 {
                    seed.extend([26, 0, 1]); // speech starts at once
                    seed.extend([18, 0, treatment % 3]);
                }
                for round in 0..12 {
                    seed.extend([PLAY, 0, COMMIT, 0, PUMP, 0, 1, COMMIT, 0, PUMP, 0, round % 8]);
                    seed.extend([ADVANCE, 0, round % 5, 20 + round, 40, 36, 0, COMMIT, 0]);
                    if round % 3 == 1 {
                        seed.extend([treatment, 0, 60 + round, 100, 90, 80, 70, 60]);
                    }
                }
                seeds.push(seed);
            }
        }
    }
    // What fails, at every place.
    for create in [0, 3, 7] {
        for fail in 0..12 {
            for speech in [0, 1] {
                let mut seed = header.clone();
                seed.extend([56, 0, 1, create, 0, 1, 0]);
                if create != 7 {
                    seed.push(60);
                }
                seed.extend([26, 0, speech, PLAY, 0, FAIL, 0, fail]);
                for _ in 0..5 {
                    seed.extend([COMMIT, 0, PUMP, 0, 1, ADVANCE, 0, 1, 20, 40, PLAY, 0]);
                }
                seed.extend([FAIL, 0, fail, 61, 0, fail % 4, 1, 1, PLAY, 0, COMMIT, 0]);
                seeds.push(seed);
            }
        }
    }
    // Numbers that are at a limit: the value to stop at, an offset of 0, and volumes 1 % apart.
    for number in (30..230).step_by(2) {
        let mut seed = header.clone();
        seed.extend([0, 0, 1, 0, PLAY, 0, COMMIT, 0, 20, 0, number, 21, 0, number - 1, 30, 0, 40]);
        for volume in [number, number + 1, number, number + 2] {
            seed.extend([24, 0, volume, 88]);
        }
        for offset in [number, 5] {
            seed.extend([ADVANCE, 0, 0, offset, 40, 15, 0, 37, 0, PLAY, 0, COMMIT, 0]);
        }
        seed.extend([21, 0, number, 21, 0, number + 1, 36, 0]);
        seeds.push(seed);
    }
    // The start of everything.
    seeds.extend((0..24).map(|fail| [&[204, fail][..], &[88; 40]].concat()));
    seeds.push([&[204, 0][..], &[88; 12], &[56, 0, 1, FAIL, 0, 0, 56, 0, 0, 56, 0, 1]].concat());
    for fail in 0..12 {
        let steps = [FAIL, 0, fail, 56, 0, 1, 56, 0, 1, FAIL, 0, fail, 61, 0, 1, 1, 1];
        seeds.push([&header[..], &steps].concat());
    }
    Ok(seeds)
}

/// A sound file made of a number. It may be shorter than it says.
struct FakeSamples {
    number: i32,
    real: i32,
    log: Sender<String>,
}

impl Samples for FakeSamples {
    fn read(&mut self, offset: i32, to: &mut [u8]) -> i32 {
        // Nobody listens any more if the wave has been deleted.
        let _ = self.log.send(format!("read {offset} {}", to.len()));
        let count = (to.len() as i32).min(self.real - offset);
        for (i, byte) in (offset..offset + count.max(0)).zip(to) {
            *byte = (i * 7 + self.number) as u8;
        }
        count
    }
}

/// The same number always gives the same file.
fn make_file(number: i32, size: i32, log: &Sender<String>) -> File {
    let rates = [22050, 11025, 44100, 7, 0, 1000, 3_000_000_000_u32];
    let channels = if number % 11 == 10 { 0 } else { 1 + number % 2 };
    let bits = match number {
        n if n % 13 == 12 => 0,
        n if n % 3 == 2 => 8,
        _ => 16,
    };
    let rate = rates[(number % if number < 20 { 3 } else { 7 }) as usize];
    let block = channels * bits / 8;
    let format = WaveFormat {
        tag: 1,
        channels: channels as u16,
        samples_per_sec: rate,
        avg_bytes_per_sec: rate.wrapping_mul(block as u32),
        block_align: block as u16,
        bits_per_sample: bits as u16,
        extra_size: 0,
    };
    let real = match number {
        n if n % 7 == 6 => size / 2,
        n if n % 17 == 16 => 0,
        _ => size,
    };
    File { samples: Box::new(FakeSamples { number, real, log: log.clone() }), format, size }
}

/// `SoundSystemOAL`
struct Sound {
    al: FakeAl,
    system: RefCell<System>,
    cache: Arc<PcmCache>,
    waves: RefCell<Vec<Weak<Shell>>>,
    suppressed: RefCell<Vec<Weak<Shell>>>,
    reads: (Sender<String>, Receiver<String>),
}

/// `WaveOAL`
struct Shell {
    sound: Rc<Sound>,
    number: i32,
    wave: RefCell<Wave>,
    shared: Arc<Shared>,
    streamed: bool,
    next: RefCell<Option<Rc<Shell>>>,
    queued: Cell<bool>,
    played: Cell<bool>,
    ended: Cell<bool>,
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.shared.abort();
        self.sound.waves.borrow_mut().retain(|wave| wave.strong_count() > 0);
        self.wave.get_mut().release(&self.sound.al);
    }
}

impl Shell {
    fn new(sound: &Rc<Sound>, number: i32, wave: Wave, streamed: bool) -> Rc<Self> {
        let shell = Rc::new(Self {
            sound: sound.clone(),
            number,
            shared: wave.shared().clone(),
            wave: RefCell::new(wave),
            streamed,
            next: RefCell::default(),
            queued: Cell::new(false),
            played: Cell::new(false),
            ended: Cell::new(false),
        });
        sound.waves.borrow_mut().push(Rc::downgrade(&shell));
        shell
    }

    fn al(&self) -> &FakeAl {
        &self.sound.al
    }

    /// So that reading a file is between the calls of OpenAL where it belongs.
    fn log_reads(&self) {
        self.sound.reads.1.try_iter().for_each(|read| self.al().log(read));
    }

    fn on_play_once(&self) {
        if !self.played.replace(true) {
            self.al().log(format!("on_play {}", self.number));
        }
    }

    fn on_terminate_once(&self) {
        if !self.ended.replace(true) {
            self.al().log(format!("on_terminate {}", self.number));
        }
    }

    fn do_play(&self) {
        let start = || self.wave.borrow_mut().start(self.al(), &mut self.sound.system.borrow_mut());
        let mut step = start();
        if step == Step::Decode {
            self.shared.decode_pcm();
            self.log_reads();
            step = start();
        }
        if step == Step::DecodeChunk {
            self.shared.decode_chunk();
            self.log_reads();
            step = self.wave.borrow_mut().start_stream(self.al());
        }
        match step {
            Step::Started => self.on_play_once(),
            Step::Ended => self.on_terminate_once(),
            _ => (),
        }
    }

    fn do_stop(&self) {
        self.wave.borrow_mut().stop(self.al());
    }

    fn unload(&self) {
        if self.wave.borrow().unload_waits() {
            self.shared.abort();
        }
        self.wave.borrow_mut().unload(self.al());
    }

    fn stop(&self) {
        self.do_stop();
        self.unload();
    }

    fn play(&self) {
        if !self.queued.get() {
            self.wave.borrow_mut().play();
        }
    }

    fn queue(self: &Rc<Self>, predecessor: &Rc<Self>) {
        if Rc::ptr_eq(self, predecessor) {
            return;
        }
        let mut last = predecessor.clone();
        while !Rc::ptr_eq(&last, self) {
            let next = last.next.borrow().clone();
            let Some(next) = next else {
                *last.next.borrow_mut() = Some(self.clone());
                break;
            };
            last = next;
        }
        self.queued.set(true);
    }

    fn follows(self: &Rc<Self>, first: &Rc<Self>) -> bool {
        let mut wave = Some(first.clone());
        while let Some(it) = wave {
            if Rc::ptr_eq(&it, self) {
                return true;
            }
            wave = it.next.borrow().clone();
        }
        false
    }

    fn finish(&self, ends: bool) {
        if ends {
            self.stop();
            self.wave.borrow_mut().finish();
        }
    }

    fn is_stopped(&self) -> bool {
        if self.wave.borrow().wants_playing() {
            return false;
        }
        if self.wave.borrow_mut().poll_stopped(self.al()) {
            self.on_terminate_once();
        }
        !self.wave.borrow().is_playing()
    }

    fn is_terminated(&self) -> bool {
        if self.wave.borrow().wants_playing() {
            return false;
        }
        if self.wave.borrow_mut().poll_terminated(self.al()) {
            self.on_terminate_once();
        }
        if !self.wave.borrow_mut().is_terminated() {
            return false;
        }
        let next = self.next.borrow();
        let Some(next) = next.as_ref() else { return true };
        if next.queued.replace(false) {
            next.play();
        }
        next.is_terminated()
    }

    fn describe(&self, out: &mut Dump) {
        let wave = self.wave.borrow();
        let numbers = [
            wave.state() as i32,
            self.shared.load_state() as i32,
            (wave.gain() <= 1e-20).into(),
            wave.is_waiting().into(),
            wave.is_3d().into(),
            wave.kind() as i32,
            wave.accommodation_enabled().into(),
        ];
        let floats = [
            wave.length(),
            wave.volume(),
            wave.volume_adjust(),
            wave.accommodation(),
            wave.file_max_volume(),
            0.0,
        ];
        let text: Vec<_> = numbers.iter().map(i32::to_string).chain(floats.map(hex)).collect();
        out.text("wave", text.join(" ").as_bytes());
    }
}

impl Sound {
    fn new(al: FakeAl) -> Rc<Self> {
        Rc::new(Self {
            al,
            system: RefCell::default(),
            cache: Arc::default(),
            waves: RefCell::default(),
            suppressed: RefCell::default(),
            reads: channel(),
        })
    }

    fn init(&self) -> bool {
        if self.system.borrow_mut().init(&self.al) != Opened::Yes {
            return false;
        }
        for kind in [Kind::Speech, Kind::Effect, Kind::Music] {
            self.set_volume(kind, 5.0);
        }
        // From the settings that are there at first.
        for kind in [Kind::Music, Kind::Effect, Kind::Speech] {
            self.set_volume(kind, 8.0);
        }
        self.system.borrow().output_device(&self.al);
        true
    }

    fn all(&self) -> Vec<Rc<Shell>> {
        self.waves.borrow().iter().filter_map(Weak::upgrade).collect()
    }

    fn set_volume(&self, kind: Kind, volume: f32) {
        self.system.borrow_mut().set_volume(&self.al, kind, volume);
        for wave in self.all() {
            wave.wave.borrow_mut().update_volume_adjust(&self.al, &self.system.borrow());
        }
    }

    fn commit(&self) {
        for wave in self.all() {
            if wave.wave.borrow().wants_playing() {
                wave.do_play();
                wave.wave.borrow_mut().clear_want_playing();
            }
        }
        for wave in self.all().iter().filter(|wave| wave.streamed) {
            wave.wave.borrow_mut().keep_streaming(&self.al);
        }
    }

    fn pump(&self, between: impl FnOnce()) {
        let mut waves = self.all();
        waves.retain(|wave| wave.streamed && wave.shared.pump(&self.al, true) == Pumped::Decode);
        between();
        for wave in waves {
            wave.shared.decode_queued_chunk();
            wave.log_reads();
        }
    }

    fn enable_reverb(&self, enable: bool) -> bool {
        if enable {
            let result = self.system.borrow_mut().enable_reverb(&self.al);
            return [Reverb::On, Reverb::Already].contains(&result);
        }
        if self.system.borrow().is_reverb_on() {
            for wave in self.all() {
                wave.wave.borrow().detach_reverb(&self.al);
            }
            self.system.borrow_mut().disable_reverb(&self.al);
        }
        false
    }

    fn switch_device(&self, name: &str) -> bool {
        match self.system.borrow_mut().open_next(&self.al, name.as_bytes()) {
            Opened::Yes => (),
            Opened::Already => return true,
            Opened::NoDevice | Opened::NoContext => return false,
        }
        let kinds = [Kind::Music, Kind::Effect, Kind::Speech];
        let volumes = kinds.map(|kind| self.system.borrow().volume(kind));
        let reverb = self.system.borrow().is_reverb_on();
        self.all().iter().for_each(|wave| wave.unload());
        if !self.system.borrow_mut().use_next(&self.al) {
            return false;
        }
        for (kind, volume) in kinds.into_iter().zip(volumes) {
            self.set_volume(kind, volume);
        }
        self.system.borrow_mut().update_context(&self.al);
        if reverb && self.system.borrow().has_reverb() {
            self.enable_reverb(true);
        }
        true
    }

    fn suppress_music(&self) {
        let mut suppressed = self.suppressed.borrow_mut();
        if !suppressed.is_empty() {
            return;
        }
        for shell in self.all() {
            let mut wave = shell.wave.borrow_mut();
            if wave.kind() == Kind::Music && wave.is_playing() {
                suppressed.push(Rc::downgrade(&shell));
                wave.set_preview_mute(&self.al, true);
            }
        }
    }

    fn resume_music(&self) {
        for shell in self.suppressed.borrow_mut().drain(..).filter_map(|wave| wave.upgrade()) {
            shell.wave.borrow_mut().set_preview_mute(&self.al, false);
        }
    }

    fn close(&self) {
        let mut system = self.system.borrow_mut();
        system.disable_reverb(&self.al);
        system.close(&self.al);
    }

    fn describe(&self, out: &mut Dump) {
        let system = self.system.borrow();
        let mut text: Vec<_> = [
            system.volume(Kind::Music),
            system.volume(Kind::Effect),
            system.volume(Kind::Speech),
            system.listener_gain(),
        ]
        .map(hex)
        .into();
        let (mut active_2d, mut active_3d, mut paused) = (0, 0, 0);
        for shell in self.all() {
            let wave = shell.wave.borrow();
            match wave.state() {
                WaveState::Playing | WaveState::WaitingDeferred if wave.is_3d() => active_3d += 1,
                WaveState::Playing | WaveState::WaitingDeferred => active_2d += 1,
                WaveState::Paused => paused += 1,
                _ => (),
            }
        }
        let stats = self.cache.stats();
        let numbers = [
            system.is_reverb_on().into(),
            system.is_suspended().into(),
            active_2d,
            active_3d,
            paused,
            self.suppressed.borrow().len(),
            system.alloc_failures as usize,
            stats.entries,
            stats.hits as usize,
        ];
        text.extend(numbers.iter().map(usize::to_string));
        out.text("system", (text.join(" ") + " ").as_bytes());
    }
}

fn read_vector(script: &mut Script) -> Vec3 {
    [script.float(), script.float(), script.float()]
}

fn set_listener(sound: &Sound, script: &mut Script) {
    let listener = Listener {
        position: read_vector(script),
        velocity: read_vector(script),
        direction: read_vector(script),
        up: read_vector(script),
    };
    sound.system.borrow_mut().set_listener(&sound.al, listener);
}

fn kind_of(kind: i32) -> Kind {
    [Kind::Effect, Kind::Speech, Kind::Music][kind as usize]
}

pub fn write_log(al: &FakeAl, out: &mut Dump) {
    al.take_log().iter().for_each(|call| out.text("call", call.as_bytes()));
}

fn run_wave(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script::new(data);
    let start = script.byte();
    let al = FakeAl::default();
    al.efx.set(start % 4 != 0);
    al.old_list_only.set(start % 5 == 0);
    al.fail_in.set(if start > 200 { script.below(24) } else { 0 });
    let sound = Sound::new(al);
    let al = &sound.al;

    let ready = sound.init();
    write_log(al, out);
    out.int("ready", ready);
    if !ready {
        sound.close();
        write_log(al, out);
        return;
    }
    set_listener(&sound, &mut script);
    write_log(al, out);

    let mut waves: [Option<Rc<Shell>>; 8] = Default::default();
    let mut number = 0;
    for _ in 0..600 {
        if script.done() {
            break;
        }
        let kind = script.below(64);
        let slot = script.below(8) as usize;
        if kind < 10 {
            let which = script.byte();
            let is_3d = script.flag();
            let (cache, log) = (sound.cache.clone(), &sound.reads.0);
            let wave = |name: &str, streamed, size| {
                let file = make_file(which, size, log);
                let system = sound.system.borrow();
                let cache = cache.clone();
                Wave::new(name.as_bytes(), streamed, is_3d, Some(file), cache, &system)
            };
            let wave = match kind {
                0..=2 => {
                    let which = which % 25;
                    let file = make_file(which, which * 1000, log);
                    let name = format!("sound{which}.wss");
                    let system = sound.system.borrow();
                    let cache = cache.clone();
                    Some(Wave::new(name.as_bytes(), false, is_3d, Some(file), cache, &system))
                }
                3..=6 => Some(wave("music.ogg", true, script.byte() * 200)),
                7 => {
                    let file = make_file(which, if which % 5 == 0 { 0 } else { 3000 }, log);
                    let system = sound.system.borrow();
                    Some(Wave::from_memory(is_3d, Some(file), cache.clone(), &system))
                }
                8 => {
                    let delay = script.float();
                    Some(Wave::pause(delay, cache.clone(), &sound.system.borrow()))
                }
                _ => None,
            };
            waves[slot] = None.or(wave.map(|wave| {
                number += 1;
                Shell::new(&sound, number - 1, wave, (3..=6).contains(&kind))
            }));
        } else if kind < 40 {
            let Some(shell) = waves[slot].clone() else { continue };
            let wave = || shell.wave.borrow_mut();
            match kind {
                10..=13 => shell.play(),
                14 => shell.stop(),
                15 => wave().pause_playing(al),
                16 => wave().resume(),
                17 | 18 => {
                    if wave().repeat(script.below(3)) {
                        shell.do_stop();
                        shell.do_play();
                    }
                    wave().apply_looping(al);
                }
                19 => wave().last_loop(al),
                20 => wave().play_until(al, script.float()),
                21 => {
                    if wave().stop_value_reached(script.float()) {
                        shell.stop();
                    }
                }
                22 => {
                    let delta_t = script.float();
                    if !shell.queued.get() {
                        let ends = wave().skip(delta_t);
                        shell.finish(ends);
                    }
                }
                23 => {
                    let delta_t = script.float();
                    if !shell.queued.get() {
                        let ends = wave().advance(delta_t);
                        shell.finish(ends);
                    }
                }
                24 | 25 => {
                    let volume = script.float();
                    wave().set_volume(al, volume, script.float());
                }
                26 => wave().set_kind(al, &sound.system.borrow(), kind_of(script.below(3))),
                27 | 28 => {
                    let position = read_vector(&mut script);
                    wave().set_position(al, position, read_vector(&mut script));
                }
                29 => wave().set_3d(al, script.flag()),
                30 => wave().set_accommodation(al, script.float()),
                31 => wave().enable_accommodation(script.flag()),
                32 => {
                    if let Some(first) = &waves[script.below(8) as usize] {
                        if !first.follows(&shell) {
                            shell.queue(first);
                        }
                    }
                }
                33 => {
                    shell.stop();
                    wave().restart();
                }
                34 => out.int("stopped", shell.is_stopped()),
                35 | 36 => out.int("terminated", shell.is_terminated()),
                37 => out.text("offset", hex(wave().offset_seconds(al)).as_bytes()),
                38 => out.text("pitch", hex(wave().applied_pitch(al)).as_bytes()),
                _ => wave().set_seek(script.float()),
            }
            shell.describe(out);
        } else {
            match kind {
                40..=44 => sound.commit(),
                45..=48 => {
                    let stop = script.below(8) == 0;
                    sound.pump(|| {
                        if let Some(shell) = waves[slot].as_ref().filter(|_| stop) {
                            shell.do_stop();
                        }
                    });
                }
                49..=51 => {
                    let buffers = script.below(5) as usize;
                    let offset = script.byte() * 40 - 200;
                    al.advance(buffers, offset, script.float());
                }
                52 => al.fail_in.set(1 + script.below(12)),
                53 => sound.set_volume(Kind::Music, script.float() * 4.0),
                54 => sound.set_volume(Kind::Effect, script.float() * 4.0),
                55 => sound.set_volume(Kind::Speech, script.float() * 4.0),
                56 => out.int("eax", sound.enable_reverb(script.below(4) != 0)),
                57 => {
                    let place = match script.below(7) {
                        0 => Place::Plain,
                        1 => Place::City,
                        2 => Place::Forest,
                        3 => Place::Mountains,
                        4 => Place::Room,
                        _ => Place::Other,
                    };
                    let size = script.float() * 60.0;
                    let environment = Environment { place, size, density: script.float() };
                    sound.system.borrow_mut().set_environment(al, environment);
                }
                58 => {
                    let preset = script.byte() as usize;
                    let name = efx::names().nth(preset).unwrap_or("Nowhere");
                    let size = script.float() * 60.0;
                    let system = sound.system.borrow();
                    out.int("applied", system.apply_reverb(al, name.as_bytes(), size));
                }
                59 => sound.system.borrow_mut().activate(al, script.flag()),
                60 => sound.system.borrow_mut().set_simulation_running(al, script.flag()),
                61 => {
                    let device = script.below(4);
                    al.devices.set(script.below(3));
                    al.efx.set(script.below(4) != 0);
                    let name = if device == 0 { String::new() } else { format!("device {device}") };
                    out.int("switched", sound.switch_device(&name));
                    out.text("current", &sound.system.borrow().output_device(al));
                    for listed in System::output_devices(al) {
                        out.text("device", &listed);
                    }
                }
                62 => set_listener(&sound, &mut script),
                _ => {
                    if script.flag() {
                        sound.suppress_music();
                    } else {
                        sound.resume_music();
                    }
                }
            }
            sound.describe(out);
        }
        write_log(al, out);
    }
    for wave in &mut waves {
        *wave = None;
    }
    sound.close();
    write_log(al, out);
}

fn efx_seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let sizes = [[0, 0], [2, 128], [50, 7], [200, 0]];
    let names = efx::names().chain(["", "nowhere", "ROOM", "room2", "roo"]);
    Ok(names.flat_map(|name| sizes.map(|size| [&size, name.as_bytes()].concat())).collect())
}

fn run_efx(_: &Path, data: &[u8], out: &mut Dump) {
    let sound = Sound::new(FakeAl::default());
    sound.init();
    sound.enable_reverb(true);
    sound.al.take_log();
    let mut script = Script::new(data);
    let size = script.byte() as f32 + script.byte() as f32 / 256.0;
    let name =
        data.get(2..).unwrap_or_default().split(|&byte| byte == 0).next().unwrap_or_default();
    out.int("applied", sound.system.borrow().apply_reverb(&sound.al, name, size));
    write_log(&sound.al, out);
}
