//! Voice over net. The C++ side is in `oracle/ops/audio_voice.cpp`.

use std::path::Path;

use poseidon_audio::fake::FakeAl;
use poseidon_audio::voice::jitter::{JitterBuffer, Pull};
use poseidon_audio::voice::microphone::{
    self, capture_devices, Capture, Loopback, LOOPBACK_SAMPLES,
};
use poseidon_audio::voice::speaker::{Speaker, FRAME};

use super::script::{hex, random, Script};
use super::wave::write_log;
use crate::dump::Dump;
use crate::ops::{no_setup, Op};

pub const JITTER: Op = Op {
    name: "audio_jitter",
    extension: "bin",
    seeds: jitter_seeds,
    prepare: no_setup,
    run: run_jitter,
};

pub const VOICE: Op = Op {
    name: "audio_voice",
    extension: "bin",
    seeds: voice_seeds,
    prepare: no_setup,
    run: run_voice,
};

fn jitter_seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(random(&[40; 24].iter().chain(&[300; 24]).copied().collect::<Vec<_>>()))
}

fn samples(samples: &[i16]) -> String {
    samples.iter().map(|sample| format!(" {sample}")).collect()
}

fn read_origin(script: &mut Script, next: u64, frame: i32) -> u64 {
    let kind = script.below(8);
    let distance = script.byte() as u64;
    let frame = frame as u64;
    match kind {
        0 => 0,
        1 => next.wrapping_add(distance),
        2 => next.wrapping_sub(distance),
        3 => {
            let low = u64::from(script.bits());
            low | u64::from(script.bits()) << 32
        }
        // The lower 32 bits of this distance look close.
        4 => next.wrapping_add((distance << 28) * frame),
        5 => next.wrapping_sub((distance << 28) * frame),
        6 => next.wrapping_sub(distance % 12 * frame),
        _ => next.wrapping_add(distance % 12 * frame),
    }
}

fn run_jitter(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script::new(data);
    let capacity = script.below(10);
    let frame = 1 + script.below(4);
    let mut buffer = JitterBuffer::new(capacity, frame);
    while !script.done() {
        let kind = script.below(16);
        if kind < 9 {
            let origin = read_origin(&mut script, buffer.next_origin(), frame);
            let pcm = [script.bits() as i16, 1, 2, 3, 4, 5];
            let size = if kind == 8 { script.below(6) } else { frame };
            out.int("push", buffer.push(origin, &pcm[..size as usize]) as u8);
        } else if kind < 15 {
            let mut pcm = [-1; 6];
            let size = if kind == 9 { script.below(7) } else { frame };
            let count = match buffer.pull(&mut pcm[..size as usize]) {
                Pull::Nothing => 0,
                Pull::Frame | Pull::Silence => buffer.frame_size(),
            };
            out.text("pull", format!("{count}{}", samples(&pcm)).as_bytes());
        } else {
            buffer.reset();
        }
        let (buffered, started) = (buffer.buffered(), i32::from(buffer.started()));
        let (next, gaps) = (buffer.next_origin(), buffer.gaps());
        out.text("buffer", format!("{buffered} {started} {next} {gaps}").as_bytes());
    }
}

const PUSH: u8 = 0;
const FEED: u8 = 9;
const INIT: u8 = 18;
const ADVANCE: u8 = 23;
const FAIL: u8 = 26;
const OPEN_CAPTURE: u8 = 27;
const START_CAPTURE: u8 = 29;
const CAPTURED: u8 = 31;
const READ: u8 = 32;
const OPEN_LOOPBACK: u8 = 35;
const TICK: u8 = 37;

fn voice_seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = random(&[200, 600, 1500, 1500, 1500, 1500]);
    // One packet each time, then none until it stops, and the same again. With a failure at
    // every place, also in the beginning, so that it has to do without OpenAL.
    for fail in 0..8 {
        for early in [false, true] {
            let mut seed = Vec::new();
            if early {
                seed.extend([FAIL, 0, fail]);
            }
            seed.extend([21, 0, fail % 5, INIT, 0, 22, 0, 88, 99, 100]);
            for round in 0..2 {
                for i in 0..12 {
                    seed.extend([PUSH, 0, 0, i * 20, 5 + i % 6, FEED, 0]);
                    if i > 5 {
                        seed.extend([ADVANCE, 0, i % 4]);
                    }
                    if i == 7 && round == 0 {
                        seed.extend([FAIL, 0, fail]);
                    }
                }
                (0..34).for_each(|_| seed.extend([FEED, 0]));
            }
            seed.extend([PUSH, 0, 8]);
            (0..9).for_each(|i| seed.extend([i, 5]));
            seed.extend([FEED, 0, FEED, 1, 20, 0, FEED, 0, 19, 0, FEED, 0]);
            seeds.push(seed);
        }
    }
    // The microphone and hearing oneself.
    for fail in 0..8 {
        for early in [false, true] {
            let mut seed = Vec::new();
            if early {
                seed.extend([FAIL, 0, fail]);
            }
            seed.extend([OPEN_LOOPBACK, 0, 9, TICK, 0, OPEN_CAPTURE, 0, fail % 3, 7]);
            seed.extend([OPEN_LOOPBACK, 0, 9, TICK, 0, READ, 0, 50]);
            seed.extend([START_CAPTURE, 0, CAPTURED, 0, 4, READ, 0, 50, READ, 0, 200, 34, 0, fail]);
            for i in 0..10 {
                if i == 3 && !early {
                    seed.extend([FAIL, 0, fail]);
                }
                seed.extend([CAPTURED, 0, 20 + i * 25, TICK, 0, ADVANCE, 0, i % 5]);
            }
            seed.extend([30, 0, TICK, 0, 33, 0, 28, 0]);
            seeds.push(seed);
        }
    }
    Ok(seeds)
}

/// What `VoNReplayer` does with a packet.
fn receive(jitter: &mut JitterBuffer, origin: u64, pcm: &[i16]) {
    if origin == 0 && jitter.started() {
        jitter.reset();
    }
    jitter.push(origin, pcm);
}

/// `VoNSpeakerOpenAL::feed`
fn feed(speaker: &mut Speaker, al: &FakeAl, jitter: Option<&mut JitterBuffer>) -> bool {
    let room = speaker.begin_feed(al);
    let mut pcm = [0; FRAME];
    let mut fed = false;
    if let Some(jitter) = jitter {
        for _ in 0..room {
            if jitter.pull(&mut pcm) == Pull::Nothing {
                break;
            }
            speaker.queue(al, &pcm);
            fed = true;
        }
    }
    speaker.end_feed(al, fed)
}

/// `MicLoopbackOpenAL::tick`
fn tick(loopback: &mut Loopback, al: &FakeAl, capture: &mut Capture) {
    if !loopback.is_open() || !capture.is_capturing() {
        return;
    }
    let room = loopback.begin_tick(al);
    let mut available = capture.available(al);
    for _ in 0..room {
        if available < LOOPBACK_SAMPLES as i32 {
            break;
        }
        let mut pcm = [0; LOOPBACK_SAMPLES];
        let count = capture.read(al, &mut pcm);
        if count == 0 {
            break;
        }
        loopback.queue(al, &pcm[..count]);
        available -= count as i32;
    }
    loopback.end_tick(al);
}

fn run_voice(_: &Path, data: &[u8], out: &mut Dump) {
    let al = &FakeAl::default();
    al.queries_fail.set(false);
    let mut script = Script::new(data);
    let mut channels: [Option<JitterBuffer>; 3] = Default::default();
    let mut origins = [0u64; 3];
    let mut speaker = Speaker::default();
    let mut capture = Capture::default();
    let mut loopback = Loopback::default();

    while !script.done() {
        let kind = script.below(40);
        let channel = script.below(3) as usize;
        match kind {
            0..=8 => {
                for _ in 0..=script.below(9) {
                    let value = script.byte() * 128;
                    let pcm: Vec<i16> =
                        (0..FRAME as i32).map(|i| (value + i * 77) as i16).collect();
                    let frame = FRAME as u64;
                    let origin = &mut origins[channel];
                    let place = script.below(12);
                    *origin = match place {
                        0 => *origin + 2 * frame,
                        1 => *origin + 20 * frame,
                        2 => *origin,
                        3 => 0,
                        _ => *origin + frame,
                    };
                    let late = if place == 4 && *origin > 0 { frame } else { 0 };
                    let jitter =
                        channels[channel].get_or_insert_with(|| JitterBuffer::new(8, FRAME as i32));
                    receive(jitter, *origin - late, &pcm);
                }
                continue;
            }
            9..=17 => {
                let fed = feed(&mut speaker, al, channels[channel].as_mut());
                out.int("fed", fed);
            }
            18 => {
                speaker.init(al);
            }
            19 => speaker.destroy(al),
            20 => speaker.stop(al),
            21 => speaker.set_direct(al, script.below(5) == 0),
            22 => speaker.set_position(al, [script.float(), script.float(), script.float()]),
            23..=25 => al.advance(script.below(8) as usize, 0, 0.0),
            26 => al.fail_in.set(1 + script.below(8)),
            27 => {
                let device = script.below(3);
                let name = if device == 1 { String::new() } else { format!("device {device}") };
                let name = (device != 0).then_some(name.as_bytes());
                out.int("opened", capture.open(al, name, 8000 + script.byte(), 4000));
            }
            28 => capture.close(al),
            29 => capture.start(al),
            30 => capture.stop(al),
            31 => {
                let count = script.byte();
                al.captured.set(count * 40 - 100);
                if count % 3 == 0 {
                    al.next_sample.set(i16::MIN);
                }
            }
            32 => {
                let mut pcm = [0; 300];
                let size = (script.byte() - 3).max(0) as usize;
                let count = capture.read(al, &mut pcm[..size]);
                out.text("read", format!("{count}{}", samples(&pcm[..5])).as_bytes());
            }
            33 => loopback.close(al),
            34 => {
                al.devices.set(script.below(3));
                capture_devices(al).iter().for_each(|name| out.text("device", name));
            }
            35 | 36 => {
                let opened = loopback.open(al, 8000 + script.byte());
                out.int("loopback", opened == microphone::Opened::Yes);
            }
            _ => tick(&mut loopback, al, &mut capture),
        }
        let active = i32::from(speaker.is_active());
        out.text("speaker", format!("{active} {}", hex(speaker.level())).as_bytes());
        let (open, capturing) = (i32::from(capture.is_open()), i32::from(capture.is_capturing()));
        let (rate, available) = (capture.sample_rate(), capture.available(al));
        let text = format!("{open} {capturing} {rate} {available} {}", hex(capture.peak()));
        out.text("capture", text.as_bytes());
        out.int("loopback", loopback.is_open());
        write_log(al, out);
    }
    speaker.destroy(al);
    capture.close(al);
    loopback.close(al);
    write_log(al, out);
}
