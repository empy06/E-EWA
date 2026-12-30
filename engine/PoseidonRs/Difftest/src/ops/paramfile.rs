use std::path::Path;
use std::sync::{Arc, Mutex};

use poseidon_core::serialize::BinLoader;
use poseidon_core::{InStream, OutStream};
use poseidon_formats::paramfile::{
    animation_name, color, config_crc, default_name, find_config_class, font, menu_init_world,
    packed_color, picture_name, shape_name, sound, sound_name, world_name, AccessMode, Class,
    ClassId, ClassMut, Crc32, Entry, Evaluator, Files, FilteredClass, Localizer, OwnerList,
    ParamError, ParamFile, Value, ValueMut, ValueRef, PACKED_WHITE, WHITE,
};

use super::{fixtures, no_setup, Op};
use crate::dump::Dump;
use crate::mutate::Rng;

pub const TEXT: Op =
    Op { name: "paramfile_text", extension: "txt", seeds: texts, prepare: no_setup, run: text };
pub const EVAL: Op =
    Op { name: "paramfile_eval", extension: "txt", seeds: texts, prepare: no_setup, run: eval };
pub const BINARY: Op = Op {
    name: "paramfile_binary",
    extension: "bin",
    seeds: binaries,
    prepare: no_setup,
    run: binary,
};
pub const MERGE: Op =
    Op { name: "paramfile_merge", extension: "txt", seeds: merges, prepare: no_setup, run: merge };
pub const EDIT: Op =
    Op { name: "paramfile_edit", extension: "seed", seeds: edits, prepare: no_setup, run: edit };
pub const EXT: Op =
    Op { name: "paramfile_ext", extension: "txt", seeds: ext_inputs, prepare: no_setup, run: ext };

const SPLIT: &str = "\n====\n";

/// One group per area of the parser, so that damage to one does not hide the others.
const TEXTS: &[&str] = &[
    // Types of values, number formats and quotes.
    "i=42; n=-7; hex=0x1F; HEX=0X1fz; big=2147483648; huge=99999999999999999999; low=-9223372036854775808;
f=1.5; e=1e3; dot=5.; db=db-20; dbase=dbase; inf=-inf; nan=nan; nan2=nan(12); hexf=0x1.8p3; tiny=1e-46;
t=text; q=\"42\"; q2=\"say \"\"hi\"\" now\"; sp=two words ; empty=; quoted=\"\"; half=0.5; third=0.333333343;
round=2.5; g=1234567.5; small=0.0000123; max=3.4e39; plus=+5; lead= 007; minus=-; hash=1#2; zero=-0.0;
exact=0.0078125; key=$STR_NAME; key2=\"$STR\"; key3=\"a$STR\"; tie=0.0000005; wide=16777217; under=1e-40;",
    // Arrays.
    "a[]={}; b[]={1}; c[]={1,2,3}; d[]={1.5,-2,0x10}; e[]={\"x\",y, two words ,\"5\"}; f[]={{1,2},{3,{4,\"z\"}}};
g[] = {1,2,}; h[]={,}; i[]={1;2;3}; j [ ] = { \"$STR_A\" , \"\" }; k[]={db-6,1e10,nan,inf}; l[]={ {} , {} };
m[]={\"a\"\"b\",0.1,1e-9}; n[]={
 1,
 two
 ,3
}; bad[]={1 {2}}; x=1;",
    "class A { a[]={1,2 }; b[]={\"x\" 3}; c=1; }; d=2; e[]=5; f=3; }; g=4;",
    // Inheritance.
    "class Base { x=1; y=\"b\"; list[]={1,2}; class In { deep=1; name=\"in\"; }; };
class Mid: Base { y=\"m\"; class In: In { deep=2; }; };
class Top: Mid { z=3; class In: In { more=1; }; class Own { a=1; }; };
class Other { class Base { x=9; }; class Child: Base { y=1; }; class Far: Mid {}; };
class lower: TOP {}; class Base: Base { x=2; }; w=5;",
    "class A { class B: Missing { x=1; }; y=2; }; class C: D {}; z=3; class E { v=1; }; v=1; class F: v { }; u=2;",
    "class V { x=1; }; class V2: V { class V3: V { y=1; }; class In: V2 { x=5; }; }; class X: V2 { class V3: V3 {}; };",
    // Access modes.
    "access=1; class A { access=3; x=1; f=2.5; t=\"abc\"; l[]={1,2.5,\"s\",{7}}; class In { y=1; }; class Open { access=0; z=1; }; };
class B: A { b=1; }; class C { class D: A {}; access=2; class E { q=1; }; }; class G { Access=3; class H { access=3; }; };
class I { access[]={3}; }; class J { class access { }; }; class K { access=\"3\"; class L: A {access=\"x\";}; }; class M { access=99; };",
    "class A { access=2.5; }; class B { access=0x7fffffff; x=1; }; class C { access=-5; class D { x=1; }; }; class E: B { };",
    // Enums and expressions.
    "enum { one, two, three }; enum Named { four }; x=1; enum { a, b=5, c }; y=2;",
    "class A { enum { p, q=3 }; r=1; }; enum{u,v,}; enum {} ; z=\"$STR_Z\"; enum x; w=1;",
    "a=__EVAL(1+2); b=(3*4); c=\"__EVAL(5)\"; d=\"(6)\"; e=(1); f=__EVAL(ab; g=__EVAL; h=((x)); i=(12345);
l[]={__EVAL(1),(22),\"(333)\",\"__EVAL(4444)\",(5)}; __EXEC(a = 1; b = 2); __EXEC( ); j=1; __EXEC (x);;; k=a+b;",
    "__EXEC \"quoted ) \"); a=1; __EXEC(two\nlines); b=2; __EXEC[x]; c=3; __EXEC(open",
    // Errors, line ends and stray characters.
    "a=1\nb=2\r\nc=\"x\"\nd = \"y\" \n e=5; f=6 g=7;\nh=\nfoo;\ni=1;;; j=2; k 3; l=4;",
    "a=one\n;b=two\n\n  ;c=three\nfour=4;d=5",
    "class A{ x=1; } y=2; class B {}; class C { z } ; w=1; }; ignored=1;",
    "class { x=1; }; class A : { y=1; }; class B B { z=1; }; =5; class C: A: A {}; -=1;",
    "x=1; X=2; class x {}; x[]={1}; class Y {a=1;}; class y {b=1;}; y=1; \"s\"=1; z=\"open",
    "a=\"multi\nline\"; b=\"tail\" x; c=\"tail\"\"\"; d=\"\"\"\"; e=\"\"x; f=\"ab\"\"; g=1; class \"Q\" {}; h=1;",
    "a=\u{1}\u{7f}é; b=\"\t\"; c=a\tb; d\u{b}=\u{c}1; class É {}; e=1;",
    "a=nul\0after; b=2; c=\"q\0r\"; class\0A {}; d=1;",
    "x=0x; y=0xg; z=1e; w=.; v=.5; u=1.e2; t=0x.p1; s=infinit; r=1d; q=\"\t5\"; p=\"5 \"; o=\"0x5 \"; n=d; m=db; k=db1x;",
    "class a { class b { class c { class d { v[]={{{{1}}}}; }; }; }; }; class e: a { class b: b { class c: c { }; }; };",
    "class Long { ", "", " \n", "\"unclosed", "class", "class A", "class A:", "a[", "a[]", "a[]=", "a[]={", "a[]={1", "a=", "enum", "enum{", "__EXEC(",
];

fn texts() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds: Vec<Vec<u8>> = TEXTS.iter().map(|text| (*text).into()).collect();
    // Around the size of the word buffer (2048) and of the one for skipped lines (1024).
    for size in [1023, 1024, 2046, 2047, 2048, 3000] {
        let word = "w".repeat(size);
        seeds.push(format!("a={word}; b=\"{word}\"; c[]={{{word},1}}; d=1;").into());
        seeds.push(format!("a {word}\nb=1; class {{c=1;}};").into());
        seeds.push(
            format!("a={}5; b={}; {}=1;", "0".repeat(size), "1".repeat(size), &word[..500]).into(),
        );
    }
    seeds.push(format!("class {} {{ x=1; class In {{}}; }};", "n".repeat(2047)).into());
    // Many entries, to see that order and lookup do not depend on the number.
    let many = (0..700).map(|i| format!("e{}={i};\n", i * 7 % 650)).collect::<String>();
    seeds.push(format!("class Many {{ {many} }}; class Sub: Many {{ e5=1; }};").into());
    for seed in [1, 3, 5] {
        seeds.push(number_like(&mut Rng::new(seed)).into());
    }
    let depth = 300;
    seeds.push(["class a { x=1; ".repeat(depth), "};".repeat(depth)].concat().into());
    seeds.push(["a[]=", &"{1,".repeat(depth), &"}".repeat(depth), ";"].concat().into());
    seeds.extend(fixtures("config", &["txt"])?);
    seeds.extend(fixtures("cfg", &["cfg"])?);
    for (dir, extension) in [
        ("missions/Tank.Intro", "ext"),
        ("missions/Tank.Intro", "sqm"),
        ("mission_linter/valid-mission", "ext"),
        ("mission_smoke/coop_scenario.abel", "sqm"),
        ("mods-manymags/@manymags/source", "cpp"),
        ("mods-handitem/@handitem/source", "cpp"),
        ("studio", "cpp"),
    ] {
        seeds.extend(fixtures(dir, &[extension])?);
    }
    Ok(seeds)
}

/// Values and array elements made of the characters that occur in numbers.
fn number_like(rng: &mut Rng) -> String {
    const PARTS: [&str; 24] = [
        "0", "1", "5", "9", "25", "4999999", "0", "3", "7", ".", ".", "e", "E", "e-3", "e+4", "-",
        "+", "0x", "x", "p", "p-9", "db", " ", "a",
    ];
    let word = |rng: &mut Rng| -> String {
        (0..=rng.below(6)).map(|_| PARTS[rng.below(PARTS.len())]).collect()
    };
    let mut text = String::new();
    for i in 0..400 {
        text += &format!("v{i}={}; a{i}[]={{{},{}}};\n", word(rng), word(rng), word(rng));
    }
    text
}

fn binaries() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds = fixtures("cfg", &["bin"])?;
    seeds.extend(fixtures("savegame", &["fps"])?);
    for text in texts()? {
        let mut file = ParamFile::new();
        file.parse(&text)?;
        seeds.push(file.to_binary());
    }
    let mut rng = Rng::new(1);
    let mut floats = ParamFile::new();
    for i in 0..500 {
        let (bits, short) = (rng.next() as u32, rng.below(100_000) as f32 / 1000.0);
        floats.root_mut().add_float(format!("bits{i}"), f32::from_bits(bits));
        floats.root_mut().add_float(format!("short{i}"), short);
    }
    seeds.push(floats.to_binary());
    // Older versions, with plain counts and, in version 2, plain indexes.
    for (version, indexes) in [(2, 4), (3, 1), (1, 1), (5, 1)] {
        let mut out = b"\0raP".to_vec();
        out.extend(i32::to_le_bytes(version));
        let index = |out: &mut Vec<u8>, index: u8| {
            out.extend(&[index, 0, 0, 0][..indexes]);
        };
        index(&mut out, 0);
        out.extend(b"file\0\0");
        out.extend(i32::to_le_bytes(3));
        out.extend([1, 2]);
        index(&mut out, 1);
        out.extend(b"access\0\x03\0\0\0");
        out.push(2);
        index(&mut out, 2);
        out.extend(b"list\0");
        out.extend(i32::to_le_bytes(2));
        out.extend(b"\x01\0\0\x20\x40\0");
        index(&mut out, 0);
        out.push(0);
        index(&mut out, 3);
        out.extend(b"Cls\0LIST\0");
        out.extend(i32::to_le_bytes(0));
        out.extend(i32::to_le_bytes(0));
        seeds.push(out.clone());
        // The same with a missing base, to get past the class.
        let base = out.windows(5).position(|w| w == b"LIST\0").expect("written above");
        out[base] = b'x';
        seeds.push(out);
    }
    // A class that inherits from an outer class of its own name, an unknown kind of entry and
    // an unknown type; both count as text.
    seeds.push(
        b"\0raP\x04\0\0\0\0\0\0\x03\0\x01A\0\0\x01\x01\x02\x02x\0\x05\0\0\0\0\x02B\0\0\x01\0\x01a\0\0\x07\x09\x03t\0\x04text\0\0\0\0\0"
            .to_vec(),
    );
    Ok(seeds)
}

fn merges() -> anyhow::Result<Vec<Vec<u8>>> {
    let pairs = [
        ("a=1; b=\"t\"; c=1.5; class A { x=1; };", "a=2.5; b=3; c=\"7\"; d=4; class A { x=\"5\"; y=2; }; e=\"new\"; f=0.1;"),
        ("a[]={1,2}; b=1; class C { l[]={1}; };", "a[]={\"x\",{3}}; class C { l[]={}; m[]={5}; }; b[]={1}; after=1;"),
        ("class A { x=1; }; y=1;", "class A { class B { z=1; }; }; class y { }; after=1;"),
        ("class A { x=1; }; class B { }; class C: A { };", "class A {}; class B: A { y=1; }; class C { z=1; }; class D: B { };"),
        // Its own base.
        ("class O { class In { a=1; }; };", "class In { b=1; }; class P { class In: In { c=1; }; }; class O { class In: In { d=1; }; };"),
        ("class In { a=1; };", "class In { b=1; }; class O { class In: In { c=1; }; };"),
        ("class A { access=1; x=1; l[]={1}; class I { y=1; }; }; class B { access=2; x=1; }; class C { access=3; x=1; class D { access=0; y=1;}; };",
         "class A { x=2; n=1; l[]={2}; m[]={3}; class I { y=2; w=1; }; class J { v=1; }; }; class B { x=2; n=1; }; class C { x=2; class D { y=2; }; };"),
        ("access=1; x=1;", "x=2; y=1; z[]={1}; class A { access=3; q=1; }; class B: A { r=1; };"),
        ("class Base { }; class Has: Base { access=2; }; class Has2: Base { access=1; };", "class New { n=1; }; class Has: New {}; class Has2: New { k=1; };"),
        ("q=1;", "class A { class X { e=1; }; class Y: X { f=1; }; }; class B: A { class Z: X { g=1; }; class Y: Y { h=1; }; };"),
        ("class A { b=1; }; b=2;", "class b { }; class Q: A { }; class A { class b { }; c=1; }; d=1;"),
        ("class A { }; ", "class M { }; class A { class N: M { x=1; }; y=1; };"),
        ("", "a=\"2+2\"; b[]={\"1+1\",1};"),
        ("a=1;", ""),
    ];
    let mut seeds: Vec<Vec<u8>> =
        pairs.iter().map(|(a, b)| format!("{a}{SPLIT}{b}").into()).collect();
    let configs = fixtures("config", &["txt"])?;
    for (i, config) in configs.iter().enumerate() {
        seeds.push([config, SPLIT.as_bytes(), &configs[(i + 3) % configs.len()]].concat());
    }
    Ok(seeds)
}

fn edits() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds: Vec<Vec<u8>> = (0..40)
        .map(|i| {
            let mut rng = Rng::new(i * 7919 + 1);
            (0..4 * [3, 10, 30, 100, 200][i as usize % 5]).map(|_| rng.next() as u8).collect()
        })
        .collect();
    // Every command on every class with an entry that exists there.
    for class in 0..8 {
        let commands =
            (0..21).flat_map(|command| [command, class, (command + class) % 12, command * 5]);
        seeds.push(commands.collect());
    }
    Ok(seeds)
}

fn ext_inputs() -> anyhow::Result<Vec<Vec<u8>>> {
    const CONFIG: &str = "class CfgWorlds { initWorld=\"Eden\"; demoWorld=\"Demo\"; class Eden { worldName=\"worlds\\Eden.wrp\"; };
class Demo { worldName=\"Demo\"; }; class Bare {}; flat=1; };
class CfgFonts { class English { Tahoma=\"Fonts/New\"; t2=\"$STR\"; }; class Czech { x=\"y\"; }; };
class CfgVehicles { access=3; class Tank { w[]={1,2}; }; class Car: Tank { access=3; };
c1[]={1,0.5,0.25,1}; c2[]={2,-1,\"x\",nan}; c3[]={0.501961,0.00196,0.0058824,0.1}; s1[]={\"Fire.WAV\",1,db-20}; s2[]={\\abs\\x,2,3,4}; s3[]={a,b}; s4[]={}; };";
    const LINES: [(&str, &str); 16] = [
        ("Eden", "cfg/CfgVehicles/Tank"),
        ("nowhere", "rsc/CfgVehicles"),
        ("\\Abs\\Name", "cfg/"),
        ("/slash", "CFG/cfgvehicles/car"),
        ("data3d\\Tank", "cfg"),
        ("DATA3D/Tank.p3d", "/x"),
        ("sound/s01.ogg", "other/CfgVehicles"),
        ("Bare", "cfg/CfgVehicles//Tank"),
        ("flat", "rsc/CfgVehicles/Missing/Tank"),
        ("fonts\\Tahoma", "cfg/CfgWorlds/initWorld"),
        ("\\fonts/Tahoma", "cfg/CfgVehicles/Tank/"),
        ("t2", "cfg/CfgFonts"),
        ("", ""),
        ("data3d", "rsc/"),
        ("worlds\\a.b\\c", "cfg//CfgVehicles"),
        ("ANIM\\", "cfg/a/b/c/d"),
    ];
    let mut seeds: Vec<Vec<u8>> =
        LINES.iter().map(|(name, path)| format!("{name}\n{path}\n{CONFIG}").into()).collect();
    seeds
        .extend([240, 247, 248, 254, 255, 256, 400].map(|size| {
            format!("{}\ncfg/{}\n{CONFIG}", "N".repeat(size), "p".repeat(size)).into()
        }));
    seeds.push(
        b"a\nb\nclass CfgWorlds { initWorld=\"\"; demoWorld=1; }; class CfgFonts { English=1; };"
            .to_vec(),
    );
    seeds.push(b"a\nb\nCfgWorlds=1; class CfgFonts { class English { a[]={1}; }; };".to_vec());
    for config in fixtures("config", &["txt"])? {
        seeds.push([b"weapon\ncfg/CfgVehicles\n", &config[..]].concat());
    }
    Ok(seeds)
}

struct Disk;

impl Files for Disk {
    fn read(&self, name: &[u8]) -> Option<Vec<u8>> {
        std::fs::read(std::str::from_utf8(name).ok()?).ok()
    }
}

fn path_bytes(input: &Path) -> &[u8] {
    input.as_os_str().as_encoded_bytes()
}

fn dump_item(item: ValueRef<'_>, out: &mut Dump) {
    let kind = match item.value() {
        Value::Array(_) => {
            out.int("items", item.len() as i64);
            item.items().for_each(|item| dump_item(item, out));
            out.int("end", 0);
            return;
        }
        Value::Text(_) => "text",
        Value::Float(_) => "float",
        Value::Int(_) => "int",
    };
    out.text(kind, &item.raw_text());
    out.text("value", &item.text());
    out.float("f", item.float());
    out.int("i", item.int());
}

fn kind(entry: Entry<'_>) -> &'static str {
    match entry.as_value().map(ValueRef::value) {
        None => "class",
        Some(Value::Array(_)) => "array",
        Some(Value::Text(_)) => "text",
        Some(Value::Float(_)) => "float",
        Some(Value::Int(_)) => "int",
    }
}

fn dump_entry(entry: Entry<'_>, out: &mut Dump) {
    out.text(kind(entry), entry.name());
    if entry.is_array() {
        out.int("access", entry.access().0);
        out.int("size", entry.len() as i64);
        entry.items().for_each(|item| dump_item(item, out));
        if !entry.is_empty() {
            out.text("past end", &entry.at(entry.len()).raw_text());
        }
    }
    out.text("raw", &entry.raw_text());
    out.text("value", &entry.text());
    out.float("f", entry.float());
    out.int("i", entry.int());
    out.int("b", entry.bool());
    if entry.name().len() < 500 {
        out.text("context", &entry.context());
    }
}

fn dump_found(entry: Option<Entry<'_>>, out: &mut Dump) {
    match entry {
        None => out.int("missing", 1),
        Some(entry) => {
            out.text(kind(entry), entry.name());
            out.text("raw", &entry.raw_text());
        }
    }
}

fn crc(class: Class<'_>) -> i64 {
    let mut crc = Crc32::new();
    class.add_to_crc(&mut crc);
    crc.result().into()
}

fn dump_class(class: Class<'_>, owners: &OwnerList, out: &mut Dump) {
    out.text("base", class.base().map_or(b"", Class::name));
    out.int("access", class.access().0);
    out.text("owner", class.owner());
    out.int("visible", class.is_visible(owners));
    out.int("root", 1);
    out.int("checksum", class.has_checksum());
    out.int("to check", class.checked_classes() as i64);
    out.int("crc", crc(class));

    let mut sources = Vec::new();
    for outer in std::iter::successors(class.parent(), |class| class.parent()) {
        sources.push(outer);
        let classes = outer.entries().filter_map(Entry::as_class);
        sources.extend(classes.filter(|c| c.id() != class.id() && class.is_derived_from(*c)));
    }
    for entry in sources.iter().flat_map(|source| source.entries()).take(64) {
        let name = entry.name().to_ascii_uppercase();
        out.text("find", &name);
        dump_found(class.find(&name), out);
        dump_found(class.find_own(&name), out);
        dump_found(FilteredClass::new(class, owners).find(&name), out);
    }

    let filtered = FilteredClass::new(class, owners);
    out.int("visible entries", filtered.len() as i64);
    if let Some(last) = filtered.len().checked_sub(1) {
        out.text("last visible", filtered.entry(last).expect("at least len() entries").name());
    }

    out.int("entries", class.len() as i64);
    for entry in class.entries() {
        dump_entry(entry, out);
        if let Some(class) = entry.as_class() {
            dump_class(class, owners, out);
        }
    }
    out.int("end", 0);
}

fn dump_file(file: &ParamFile, out: &mut Dump) {
    out.text("file", file.name());
    let mut owners = OwnerList::new();
    owners.add("AddonA");
    owners.add("");
    let root = file.root();
    dump_class(root, &owners, out);
    for i in 0..root.checked_classes() {
        out.text("check", root.select_checked_class(i).map_or(b"-", Class::name));
    }
}

/// Merging can make a class its own base. C++ lookups then crash or never end.
fn dump_circular(file: &ParamFile, out: &mut Dump) -> bool {
    let classes = all_classes(file.root());
    let bases = |id: &ClassId| std::iter::successors(Some(file.class(*id)), |class| class.base());
    let circular = classes.iter().filter(|id| bases(id).nth(classes.len()).is_some()).count();
    out.int("circular", circular as i64);
    circular > 0
}

fn dump_saved(file: &ParamFile, out: &mut Dump) {
    let text = file.to_text();
    out.blob("text", &text);
    let binary = file.to_binary();
    out.blob("binary", &binary);
    let mut again = ParamFile::new();
    let _ = again.parse(&text);
    out.blob("text again", &again.to_text());
    let mut again = ParamFile::new();
    let mut f = BinLoader::new(InStream::new(&binary));
    let _ = again.load_classes(&mut f);
    out.int("error", error(&f));
    out.blob("binary again", &again.to_binary());
}

/// `SerializeBinStream::ErrorCode`
fn error(f: &BinLoader<'_>) -> i32 {
    f.error().map_or(0, |e| e as i32 + 1)
}

fn dump_verified(file: &mut ParamFile, out: &mut Dump) {
    file.root_mut().set_access_for_all(AccessMode::VERIFIED);
    out.int("full crc", crc(file.root()));
}

fn text(input: &Path, data: &[u8], out: &mut Dump) {
    let mut file = ParamFile::new();
    let result = file.parse_file(path_bytes(input), &Disk);
    if result == Err(ParamError::TooDeep) {
        return; // C++ crashes
    }
    out.int("result", 0);
    dump_file(&file, out);
    dump_saved(&file, out);
    dump_verified(&mut file, out);

    let mut plain = ParamFile::new();
    plain.parse_plain(data);
    out.int("words", plain.root().len() as i64);
    out.blob("plain", &plain.to_text());
}

/// Its results show the order and arguments of the calls.
#[derive(Clone, Default)]
struct LoggingEvaluator(Arc<Mutex<Vec<u8>>>);

impl LoggingEvaluator {
    fn note(&self, parts: &[&[u8]]) {
        let mut log = self.0.lock().expect("no panics while locked");
        log.extend(parts.concat());
        log.push(b'\n');
    }

    fn take(&self) -> Vec<u8> {
        std::mem::take(&mut *self.0.lock().expect("no panics while locked"))
    }
}

impl Evaluator for LoggingEvaluator {
    fn reset(&mut self) {
        self.note(&[b"new"]);
    }

    fn evaluate_float(&self, expression: &[u8]) -> f32 {
        self.note(&[b"float:", expression]);
        expression.len() as f32 * 1.5
    }

    fn evaluate_string(&self, expression: &[u8]) -> Vec<u8> {
        self.note(&[b"string:", expression]);
        let length = expression.len();
        match length % 4 {
            0 => length.to_string().into(),
            1 => format!("{length}.25").into(),
            2 => Vec::new(),
            _ => {
                let mut text = [b"<", expression, b">"].concat();
                text.truncate(2000);
                text
            }
        }
    }

    fn execute(&mut self, statement: &[u8]) {
        self.note(&[b"exec:", statement]);
    }

    fn set_constant(&mut self, name: &[u8], value: f32) {
        self.note(&[b"set:", name]);
        self.note(&[(value as i32).to_string().as_bytes()]);
    }

    fn load(&mut self, f: &mut BinLoader<'_>) {
        self.note(&[b"load ", f.int().to_string().as_bytes()]);
    }

    fn save(&self, out: &mut OutStream) {
        out.write_i32(77);
    }
}

struct BracketLocalizer;

impl Localizer for BracketLocalizer {
    fn localize(&self, key: &[u8]) -> Vec<u8> {
        [b"[", key, b"]"].concat()
    }
}

fn eval(_: &Path, data: &[u8], out: &mut Dump) {
    let log = LoggingEvaluator::default();
    let new = || ParamFile::with(Box::new(log.clone()), Arc::new(BracketLocalizer));
    let mut file = new();
    let mut input = InStream::new(data);
    if file.parse_from(&mut input).is_err() {
        return;
    }
    out.int("pos", input.tell() as i64);
    out.text("calls", &log.take());
    dump_file(&file, out);

    let mut merged = new();
    merged.root_mut().add_text("expression", "1+2");
    merged.root_mut().update(file.root());
    if dump_circular(&merged, out) {
        return;
    }
    for entry in merged.root().entries() {
        out.float("unbound", entry.float());
    }
    merged.bind();
    dump_file(&merged, out);

    log.take();
    let binary = file.to_binary();
    out.blob("binary", &binary);
    let mut loaded = new();
    let mut f = BinLoader::new(InStream::new(&binary));
    let _ = loaded.load_from(&mut f);
    out.int("rest", f.stream.rest() as i64);
    out.text("calls", &log.take());
    dump_file(&loaded, out);
}

fn binary(input: &Path, data: &[u8], out: &mut Dump) {
    let mut file = ParamFile::new();
    let result = file.load_binary_file(path_bytes(input), &Disk);
    if matches!(result, Err(ParamError::TooDeep | ParamError::TooManyEntries)) {
        return; // C++ crashes or runs out of memory
    }
    out.int("ok", result.is_ok());
    dump_file(&file, out);
    dump_saved(&file, out);
    dump_verified(&mut file, out);

    let mut f = BinLoader::new(InStream::new(data));
    let _ = ParamFile::new().load_classes(&mut f);
    out.int("error", error(&f));
    out.int("pos", f.stream.tell() as i64);
    out.int("fail", f.stream.fail());

    let mut either = ParamFile::new();
    out.int("either", either.load_file(path_bytes(input), &Disk).is_ok());
    out.int("entries", either.root().len() as i64);
}

fn merge(_: &Path, data: &[u8], out: &mut Dump) {
    let split = data.windows(SPLIT.len()).position(|w| w == SPLIT.as_bytes());
    let split = split.unwrap_or(data.len());
    let (mut target, mut source) = (ParamFile::new(), ParamFile::new());
    let parsed = target.parse(&data[..split]);
    let parsed = parsed.and(source.parse(data.get(split + SPLIT.len()..).unwrap_or_default()));
    if parsed.is_err() {
        return;
    }
    source.root_mut().set_owner("AddonA", true);
    for _ in 0..2 {
        target.root_mut().update(source.root());
        if dump_circular(&target, out) {
            dump_file(&target, &mut Dump::default()); // only has to end
            dump_saved(&target, out);
            return;
        }
        dump_file(&target, out);
        dump_saved(&target, out);
    }
}

const NAMES: [&str; 12] =
    ["a", "B", "Car", "tank", "wheels", "speed", "access", "", "A", "TANK", "new", "other"];
const STRINGS: [&str; 20] = [
    "",
    "text",
    "42",
    "-7.5",
    "0x1F",
    "db-10",
    "1e3",
    "$STR",
    " 5",
    "5 ",
    "nan",
    "-inf",
    "say \"hi\"",
    "$STR_X",
    "0x",
    "1e99",
    "2147483648",
    "dbx",
    "$ST",
    "0x1p4",
];
#[allow(clippy::approx_constant, clippy::excessive_precision)] // same digits as in C++
const FLOATS: [f32; 24] = [
    0.0,
    -0.0,
    1.0,
    0.5,
    1.5,
    2.5,
    -2.5,
    3.14159,
    1e-5,
    1e-10,
    1e10,
    1e38,
    1e-45,
    1e6,
    123456.7,
    1234567.0,
    0.0078125,
    2147483648.0,
    -3e9,
    100000.5,
    0.1,
    16777216.0,
    3.16228e-05,
    -1.0 / 3.0,
];
const INTS: [i32; 12] = [0, 1, -1, 2, 3, 4, 100, i32::MAX, i32::MIN, 16777217, 5, -2];

fn collect(class: Class<'_>, classes: &mut Vec<ClassId>) {
    classes.push(class.id());
    class.entries().filter_map(Entry::as_class).for_each(|class| collect(class, classes));
}

fn all_classes(class: Class<'_>) -> Vec<ClassId> {
    let mut classes = Vec::new();
    collect(class, &mut classes);
    classes
}

const EDIT_TARGET: &str = r#"class A { speed = 1; list[] = {1, 2.5, "x", {3, 4}}; class In { t = 1; }; };
class Car: A { speed = "2+3"; class In: In { u = 2; }; wheels[] = {4}; };
class Tank: Car { class Turret { gun = 1.5; }; access = 1; };
class Lock { access = 3; deep = 1; class Down { x = 1; }; };
"#;
const EDIT_SOURCE: &str = r#"class Car { speed = 2.75; wheels[] = {5, 6}; new = 1; };
class Tank: Car { class Turret { gun = 3; ammo = "b"; }; };
class Lock { deep = 2; }; speed = 9; tank = 1; class New: Tank { wheels = 3; };
"#;

fn edit(_: &Path, data: &[u8], out: &mut Dump) {
    let (mut file, mut source) = (ParamFile::new(), ParamFile::new());
    file.parse(EDIT_TARGET.as_bytes()).expect("small file");
    source.parse(EDIT_SOURCE.as_bytes()).expect("small file");
    for command in data.chunks_exact(4).take(200) {
        let &[command, class, name, value] = command else { unreachable!() };
        let command = command % 21;
        out.int("command", command);
        edit_once(&mut file, &source, command, [class, name, value].map(usize::from), out);
    }
    dump_file(&file, out);
    dump_saved(&file, out);
    dump_verified(&mut file, out);
}

fn edit_once(
    file: &mut ParamFile,
    source: &ParamFile,
    command: u8,
    [class, name, value]: [usize; 3],
    out: &mut Dump,
) {
    let classes = all_classes(file.root());
    let id = classes[class % classes.len()];
    let name = NAMES[name % NAMES.len()];
    let list = if value % 2 == 1 { "list" } else { name };
    let text = STRINGS[value % STRINGS.len()];
    let float = FLOATS[value % FLOATS.len()];
    let int = INTS[value % INTS.len()];
    let mode = |count: usize| AccessMode((value % count) as i32 - 1);
    let mut cls = file.class_mut(id);
    match command {
        0 => cls.add_text(name, text),
        1 => cls.add_float(name, float),
        2 => cls.add_int(name, int),
        3 => {
            let added = cls.add_class(name);
            out.text("class", &added.map_or(b"-".to_vec(), |id| file.class(id).context(None)));
        }
        4 | 5 => {
            let array = cls.add_array(name);
            out.int("array", array.is_some());
            if let Some(mut array) = array {
                array.push_text(text);
                array.push_float(float);
                array.push_int(int);
            }
        }
        6 => {
            let entry = cls.as_ref().find_own(name).and_then(Entry::as_class);
            let gone = entry.map_or(Vec::new(), all_classes);
            let used = classes.iter().filter(|id| !gone.contains(id)).any(|&user| {
                gone.iter().any(|&base| file.class(user).is_derived_from(file.class(base)))
            });
            out.int("used", used);
            if !used {
                file.class_mut(id).delete(name);
            }
        }
        7 => cls.set_access(mode(5)),
        8 => cls.set_access_for_all(mode(4)),
        9 => cls.check_inherited_access(),
        10 => cls.set_owner(["", "AddonA", "AddonB"][value % 3], value % 2 == 0),
        11 => {
            let base = file.class(classes[value % classes.len()]);
            if !base.is_derived_from(file.class(id)) {
                let base = base.id();
                file.class_mut(id).set_base(Some(base));
            }
        }
        12..=14 => {
            if let Some(mut entry) = cls.value_mut(name) {
                match command {
                    12 => entry.set_text(text),
                    13 => entry.set_float(float),
                    _ => entry.set_int(int),
                }
            }
        }
        15 | 16 => {
            if let Some(mut entry) = cls.value_mut(list) {
                if command == 15 {
                    entry.set_item_text(value % 7, text);
                } else {
                    entry.set_item_float(value % 7, float);
                }
            }
        }
        17 => {
            let mut entry = cls.value_mut(list);
            let inner = entry.as_mut().and_then(ValueMut::push_array);
            out.int("inner", inner.is_some());
            if let Some(mut inner) = inner {
                inner.push_text(text);
                inner.push_array().expect("new arrays are writable").push_int(int);
                inner.push_float(float);
            }
        }
        18 => add_or_clear(&mut cls, list, value, mode(5), int),
        19 => {
            let sources = all_classes(source.root());
            cls.update(source.class(sources[value % sources.len()]));
        }
        _ => file.bind(),
    }
}

fn add_or_clear(cls: &mut ClassMut<'_>, name: &str, value: usize, mode: AccessMode, int: i32) {
    if value % 3 == 0 {
        if let Some(mut entry) = cls.value_mut(name) {
            entry.clear();
        }
        return;
    }
    if let Some(inner) = cls.as_ref().class(name).map(Class::id) {
        cls.class_mut(inner).set_access(mode);
        return;
    }
    cls.set_array_access(name, mode);
    if let Some(mut entry) = cls.value_mut(name) {
        entry.push_int(int);
    }
}

fn ext(_: &Path, data: &[u8], out: &mut Dump) {
    let line = |from: usize| {
        let rest = data.get(from..).unwrap_or_default();
        rest.iter().position(|&c| c == b'\n').map_or(data.len(), |end| from + end)
    };
    let first = line(0);
    let second = line(first + 1);
    let name = poseidon_core::text::until_nul(&data[..first]);
    let path = poseidon_core::text::until_nul(data.get(first + 1..second).unwrap_or_default());
    for function in [shape_name, animation_name, picture_name, sound_name] {
        out.text("name", &function(name));
    }
    out.text("bare", &default_name(name, b"", b".x"));

    let (mut config, mut resources) = (ParamFile::new(), ParamFile::new());
    if config.parse(&data[second..]).and(resources.parse(&data[second..])).is_err() {
        return;
    }
    resources.root_mut().set_access_for_all(AccessMode::VERIFIED);

    let found = find_config_class(&config, &resources, path);
    out.text("entry", &found.map_or(b"-".to_vec(), |class| class.context(None)));
    out.int("crc", config_crc(&config, &resources, path));
    let worlds = config.root().class("CfgWorlds");
    if let Some(worlds) = worlds.filter(|worlds| worlds.find("initWorld").is_some()) {
        if worlds.find(name).or(worlds.find(worlds.text("initWorld"))).is_some() {
            out.text("world", &world_name(&config, name));
        }
        out.text("menu world", &menu_init_world(&config, false, &|_| false));
    }
    out.text("font", &font(&config, b"English", name).name);

    for id in all_classes(config.root()) {
        for entry in config.class(id).entries().filter(|entry| entry.is_array()) {
            out.text("array", entry.name());
            out.floats("color", &color(entry).unwrap_or(WHITE));
            out.int("packed", packed_color(entry).unwrap_or(PACKED_WHITE));
            out.int("is color", packed_color(entry).is_some());
            out.int("packed", packed_color(entry).unwrap_or(PACKED_WHITE));
            let sound = sound(entry);
            out.int("sound", sound.is_some());
            if let Some(sound) = sound {
                out.text("file", &sound.name);
                let random = [sound.volume_random, sound.frequency_random];
                out.floats("values", &[sound.volume, sound.frequency, random[0], random[1]]);
            }
        }
    }
}
