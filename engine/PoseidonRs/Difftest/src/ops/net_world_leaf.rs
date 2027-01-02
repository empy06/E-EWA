//! Difftest op for `poseidon_net::world`:
//! - `NetworkObject::CalculateErrorCoef`
//! - `CalculateMinMaxAvg`
//! - `NetworkFileTransfer` segment math
//! - `RemoteExecTargetSelector` binary codec

use std::path::Path;

use poseidon_net::world::{
    self, MinMaxAvg, RemoteExecTargetSelector, MAX_REMOTE_EXEC_TARGET_ARRAY_DEPTH,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[NET_WORLD_LEAF];

pub const NET_WORLD_LEAF: Op =
    Op { name: "net_world_leaf", extension: "bin", seeds, prepare: no_setup, run };

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn read_u8(&mut self) -> Option<u8> {
        let &b = self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_i32(&mut self) -> Option<i32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.read_i32()? as u32))
    }

    fn read_vec3(&mut self) -> Option<[f32; 3]> {
        Some([self.read_f32()?, self.read_f32()?, self.read_f32()?])
    }

    fn rest(&self) -> &'a [u8] {
        self.data.get(self.pos..).unwrap_or(&[])
    }
}

fn push_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_vec3(buf: &mut Vec<u8>, v: [f32; 3]) {
    push_f32(buf, v[0]);
    push_f32(buf, v[1]);
    push_f32(buf, v[2]);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Tag 0: CalculateErrorCoef
    for &(pos, cam) in &[
        ([100.0, 200.0, 300.0], [-f32::MAX, 0.0, 0.0]),
        ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        ([20.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        ([12.0, 16.0, 0.0], [0.0, 0.0, 0.0]),
        ([20.001, 0.0, 0.0], [0.0, 0.0, 0.0]),
        ([40.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        ([10.5, -25.25, 33.75], [-5.0, 12.0, -7.5]),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 0);
        push_vec3(&mut b, pos);
        push_vec3(&mut b, cam);
        out.push(b);
    }

    // Tag 1: CalculateMinMaxAvg
    let mma_cases: &[&[(f32, f32)]] = &[
        &[],
        &[(-5.0, 2.0), (-10.0, 3.0)],
        &[(0.0, 0.0), (10.0, 0.0)],
        &[(10.0, 1.0), (20.0, 3.0), (15.5, 2.5)],
        &[(f32::MIN_POSITIVE, 1.0), (1.0, 1.0)],
    ];
    for samples in mma_cases {
        let mut b = Vec::new();
        push_u8(&mut b, 1);
        push_i32(&mut b, samples.len() as i32);
        for &(val, w) in *samples {
            push_f32(&mut b, val);
            push_f32(&mut b, w);
        }
        out.push(b);
    }

    // Tag 2: File transfer segment math
    for &(total_size, max_seg, seg_events) in &[
        (0, 1024, &[][..]),
        (-10, 1024, &[][..]),
        (1, 1024, &[(0u8, 1i32), (0u8, 1i32)][..]),
        (1024, 1024, &[(0, 1024)][..]),
        (1025, 1024, &[(0, 1024), (0, 1024), (1, 1)][..]),
        (2500, 1024, &[(0, 1024), (1, 1024), (2, 452), (1, 1024)][..]),
        (i32::MAX, 1024, &[][..]),
    ] {
        let mut b = Vec::new();
        push_u8(&mut b, 2);
        push_i32(&mut b, total_size);
        push_i32(&mut b, max_seg);
        push_i32(&mut b, seg_events.len() as i32);
        for &(idx, sz) in seg_events {
            push_u8(&mut b, idx);
            push_i32(&mut b, sz);
        }
        out.push(b);
    }

    // Tag 3: RemoteExecTargetSelector raw wire decode + re-encode
    let valid_nested = RemoteExecTargetSelector::Array(vec![
        RemoteExecTargetSelector::Scalar(-42),
        RemoteExecTargetSelector::Object { creator: 3, id: 99 },
        RemoteExecTargetSelector::Group { creator: 7, id: 123 },
        RemoteExecTargetSelector::Array(vec![]),
    ]);
    let mut valid_bytes = world::encode_remote_exec_target_selector(&valid_nested).unwrap();
    let mut valid_with_trailing = valid_bytes.clone();
    valid_with_trailing.extend_from_slice(&[0xde, 0xad, 0xbe, 0xef]);

    // Depth == 16 (valid) and 17 (invalid)
    let mut depth_16 = Vec::new();
    for _ in 0..MAX_REMOTE_EXEC_TARGET_ARRAY_DEPTH {
        push_i32(&mut depth_16, 3);
        push_i32(&mut depth_16, 1);
    }
    push_i32(&mut depth_16, 0);
    push_i32(&mut depth_16, 7);

    let mut depth_17 = Vec::new();
    for _ in 0..=MAX_REMOTE_EXEC_TARGET_ARRAY_DEPTH {
        push_i32(&mut depth_17, 3);
        push_i32(&mut depth_17, 1);
    }
    push_i32(&mut depth_17, 0);
    push_i32(&mut depth_17, 7);

    let mut over_count = Vec::new();
    push_i32(&mut over_count, 3);
    push_i32(&mut over_count, 257);

    let mut neg_count = Vec::new();
    push_i32(&mut neg_count, 3);
    push_i32(&mut neg_count, -1);

    let mut bad_kind = Vec::new();
    push_i32(&mut bad_kind, 99);

    let mut truncated_scalar = Vec::new();
    push_i32(&mut truncated_scalar, 0);
    truncated_scalar.extend_from_slice(&[1, 2]);

    for payload in [
        std::mem::take(&mut valid_bytes),
        valid_with_trailing,
        depth_16,
        depth_17,
        over_count,
        neg_count,
        bad_kind,
        truncated_scalar,
        Vec::new(),
    ] {
        let mut b = Vec::with_capacity(1 + payload.len());
        push_u8(&mut b, 3);
        b.extend_from_slice(&payload);
        out.push(b);
    }

    Ok(out)
}

fn dump_float(out: &mut Dump, key: &str, value: f32) {
    out.float(key, if value.is_nan() { f32::from_bits(0x7fc0_0000) } else { value });
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => {
            let (Some(pos), Some(cam)) = (cur.read_vec3(), cur.read_vec3()) else { return };
            let coef = world::calculate_error_coef(pos, cam);
            dump_float(out, "coef", coef);
        }
        1 => {
            let Some(count) = cur.read_i32() else { return };
            if !(0..=64).contains(&count) {
                return;
            }
            let mut mma = MinMaxAvg::new();
            for _ in 0..count {
                let (Some(v), Some(w)) = (cur.read_f32(), cur.read_f32()) else { return };
                mma.sample(v, w);
            }
            dump_float(out, "min", mma.get_min());
            dump_float(out, "max", mma.get_max());
            dump_float(out, "avg", mma.get_avg());
        }
        2 => {
            let (Some(total_size), Some(max_seg), Some(n_events)) =
                (cur.read_i32(), cur.read_i32(), cur.read_i32())
            else {
                return;
            };
            if max_seg <= 0 || !(0..=32).contains(&n_events) {
                return;
            }
            let seg_count = world::file_transfer_segment_count(total_size, max_seg);
            out.int("seg_count", i64::from(seg_count));
            let mut flags = [false; 8];
            let mut received_bytes = 0_i32;
            let mut remaining = seg_count;
            let mut last_done = remaining <= 0;
            for _ in 0..n_events {
                let (Some(idx), Some(sz)) = (cur.read_u8(), cur.read_i32()) else { return };
                if (idx as usize) < flags.len() {
                    last_done = world::apply_received_file_transfer_segment(
                        &mut flags[idx as usize],
                        sz,
                        &mut received_bytes,
                        &mut remaining,
                    );
                }
            }
            out.int("received_bytes", i64::from(received_bytes));
            out.int("remaining", i64::from(remaining));
            out.int("done", i64::from(last_done));
        }
        3 => {
            let raw = cur.rest();
            match world::decode_remote_exec_target_selector(raw) {
                Some(sel) => {
                    out.int("ok", 1);
                    if let Some(encoded) = world::encode_remote_exec_target_selector(&sel) {
                        out.blob("encoded", &encoded);
                    } else {
                        out.int("reencode_ok", 0);
                    }
                }
                None => {
                    out.int("ok", 0);
                }
            }
        }
        _ => {}
    }
}
