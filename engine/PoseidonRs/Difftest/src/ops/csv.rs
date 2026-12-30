use std::path::Path;

use poseidon_core::InStream;
use poseidon_formats::csv::{read_all, read_cell, read_row};

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const READ: Op =
    Op { name: "csv", extension: "csv", seeds: tables, prepare: no_setup, run: read };

fn tables() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = fixtures("stringtable", &["csv"])?;
    // Random text in which nearly every byte matters.
    let alphabet = b"\"\"\"\"\"\",,,\r\r\n\n  \t\x0b\x0cab\0\xff";
    let mut rng = Rng::new(5);
    for size in [1, 2, 3, 10, 100, 100, 1000, 1000] {
        seeds.push((0..size).map(|_| alphabet[rng.below(alphabet.len())]).collect());
    }
    Ok(seeds)
}

fn dump_stream(out: &mut Dump, stream: &InStream<'_>) {
    out.int("pos", stream.tell() as i64);
    out.int("eof", stream.eof());
}

fn read(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cells = InStream::new(data);
    for _ in 0..20 {
        out.text("cell", &read_cell(&mut cells));
        dump_stream(out, &cells);
        cells.get();
    }
    let mut rows = InStream::new(data);
    while let Some(row) = read_row(&mut rows) {
        out.int("row", row.len() as i64);
        row.iter().for_each(|cell| out.text("cell", cell));
        dump_stream(out, &rows);
    }
    dump_stream(out, &rows);
    out.int("rows", read_all(&mut InStream::new(data)).len() as i64);
}
