//! The network code: sessions (`NetTransportNet`) and packets (`Legacy`). Both sides are the C++ program of
//! `oracle/net`, built without and with `POSEIDON_USE_RUST`, on a network that is made up and
//! writes down every packet. Here are only the scripts, which `oracle/net` reads.

use super::{no_setup, Op};
use crate::mutate::Rng;

pub const OPS: &[Op] = &[
    // Nothing is lost.
    op("net_calm", || Ok(random(0xca13, &[60, 200, 200, 500, 500, 1000, 1000, 2000]))),
    // Packets are lost, doubled, late or damaged, and lines are slow.
    op("net_rough", || Ok(random(0x5709, &[100, 300, 300, 600, 600, 1000, 1000, 2000, 2000]))),
    // Somebody also sends packets with bad intentions.
    op("net_hostile", || Ok(random(0x4057, &[100, 200, 300, 300, 600, 600, 1000, 1000]))),
    // Peers and channels without sessions. All of the above, by the first bytes of the script.
    op("net_channel", || {
        Ok(random(0xc4a7, &[60, 100, 200, 300, 300, 600, 600, 1000, 1000, 2000, 2000, 4000]))
    }),
    // The same, with more messages than a channel takes.
    op("net_limits", || Ok(random(0x11a1, &[400, 400, 400, 500, 500, 600, 600, 800]))),
];

const fn op(name: &'static str, seeds: fn() -> anyhow::Result<Vec<Vec<u8>>>) -> Op {
    Op { name, extension: "bin", seeds, prepare: no_setup, run: |_, _, _| unreachable!() }
}

fn random(seed: u64, sizes: &[usize]) -> Vec<Vec<u8>> {
    let mut rng = Rng::new(seed);
    sizes.iter().map(|&size| (0..size).map(|_| rng.next() as u8).collect()).collect()
}
