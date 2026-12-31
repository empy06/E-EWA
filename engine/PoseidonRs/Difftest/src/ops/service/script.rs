//! Reading an input as a script; the counterpart of `oracle/ops/service_script.hpp`.

use crate::mutate::Rng;

/// Reads steps and their numbers from the bytes of an input. Gives zeros when they run out.
pub struct Script<'a>(pub &'a [u8]);

impl Script<'_> {
    pub fn done(&self) -> bool {
        self.0.is_empty()
    }

    pub fn byte(&mut self) -> i32 {
        let Some((&first, rest)) = self.0.split_first() else { return 0 };
        self.0 = rest;
        first.into()
    }

    pub fn flag(&mut self) -> bool {
        self.byte() % 2 != 0
    }

    pub fn below(&mut self, limit: i32) -> i32 {
        self.byte() % limit
    }

    pub fn int(&mut self) -> i32 {
        const ODD: [i32; 10] = [0, 1, -1, 2302, 8, 65535, 65536, i32::MAX, i32::MIN, 14];
        match self.byte() {
            kind @ 0..=199 => ODD[kind as usize % ODD.len()],
            _ => (0..4).fold(0, |bits, i| bits | self.byte() << (8 * i)),
        }
    }

    pub fn long(&mut self) -> i64 {
        let high = i64::from(self.int());
        high << 32 | i64::from(self.int() as u32)
    }

    pub fn text(&mut self) -> Vec<u8> {
        const USUAL: [&str; 24] = [
            "",
            "https://master.example",
            "http://master.example/",
            "master.example",
            "/",
            "https://",
            "http://",
            "HTTPS://a",
            "10.0.0.5:2302",
            "[::1]:2302",
            ":2302",
            "host:",
            "host: +7x",
            "host:-5",
            "host:4294967298",
            "host:99999999999999999999",
            "host:-99999999999999999999",
            "a:b:1",
            "client",
            "coop 8 & more",
            "effects-pack",
            "\"quoted\\\"\n",
            "\u{e9}~_-.",
            "10.0.0.5",
        ];
        match self.byte() {
            kind @ 0..=191 => USUAL[kind as usize % USUAL.len()].into(),
            kind => (0..kind % 24).map(|_| self.byte() as u8).collect(),
        }
    }
}

/// Random steps. As a number takes few bytes, all steps come up, in all orders.
pub fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut rng = Rng::new(0x5e41);
    let sizes = [20, 100, 100, 300, 300, 300, 1000, 1000, 3000, 3000];
    Ok(sizes.iter().map(|&size| (0..size).map(|_| rng.next() as u8).collect()).collect())
}
