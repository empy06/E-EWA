use std::path::Path;

use poseidon_core::addon::AddonRegistry;
use poseidon_core::file_cache::{self, FileCachePolicy};
use poseidon_core::lock_cache::{LockField, OPER_ITEM_RANGE};

use super::{no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const ADDON_FS: Op = Op { name: "addon_fs", extension: "bin", seeds, prepare: no_setup, run };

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

    fn read_u16(&mut self) -> Option<u16> {
        let slice = self.data.get(self.pos..self.pos + 2)?;
        self.pos += 2;
        Some(u16::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_bytes(&mut self) -> Option<&'a [u8]> {
        let len = usize::from(self.read_u8()?);
        let slice = self.data.get(self.pos..self.pos + len)?;
        self.pos += len;
        Some(slice)
    }
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_bytes(buf: &mut Vec<u8>, s: &[u8]) {
    let len = s.len().min(255);
    buf.push(len as u8);
    buf.extend_from_slice(&s[..len]);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // Deterministic edge-case script covering saturation, underflow, LRU eviction, and CI addons.
    {
        let mut b = Vec::new();
        push_i32(&mut b, 100); // max_size
        push_i32(&mut b, 3); // max_files

        // Priority
        b.push(2);

        // LockField: underflow, saturate soldier, saturate vehicle, query both.
        b.extend_from_slice(&[1, 3, 5, 1, 0]);
        b.extend_from_slice(&[1, 3, 5, 0, 0]);
        for _ in 0..18 {
            b.extend_from_slice(&[1, 3, 5, 1, 1]);
        }
        b.extend_from_slice(&[0, 3, 5, 1]);
        b.extend_from_slice(&[0, 3, 5, 0]);
        for _ in 0..18 {
            b.extend_from_slice(&[1, 3, 5, 0, 1]);
        }
        b.extend_from_slice(&[0, 3, 5, 1]);
        b.extend_from_slice(&[0, 3, 5, 0]);

        // FileCache should_evict boundary cases.
        for &(sz, max_sz, cnt, max_f) in
            &[(100, 100, 2u16, 2u16), (200, 100, 1, 2), (101, 100, 2, 5), (50, 100, 3, 2)]
        {
            b.push(3);
            push_i32(&mut b, sz);
            push_i32(&mut b, max_sz);
            push_u16(&mut b, cnt);
            push_u16(&mut b, max_f);
        }

        // FileCache LRU insert / touch / evict.
        for &(name, sz) in &[
            (b"a.pbo".as_slice(), 40),
            (b"b.pbo", 40),
            (b"c.pbo", 20),
            (b"a.pbo", 40),
            (b"d.pbo", 30),
            (b"huge.pbo", 500),
        ] {
            b.push(4);
            push_bytes(&mut b, name);
            push_i32(&mut b, sz);
        }
        b.push(5);
        push_bytes(&mut b, b"huge.pbo");
        b.push(5);
        push_bytes(&mut b, b"missing.pbo");

        // AddonRegistry case-sensitive coexistence, exact duplicate overwrite, and clear.
        b.push(6);
        push_bytes(&mut b, b"CA_Wheeled");
        push_bytes(&mut b, b"ca\\wheeled\\");
        b.push(7);
        push_bytes(&mut b, b"ca_wheeled");
        b.push(7);
        push_bytes(&mut b, b"CA_Wheeled");
        b.push(6);
        push_bytes(&mut b, b"ca_wheeled");
        push_bytes(&mut b, b"ca\\wheeled_lower\\");
        b.push(7);
        push_bytes(&mut b, b"CA_Wheeled");
        b.push(7);
        push_bytes(&mut b, b"ca_wheeled");
        b.push(6);
        push_bytes(&mut b, b"CA_Wheeled");
        push_bytes(&mut b, b"ca\\wheeled_v2\\");
        b.push(7);
        push_bytes(&mut b, b"CA_Wheeled");
        b.push(8);
        b.push(7);
        push_bytes(&mut b, b"CA_Wheeled");

        out.push(b);
    }

    // Randomized scripts.
    let names = [
        b"alpha.pbo".as_slice(),
        b"Beta.PBO",
        b"gamma",
        b"CA_Air",
        b"ca_air",
        b"CA_AIR",
        b"delta_01",
    ];
    let prefixes = [b"pfx\\a\\".as_slice(), b"pfx\\b\\", b"mod\\", b""];
    let mut rng = Rng::new(0xadd0_4503);
    for _ in 0..8 {
        let mut b = Vec::new();
        push_i32(&mut b, 50 + rng.below(200) as i32);
        push_i32(&mut b, 1 + rng.below(6) as i32);
        let ops = 25 + rng.below(35);
        for _ in 0..ops {
            let op = rng.below(9) as u8;
            b.push(op);
            match op {
                0 => {
                    b.push(rng.below(OPER_ITEM_RANGE) as u8);
                    b.push(rng.below(OPER_ITEM_RANGE) as u8);
                    b.push(rng.below(2) as u8);
                }
                1 => {
                    b.push(rng.below(OPER_ITEM_RANGE) as u8);
                    b.push(rng.below(OPER_ITEM_RANGE) as u8);
                    b.push(rng.below(2) as u8);
                    b.push(rng.below(2) as u8);
                }
                2 | 8 => {}
                3 => {
                    push_i32(&mut b, rng.below(300) as i32);
                    push_i32(&mut b, rng.below(300) as i32);
                    push_u16(&mut b, rng.below(8) as u16);
                    push_u16(&mut b, rng.below(8) as u16);
                }
                4 => {
                    let n = names[rng.below(names.len())];
                    push_bytes(&mut b, n);
                    push_i32(&mut b, (rng.below(120)) as i32);
                }
                5 | 7 => {
                    let n = names[rng.below(names.len())];
                    push_bytes(&mut b, n);
                }
                6 => {
                    let n = names[rng.below(names.len())];
                    let p = prefixes[rng.below(prefixes.len())];
                    push_bytes(&mut b, n);
                    push_bytes(&mut b, p);
                }
                _ => unreachable!(),
            }
        }
        out.push(b);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let max_size = cur.read_i32().unwrap_or(100);
    let max_files = cur.read_i32().unwrap_or(4);

    let mut lock_field = LockField::new();
    let mut cache = FileCachePolicy::new(max_size, max_files);
    let mut addons = AddonRegistry::new();

    let mut step = 0usize;
    while let Some(op) = cur.read_u8() {
        if step >= 256 {
            break;
        }
        let key = format!("op{step}");
        step += 1;
        match op % 9 {
            0 => {
                let (Some(x), Some(z), Some(s)) = (cur.read_u8(), cur.read_u8(), cur.read_u8())
                else {
                    return;
                };
                let (x, z) = (usize::from(x) % OPER_ITEM_RANGE, usize::from(z) % OPER_ITEM_RANGE);
                out.int(&format!("{key}.locked"), i64::from(lock_field.is_locked(x, z, s != 0)));
            }
            1 => {
                let (Some(x), Some(z), Some(s), Some(l)) =
                    (cur.read_u8(), cur.read_u8(), cur.read_u8(), cur.read_u8())
                else {
                    return;
                };
                let (x, z) = (usize::from(x) % OPER_ITEM_RANGE, usize::from(z) % OPER_ITEM_RANGE);
                lock_field.lock(x, z, s != 0, l != 0);
                out.int(&format!("{key}.cell"), i32::from(lock_field.cell(x, z)));
            }
            2 => {
                out.float(&format!("{key}.prio"), file_cache::priority());
            }
            3 => {
                let (Some(sz), Some(max_sz), Some(cnt), Some(max_f)) =
                    (cur.read_i32(), cur.read_i32(), cur.read_u16(), cur.read_u16())
                else {
                    return;
                };
                out.int(
                    &format!("{key}.evict"),
                    i64::from(file_cache::should_evict(
                        sz,
                        max_sz,
                        usize::from(cnt),
                        usize::from(max_f),
                    )),
                );
            }
            4 => {
                let (Some(name), Some(sz)) = (cur.read_bytes(), cur.read_i32()) else { return };
                let hit = cache.touch_or_insert(name, sz);
                out.int(&format!("{key}.hit"), i64::from(hit));
                out.int(&format!("{key}.size"), cache.size());
                out.int(&format!("{key}.count"), cache.len() as i32);
            }
            5 => {
                let Some(name) = cur.read_bytes() else { return };
                let idx = cache.find(name).map_or(-1, |i| i as i32);
                out.int(&format!("{key}.find"), idx);
            }
            6 => {
                let (Some(name), Some(prefix)) = (cur.read_bytes(), cur.read_bytes()) else {
                    return;
                };
                addons.register(name, prefix);
                out.int(&format!("{key}.reg_len"), addons.len() as i32);
            }
            7 => {
                let Some(name) = cur.read_bytes() else { return };
                match addons.find(name) {
                    Some(info) => {
                        out.int(&format!("{key}.found"), 1);
                        out.text(&format!("{key}.name"), info.name());
                        out.text(&format!("{key}.prefix"), info.prefix());
                    }
                    None => {
                        out.int(&format!("{key}.found"), 0);
                    }
                }
            }
            8 => {
                addons.clear();
                out.int(&format!("{key}.clear_len"), addons.len() as i32);
            }
            _ => unreachable!(),
        }
    }
}
