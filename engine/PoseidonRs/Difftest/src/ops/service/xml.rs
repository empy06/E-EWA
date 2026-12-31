//! Squad files.

use std::path::Path;

use poseidon_core::InStream;
use poseidon_net::service::xml::{next, Event, Step};

use super::pick;
use crate::dump::Dump;
use crate::mutate::Rng;
use crate::ops::fixtures;

const PIECES: [&[u8]; 58] = [
    b"<",
    b"<",
    b"</",
    b"/>",
    b">",
    b">",
    b">",
    b"<>",
    b"/",
    b"=",
    b"\"",
    b"\"",
    b"'",
    b" ",
    b" ",
    b"\n",
    b"\r\n",
    b"\t",
    b"\0",
    b"a",
    b"member",
    b"id",
    b"<squad nick=\"x\">",
    b"</squad>",
    b"<member id='1' nick=\"n\"/>",
    b" b=\"c\"",
    b" b = 'c'",
    b" b=c",
    b" b",
    b"&amp;",
    b"&APOS;",
    b"&quot;",
    b"&lt;",
    b"&gt;",
    b"&#65;",
    b"&#60;",
    b"&#0;",
    b"&#10;",
    b"&#32;",
    b"&#300;",
    b"&#-1;",
    b"&#x41;",
    b"&#39;",
    b"&#34;",
    b"&#99999999999999999999;",
    b"&what;",
    b"&",
    b";",
    b"&;",
    b"<?xml version=\"1.0\"?>",
    b"<!-- > -->",
    b"<a-b>",
    b"\xff",
    b"\xe9t",
    b"text",
    b"  \n  ",
    b"0",
    b"<1>",
];

pub fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = Vec::new();
    for text in fixtures("xml", &["xml"])? {
        for limit in [0, 3] {
            seeds.push([&[limit], &text[..]].concat());
        }
    }
    let mut rng = Rng::new(0xa31);
    for size in [1, 2, 3, 4, 5, 6, 8, 8, 10, 10, 15, 15, 20, 30, 30, 60, 60, 100, 100, 300, 300] {
        let mut text = vec![if rng.below(4) == 0 { rng.below(6) as u8 } else { 0 }];
        (0..size).for_each(|_| text.extend(pick(&mut rng, &PIECES)));
        seeds.push(text);
    }
    // Around the sizes of the buffers.
    for size in [254, 255, 256, 257, 2046, 2047, 2048, 2049] {
        let long = "x".repeat(size);
        let text =
            format!("\0<{long} {long}='{long}'>{long}&amp; </{long}><a b='&#{long};{long}'>");
        seeds.push(text.into());
        let spaces = " ".repeat(size);
        seeds.push(format!("\0y{spaces}\nz{spaces}<a b='{spaces}&amp;'/>&{long};<b>").into());
    }
    Ok(seeds)
}

pub fn xml(_: &Path, data: &[u8], out: &mut Dump) {
    let Some((&limit, text)) = data.split_first() else { return };
    let mut stream = InStream::new(text);
    let mut left = i64::from(limit);
    let mut aborted = false;
    out.int("start", 0);
    let ok = loop {
        if aborted {
            break true;
        }
        let events = match next(&mut stream) {
            Step::Events(events) => events,
            Step::EndOfDocument => {
                out.int("end", 0);
                break true;
            }
            Step::Failed => break false,
        };
        for event in events {
            match event {
                Event::Start { name, attributes } => {
                    out.text("element", &name);
                    for (name, value) in attributes {
                        out.text("name", &name);
                        out.text("value", &value);
                    }
                }
                Event::End(name) => out.text("close", &name),
                Event::Characters(text) => out.text("text", &text),
            }
            left -= 1;
            aborted |= left == 0;
        }
    };
    out.int("ok", ok);
    out.int("pos", stream.tell() as i64);
    out.int("eof", stream.eof());
    out.int("fail", stream.fail());
}
