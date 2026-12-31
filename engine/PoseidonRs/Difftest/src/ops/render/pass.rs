use std::path::Path;

use poseidon_render::pass::*;

use super::{no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const PASS: Op = Op { name: "render_pass", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(24, 60, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

fn step(script: &mut Script, out: &mut Dump) {
    if script.flag() {
        let descriptor = descriptor(script);
        dump_descriptor(out, &descriptor);
        return;
    }
    let bits = script.bits();
    let spec = LegacySpec::split(bits);
    for group in [spec.routing.bits(), spec.material.bits(), spec.backend.bits(), spec.merge()] {
        out.int("bits", group);
    }
    out.int("on surface", spec.routing.is_on_surface());
    let id = PassId::from(spec);
    out.text("pass id", id.name().as_bytes());
    let ctx = BuildContext {
        is_in_3d_pass: script.flag(),
        is_multitexturing: script.flag(),
        shadow_alpha_ref: script.choice(256) as u8,
        pass_kind_hint: PassKindHint::VALUES[script.choice(3)],
    };
    dump_descriptor(out, &build_render_pass_descriptor(spec, &ctx));
    dump_descriptor(out, &build_render_pass_descriptor(spec, &BuildContext::default()));
    out.text("name", PassId::VALUES[script.choice(10)].name().as_bytes());
}

/// Any combination of values.
pub fn descriptor(script: &mut Script) -> RenderPassDescriptor {
    let shadow = LegacySpec { backend: Backend::IS_SHADOW, ..Default::default() };
    let mut d = match script.choice(3) {
        // With one or two changes, which is what gets past the first rules.
        0 => RenderPassDescriptor::default(),
        1 => build_render_pass_descriptor(shadow, &BuildContext::default()),
        _ => {
            let mut bytes = [0; RenderPassDescriptor::SIZE];
            (0..bytes.len()).for_each(|field| bytes[field] = value(script, field));
            return RenderPassDescriptor::from_bytes(bytes).expect("only values of the fields");
        }
    };
    for _ in 0..script.choice(4) {
        let mut bytes = d.to_bytes();
        let field = script.choice(bytes.len() as u32);
        bytes[field] = value(script, field);
        d = RenderPassDescriptor::from_bytes(bytes).expect("only values of the fields");
    }
    d
}

fn value(script: &mut Script, field: usize) -> u8 {
    const VALUES: [u32; RenderPassDescriptor::SIZE] =
        [11, 4, 4, 3, 3, 2, 4, 4, 5, 2, 2, 2, 2, 6, 256, 2];
    script.choice(VALUES[field]) as u8
}

fn dump_descriptor(out: &mut Dump, descriptor: &RenderPassDescriptor) {
    out.text("descriptor", &descriptor.to_bytes());
    let error = validate_render_pass_descriptor(descriptor).err();
    out.text("error", error.map_or(b"", |error| error.message().to_bytes()));
}
