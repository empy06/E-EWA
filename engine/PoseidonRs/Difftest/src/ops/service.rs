//! Comparisons of `poseidon_net::service`; the C++ side is in `oracle/ops/service*.cpp`.

use std::path::Path;

use super::{no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

mod answers;
mod json;

pub const OPS: &[Op] = &[
    op("service_json", "json", json::seeds, json::json),
    op("service_answers", "json", answers::seeds, answers::answers),
];

const fn op(
    name: &'static str,
    extension: &'static str,
    seeds: fn() -> anyhow::Result<Vec<Vec<u8>>>,
    run: fn(&Path, &[u8], &mut Dump),
) -> Op {
    Op { name, extension, seeds, prepare: no_setup, run }
}

/// One of these.
fn pick<'a, T: ?Sized>(rng: &mut Rng, from: &[&'a T]) -> &'a T {
    from[rng.below(from.len())]
}
