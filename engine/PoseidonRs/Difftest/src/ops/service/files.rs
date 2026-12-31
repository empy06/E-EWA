//! Banned addresses, player numbers and checksums of files.

use std::path::Path;

use poseidon_net::service::ban::{ban_mode, format_ipv4, parse_ipv4, read_list, write_list};
use poseidon_net::service::checksum::of_part;
use poseidon_net::service::identity::player_id;

use super::pick;
use crate::dump::Dump;
use crate::mutate::Rng;

const PIECES: [&[u8]; 40] = [
    b"1.2.3.4",
    b"8.8.8.8",
    b"255.255.255.255",
    b"0.0.0.0",
    b"10.0.0.1",
    b"192.168.1.50",
    b"1.2.3.4 ",
    b" 1.2.3.4",
    b"\t8.8.8.8\t",
    b"001.2.3.4",
    b"0001.2.3.4",
    b"1.2.3.256",
    b"1.2.3",
    b"1.2.3.4.5",
    b"1..2.3",
    b"999.1.1.1",
    b"1.2.3.4x",
    b"x1.2.3.4",
    b"-1.2.3.4",
    b"1.2.3.-4",
    b"id",
    b"ID",
    b"ip",
    b"Ip",
    b"both",
    b"id ",
    b"i",
    b"ipx",
    b"",
    b"  ",
    b"# comment",
    b"d41d8cd98f00b204e9800998ecf8427e",
    b" machine id\t",
    b"\xe9\xff",
    b"trident:client1",
    b".",
    b"1.2.3.4\0x",
    b"\0",
    b"1.2.3.",
    b"1.2.3.0",
];

pub fn addresses() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut rng = Rng::new(0xba2);
    let mut seeds = vec![PIECES.join(&b"\n"[..]), PIECES.join(&b"\r\n"[..]), Vec::new()];
    for size in [1, 1, 2, 3, 5, 10, 20, 40, 40] {
        let mut text = Vec::new();
        for _ in 0..size {
            text.extend(pick(&mut rng, &PIECES));
            text.extend(pick(&mut rng, &[&b"\n"[..], b"\n", b"\r\n", b"\r\n", b"\r", b" ", b""]));
        }
        seeds.push(text);
    }
    Ok(seeds)
}

pub fn ban(input: &Path, data: &[u8], out: &mut Dump) {
    // As std::getline: nothing after the last line end is no line.
    let lines = data.strip_suffix(b"\n").unwrap_or(data);
    for line in lines.split(|&c| c == b'\n').take(if data.is_empty() { 0 } else { usize::MAX }) {
        let address = parse_ipv4(line);
        out.int("ok", address.is_some());
        out.int("address", address.unwrap_or(77));
        out.text("text", format_ipv4(address.unwrap_or(77)).as_bytes());
        out.int("mode", ban_mode(line) as i32);
        out.int("player", player_id(line) as i64);
    }
    let list = read_list(&std::fs::read(input).unwrap());
    out.int("count", list.len() as i64);
    list.iter().for_each(|&address| out.int("address", address));
    out.text("saved", &write_list(&list));
    out.int("missing", 0);
}

pub fn parts() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut rng = Rng::new(0xc2c);
    let mut seeds = Vec::new();
    let limits = [0, 1, -1, 8, 50, 99, 100, 101, 1000, i32::MAX, i32::MIN, -100];
    for offset in limits {
        for size in limits {
            let mut data: Vec<u8> = [offset.to_le_bytes(), size.to_le_bytes()].concat();
            data.extend((0..92).map(|_| rng.next() as u8));
            seeds.push(data);
        }
    }
    seeds.push(b"123456789".to_vec());
    seeds.push(vec![0; 70_000]);
    Ok(seeds)
}

pub fn checksum(_: &Path, data: &[u8], out: &mut Dump) {
    let mut part = [0; 8];
    let size = data.len().min(8);
    part[..size].copy_from_slice(&data[..size]);
    let number = |at: usize| i32::from_le_bytes(part[at..at + 4].try_into().unwrap());
    out.int("part", of_part(data, number(0), number(4)));
    out.int("start", of_part(data, 0, number(4)));
    out.int("all", of_part(data, 0, i32::MAX));
}
