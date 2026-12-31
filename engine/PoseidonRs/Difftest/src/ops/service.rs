//! Comparisons of `poseidon_net::service`; the C++ side is in `oracle/ops/service*.cpp`.

use std::path::Path;

use super::{no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

mod answers;
mod files;
mod json;
mod master;
mod request;
mod script;
mod xml;

pub const OPS: &[Op] = &[
    op("service_json", "json", json::seeds, json::json),
    op("service_answers", "json", answers::seeds, answers::answers),
    op("service_request", "bin", script::seeds, request::request),
    op("service_master", "bin", script::seeds, master::master),
    op("service_xml", "bin", xml::seeds, xml::xml),
    op("service_ban", "txt", files::addresses, files::ban),
    op("service_checksum", "bin", files::parts, files::checksum),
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
