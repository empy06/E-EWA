//! Ported from `tests/unit/engine/Poseidon/IO/ParamFile/` and `IO/test_paramFile*.cpp`. The
//! tests there of the preprocessor and of expressions check nothing or belong to those parts.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use poseidon_core::serialize::SerializeError;

use super::*;

fn parse(text: &str) -> ParamFile {
    let mut file = ParamFile::new();
    file.parse(text.as_bytes()).expect("not too deep");
    file
}

/// Follow a path of classes, and check the values at its end: `A/B: x=1 y=text`, `-` for none.
fn check(file: &ParamFile, expected: &[&str]) {
    for line in expected {
        let (path, values) = line.split_once(": ").expect("path: values");
        let names = path.split('/').filter(|name| !name.is_empty());
        let class = names.fold(file.root(), |class, name| {
            class.class(name).unwrap_or_else(|| panic!("no class {name} for {line}"))
        });
        for value in values.split(' ') {
            let (name, want) = value.split_once('=').expect("name=value");
            let entry = class.find(name);
            let found = entry.map_or("-".into(), |entry| {
                let items = entry.items().map(|item| item.text().into_owned()).collect::<Vec<_>>();
                let text =
                    if entry.is_array() { items.join(&b","[..]) } else { entry.text().into() };
                String::from_utf8(text).expect("ASCII")
            });
            assert_eq!(found, want, "{line}: {name}");
        }
    }
}

fn names(file: &ParamFile) -> Vec<&str> {
    let names = file.root().entries().map(|entry| entry.name());
    names.map(|name| std::str::from_utf8(name).expect("ASCII")).collect()
}

struct Memory(HashMap<Vec<u8>, Vec<u8>>);

impl Memory {
    fn new(files: &[(&str, &[u8])]) -> Self {
        Self(files.iter().map(|(name, data)| (name.as_bytes().into(), data.to_vec())).collect())
    }
}

impl Files for Memory {
    fn read(&self, name: &[u8]) -> Option<Vec<u8>> {
        self.0.get(name).cloned()
    }

    fn preprocess(&self, name: &[u8]) -> Option<Vec<u8>> {
        self.read(name).filter(|data| !data.starts_with(b"#error"))
    }
}

fn fixture(name: &str) -> ParamFile {
    let path = format!("{}/../../../tests/fixtures/config/{name}", env!("CARGO_MANIFEST_DIR"));
    let mut file = ParamFile::new();
    file.parse(&std::fs::read(path).expect("fixture")).expect("not too deep");
    file
}

#[test]
fn values_and_arrays() {
    let file = parse(
        r#"  value1   =   123  ;
	t = "a ""b"" c"; f = 3.5; n = -42; e = 1.5e2; words = some words ; code = "42";
        a[] = {1, 2, 3}; b[] = {"alpha", bravo,
            2.5,}; none[] = {}; nested[] = {{1,2},{3,{}}}; last=12.34.56;"#,
    );
    check(
        &file,
        &["/: VALUE1=123 f=3.5 n=-42 e=150 a=1,2,3 b=alpha,bravo,2.5 none= last=12.34.56 x=-"],
    );
    let root = file.root();
    assert_eq!(root.text("t"), &b"a \"b\" c"[..]);
    assert_eq!(root.text("words"), &b"some words"[..]);
    assert!(matches!(root.find("code").unwrap().as_value().unwrap().value(), Value::Text(_)));
    assert_eq!((root.int("code"), root.float("code"), root.bool("code")), (42, 42.0, true));
    assert_eq!((root.int("none"), root.float("missing"), root.bool("words")), (0, 0.0, false));

    let nested = root.find("nested").unwrap();
    assert_eq!((nested.len(), nested.at(0).len(), nested.at(1).at(0).int()), (2, 2, 3));
    assert!(nested.at(1).at(1).is_empty());
    assert_eq!(nested.at(1).at(1).at(0).text(), &b""[..], "null pointer in C++");
    assert_eq!(root.find("a").unwrap().at(7).int(), 1, "the first element past the end");
}

#[test]
fn inheritance() {
    let file = parse(
        "class Base { value = 100; other = 50; items[] = {1, 2, 3}; class Inner { deep = 1; }; };
         class Derived: Base { value = 200; new = 5; };
         class Third: derived { items[] = {10}; class Inner: Inner { more = 2; }; };
         class Outer { class Base { value = 1; }; class Inside: Base {}; class Far: Third {}; };",
    );
    check(
        &file,
        &[
            "Base: value=100 new=-",
            "Derived: value=200 other=50 items=1,2,3 Derived=-",
            "Third: value=200 other=50 items=10",
            "Third/Inner: deep=1 more=2",
            "Outer/Inside: value=1 other=-",
            "Outer/Far: new=5",
        ],
    );
    let root = file.root();
    let class = |name: &str| root.class(name).unwrap();
    assert_eq!(class("Third").base().unwrap().name(), b"Derived");
    assert!(class("Third").is_derived_from(class("Base")));
    assert!(class("Base").is_derived_from(class("Base")));
    assert!(!class("Base").is_derived_from(class("Third")));
    assert!(class("Derived").find_own("other").is_none());
    let far = class("Outer").class("Far").unwrap();
    assert_eq!(far.context(Some(b"x")), b"/Outer/Far.x");
    assert_eq!(far.parent().unwrap().parent().unwrap().id(), ClassId::ROOT);
    assert_eq!(class("Third").find("value").unwrap().context(), b"value/", "as in C++");
}

/// What is left after an error depends on where the parser happens to go on.
#[test]
fn errors_end_only_the_innermost_class() {
    for (text, left, is_clean) in [
        ("class D: Missing { v=1; }; w=2; x=3;", "", false),
        ("class S: S { v=1; };", "", false),
        ("a=1; class A2 { x=1; bad; }; b=2;", "a A2", false),
        ("a=1; class A2 { x=1; bad x;\n y=1; }; b=2;", "a A2 y", false),
        ("a=1; a=2; A[]={}; b=3;", "a b", false),
        ("a=1; }; b=2;", "a", false),
        ("a = 123", "", false),
        ("a[] = {1, 2", "", false),
        ("class T { v=1;", "T", true),
        ("m[][] = {{1}}; a=1;", "", false),
        ("a=1;\nnot a value here\nb=2;", "a", false),
        ("a=1; class In {}; b=2", "a In", false),
        ("enum { a, b, }; x=1;", "x", true),
        // The value of an enum constant confuses the C++ parser.
        ("enum { a = 1, b }; x=1;", "", false),
    ] {
        let mut file = ParamFile::new();
        let messages = file.parse(text.as_bytes()).expect("not too deep");
        assert_eq!(names(&file).join(" "), left, "{text}");
        assert_eq!(messages.is_empty(), is_clean, "{text}: {messages:?}");
    }
}

#[test]
fn unterminated_strings_end_with_the_file() {
    for text in [&[0x22, 0x0b, 0x22, 0x22, 0x22, 0xfe, 3, 0, 0x0a][..], b"x[]={\"abc", b"x=\"abc"] {
        let mut file = ParamFile::new();
        file.parse(text).expect("not too deep");
        assert!(file.root().is_empty());
    }
}

#[test]
fn plain_text() {
    let mut file = ParamFile::new();
    file.parse_plain(b" one \"two \"\"2\"\"\" 3\r\n;four");
    check(&file, &["/: Line1=one Line3=3 Line4=;four Line5=-"]);
    assert_eq!(file.root().text("line2"), &b"two \"2\""[..]);
}

#[test]
fn files() {
    let mut good = parse("a=1;");
    good.set_name("cfg/good.bin");
    let files = Memory::new(&[
        ("good.bin", &good.to_binary()),
        ("text.cpp", b"b=2;"),
        ("bad.cpp", b"#error"),
        ("one two", b"one two"),
    ]);
    let mut file = parse("old=1;");
    assert_eq!(file.parse_file(b"missing", &files), Ok(vec![]));
    assert_eq!((names(&file), file.name()), (vec!["old"], &b"missing"[..]));
    assert_eq!(file.parse_file(b"bad.cpp", &files), Err(ParamError::Preprocess));
    file.parse_file(b"text.cpp", &files).unwrap();
    assert_eq!((names(&file), file.name()), (vec!["b"], &b"text.cpp"[..]));

    file.load_binary_file(b"good.bin", &files).unwrap();
    assert_eq!((names(&file), file.name()), (vec!["a"], &b"cfg/good.bin"[..]), "stored name");
    let wrong = ParamError::Binary(SerializeError::BadFileType);
    assert_eq!(file.load_binary_file(b"text.cpp", &files), Err(wrong));
    assert!(file.root().is_empty());
    file.load_file(b"text.cpp", &files).unwrap();
    assert_eq!(names(&file), ["b"]);
    assert_eq!(file.load_binary_file(b"missing", &files), Err(ParamError::NotFound));
    assert_eq!(file.load_file(b"missing", &files), Ok(vec![]), "BUG-001 in the C++ tests");

    file.root_mut().add_int("kept", 1);
    file.set_name("text.cpp");
    file.reload(&files).unwrap();
    assert_eq!(names(&file), ["kept", "b"]);
    file.parse_plain_file(b"one two", &files).unwrap();
    assert_eq!(names(&file), ["kept", "b", "Line1", "Line2"]);
}

#[test]
fn editing() {
    let mut file = ParamFile::new();
    let mut root = file.root_mut();
    root.add_text("text", "Hello");
    root.add_int("int", 42);
    root.add_float("float", 3.25);
    root.add_text("", "no name");
    root.add_text("n".repeat(1023), "long name");
    let mut array = root.add_array("list").unwrap();
    array.push_int(1);
    array.push_text("two");
    array.push_float(3.5);
    let mut inner = array.push_array().unwrap();
    inner.push_int(4);
    array.set_item_text(1, "2");
    array.set_item_float(5, 0.5);
    let class = root.add_class("Class").unwrap();
    assert_eq!(root.add_class("CLASS"), Some(class));
    assert_eq!(root.add_class("text"), None);
    let inside = root.class_mut(class).add_class("Inside").unwrap();
    root.class_mut(inside).add_int("deep", 1);
    assert_eq!(file.root().text(""), &b"no name"[..]);
    assert_eq!(file.root().text("N".repeat(1023)), &b"long name"[..]);
    check(&file, &["/: text=Hello INT=42 float=3.25 list=1,2,3.5,,,0.5", "class/inside: deep=1"]);

    // Setting does not change the type.
    let mut root = file.root_mut();
    root.add_float("text", 1.5);
    root.add_float("int", 2.5);
    root.add_text("float", "9");
    root.value_mut("list").unwrap().set_int(1);
    assert!(root.value_mut("Class").is_none());
    check(&file, &["/: text=1.500000 int=2 float=3.25 list=1,2,3.5,,,0.5"]);

    let mut root = file.root_mut();
    root.value_mut("list").unwrap().clear();
    root.delete("INT");
    root.delete("missing");
    root.delete("class");
    check(&file, &["/: list= int=- class=-"]);
    file.clear();
    assert!(file.root().is_empty());
}

/// Adding an entry that is inherited changes the class it is inherited from.
#[test]
fn adding_changes_inherited_entries() {
    let mut file = parse("class A { x=1; l[]={1}; class C {}; }; class B: A { y=1; };");
    let b = file.root().class("B").unwrap().id();
    let mut class = file.class_mut(b);
    class.add_int("x", 5);
    class.add_array("l").unwrap().push_int(7);
    let c = class.add_class("C").unwrap();
    class.add_int("z", 3);
    check(&file, &["A: x=5 l=7 z=-", "B: x=5 z=3"]);
    assert_eq!(file.class(c).parent().unwrap().name(), b"A");

    let a = file.root().class("A").unwrap().id();
    file.class_mut(b).delete("x");
    check(&file, &["B: x=5"]);
    file.class_mut(b).set_base(None);
    check(&file, &["B: x=- y=1"]);
    file.class_mut(b).set_base(Some(a));
    file.root_mut().delete("A");
    check(&file, &["B: x=5"]); // a dangling pointer in C++
}

#[test]
fn access_modes() {
    let mut file = parse("class A { x=1; l[]={1}; class In { y=1; }; };");
    let a = file.root().class("A").unwrap().id();
    for (mode, expected) in [
        (AccessMode::READ_WRITE, "A: x=2 new=1 l= m= N=- c=1"),
        (AccessMode::ADD_ONLY, "A: x=1 new=1 l= m= N=- c=1"),
        (AccessMode::READ_ONLY, "A: x=1 new=- l=1 m=- N=- c=1"),
        (AccessMode::VERIFIED, "A: x=1 new=- l=1 m=- N=- c=1"),
    ] {
        let mut file = parse("class A { x=\"1\"; l[]={1}; class In { y=1; }; };");
        let mut class = file.class_mut(a);
        class.set_access(mode);
        assert_eq!(class.add_array("l").is_some(), mode < AccessMode::READ_ONLY);
        class.add_text("x", "2");
        class.add_text("new", "1");
        class.add_array("m");
        class.add_int("c", 1); // numbers do not care
        assert_eq!(class.add_class("Cls").is_some(), mode < AccessMode::READ_ONLY);
        check(&file, &[expected]);
    }

    file.root_mut().set_access_for_all(AccessMode::READ_ONLY);
    let class = file.root().class("A").unwrap();
    assert_eq!(class.class("In").unwrap().access(), AccessMode::READ_ONLY);
    assert_eq!(class.find("l").unwrap().access(), AccessMode::DEFAULT);
    let mut class = file.class_mut(a);
    class.set_array_access("l", AccessMode::ADD_ONLY);
    let mut list = class.value_mut("l").unwrap();
    list.push_int(2);
    assert!(list.push_array().is_none());
    check(&file, &["A: l=1"]);
}

#[test]
fn inherited_access() {
    let file = parse(
        "class P { access = 2; class Child { v=1; }; }; class Base { access = 1; };
         class Derived: Base {}; class Free {}; class Text { access = \"3\"; class T: Base {}; };
         class Case { Access = 3; }; class Array { access[] = {3}; };",
    );
    let access = |path: &str| {
        path.split('/').fold(file.root(), |class, name| class.class(name).unwrap()).access().0
    };
    let paths = ["P/Child", "Derived", "Free", "Text", "Text/T", "Case", "Array"];
    assert_eq!(paths.map(access), [2, 1, -1, 3, 1, -1, 0]);

    let mut file = ParamFile::new();
    let parent = file.root_mut().add_class("Parent").unwrap();
    let child = file.class_mut(parent).add_class("Child").unwrap();
    file.class_mut(parent).set_access(AccessMode::READ_ONLY);
    file.class_mut(child).check_inherited_access();
    assert_eq!(file.class(child).access(), AccessMode::READ_ONLY);
}

#[test]
fn owners_and_visibility() {
    let mut file = parse("class A { class In {}; }; class B { class In {}; }; v=1; w=2;");
    let [a, b] = ["A", "B"].map(|name| file.root().class(name).unwrap().id());
    file.class_mut(a).set_owner("AddonA", true);
    file.class_mut(b).set_owner("AddonB", false);
    let inner = file.class(b).class("In").unwrap();
    assert_eq!(
        (file.class(a).class("in").unwrap().owner(), inner.owner()),
        (&b"addona"[..], &b""[..])
    );

    let mut owners = OwnerList::new();
    owners.add("ADDONA");
    owners.add("addona");
    assert_eq!(owners.addons(), [b"addona"]);
    let root = FilteredClass::new(file.root(), &owners);
    assert!(root.find("A").is_some() && root.find("B").is_none() && root.find("v").is_some());
    assert!(root.class("A").unwrap().find_own("In").is_some());
    assert!(file.class(a).is_visible(&owners) && !inner.is_visible(&owners));
    // One entry is hidden, but the wrong one is out of reach.
    assert_eq!(root.len(), 3);
    assert_eq!([0, 1, 2].map(|i| root.entry(i).unwrap().name()), [&b"A"[..], b"B", b"v"]);

    struct Shown;
    impl Visibility for Shown {
        fn root(&self, _: Class<'_>) -> bool {
            true
        }
        fn member(&self, _: Class<'_>, entry: Entry<'_>) -> bool {
            entry.name() == b"v"
        }
    }
    let root = FilteredClass::new(file.root(), &Shown);
    assert!(root.find("v").is_some() && root.find("w").is_none());
}

#[test]
fn merging() {
    for (target, source, expected) in [
        ("a=old; b=1;", "a=new; c[]={1};", &["/: a=new b=1 c=1"][..]),
        ("a=1; f=1.5; t=\"x\";", "a=2.5; f=\"9\"; t=0.5;", &["/: a=2 f=1.5 t=0.500000"]),
        (
            "class C { top=1; class N { v=10; }; }; l[]={1,2};",
            "class C { top=2; class N { v=20; w=30; }; }; l[]={3};",
            &["C: top=2", "C/N: v=20 w=30", "/: l=3"],
        ),
        // An add-only class gets new classes and arrays, even after an array that is locked.
        (
            "class C { access=1; v=1; items[]={}; class Old { x=1; }; };",
            "class C { v=2; n=1; items[]={1}; class Old { x=2; y=1; }; class New { z=1; }; };",
            &["C: v=1 n=- items=", "C/Old: x=1 y=-", "C/New: z=1"],
        ),
        (
            "class C { access=2; v=1; };",
            "class C { v=2; class N {}; }; a=1;",
            &["C: v=1 N=-", "/: a=1"],
        ),
        // Bases come from the source.
        (
            "class B { v=1; }; class D: B {}; class E: B {};",
            "class New { v=2; }; class D: New {}; class E {}; class F: D { w=1; };",
            &["D: v=2", "E: v=-", "F: v=2 w=1"],
        ),
        // A different kind of entry ends the merge of this class, but not of others.
        ("class C { x=1; }; y=1;", "class C { class x {}; z=1; }; y=2;", &["C: x=1 z=-", "/: y=2"]),
        ("a=1;", "class a {}; b=1;", &["/: a=1 b=-"]),
    ] {
        let mut file = parse(target);
        let source = parse(source);
        for _ in 0..2 {
            let messages = file.root_mut().update(source.root());
            assert!(messages.is_empty(), "{messages:?}");
            check(&file, expected);
        }
    }
}

#[test]
fn merge_problems() {
    // The new class hides the one it inherits from, and becomes its own base.
    let mut file = parse("class In { a=1; };");
    file.root_mut().update(parse("class In {}; class O { class In: In { b=1; }; };").root());
    let class = file.root().class("O").unwrap().class("In").unwrap();
    assert_eq!(class.base().unwrap().id(), class.id());
    assert!(class.find("a").is_none() && class.class("b").is_none());
    assert!(!class.is_derived_from(file.root().class("In").unwrap()));

    // A base that is a value here.
    let mut file = parse("Base=1;");
    let source = parse("class O { class Base {}; class D: Base {}; }; ");
    let messages = file.root_mut().update(source.root().class("O").unwrap());
    assert!(messages.is_empty() && file.root().find("D").is_none());

    // Merged texts are expressions only after `bind`.
    struct Length;
    impl Evaluator for Length {
        fn evaluate_float(&self, expression: &[u8]) -> f32 {
            expression.len() as f32
        }
    }
    let mut file = ParamFile::with(Box::new(Length), Arc::new(NoStringtable));
    file.root_mut().update(parse("t=\"1+1\"; a[]={\"1+1+1\"};").root());
    let read = |file: &ParamFile| file.root().int("t");
    assert_eq!(read(&file), 0);
    file.bind();
    assert_eq!(read(&file), 3);
    assert_eq!(file.root().find("a").unwrap().at(0).float(), 5.0);
}

#[test]
fn text_output() {
    let mut file = parse(
        "s=\"say \"\"x\"\"\"; i=-3; f=0.1; big=1e30; tiny=1e-9; whole=2.0; inf=inf;
         a[]={1,2.5}; e[]={}; t[]={x,1}; n[]={{1,2},{\"y\"}};
         class Out { x=1; class In {}; }; class New: Out { };",
    );
    let text = "s=\"say \"\"x\"\"\";\r\ni=-3;\r\nf=0.100000;\r\nbig=1000000015047466219876688855040.000000;\r\n\
        tiny=9.99999972e-10;\r\nwhole=2.000000;\r\ninf=inf;\r\na[]={1,2.500000};\r\ne[]={};\r\n\
        t[]=\r\n{\r\n\t\"x\",\r\n\t1\r\n};\r\n\
        n[]=\r\n{\r\n\t{1,2},\r\n\t\r\n{\r\n\t\"y\"\r\n}\r\n};\r\n\
        class Out\r\n{\r\n\tx=1;\r\n\tclass In\r\n\t{\r\n\t};\r\n};\r\nclass New: Out\r\n{\r\n};\r\n";
    assert_eq!(String::from_utf8(file.to_text()).unwrap(), text);
    file.parse(text.as_bytes()).unwrap();
    assert_eq!(String::from_utf8(file.to_text()).unwrap(), text);
}

#[test]
fn binary_round_trip() {
    let text = "a=1; b=2.5; c=\"text\"; l[]={1,2.5,\"text\",{3,{}}};
        class Base { x=1; access=1; class In {}; }; class D: Base { y=\"text\"; class In: In {}; };";
    let mut file = parse(text);
    file.set_name("dir/file");
    for i in 0..200 {
        file.root_mut().add_text(format!("entry{i}"), format!("value{}", i % 150));
    }
    let data = file.to_binary();
    assert!(data.starts_with(b"\0raP\x04\0\0\0\0dir/file\0\0"));
    let mut loaded = ParamFile::new();
    loaded.load_binary(&data).unwrap();
    assert_eq!(loaded.to_text(), file.to_text());
    assert_eq!(loaded.to_binary(), data);
    assert_eq!(loaded.name(), b"dir/file");
    check(&loaded, &["D: x=1 y=text", "/: entry199=value49"]);
    assert_eq!(loaded.root().class("D").unwrap().access(), AccessMode::ADD_ONLY);

    // Cut off anywhere it still gives a result, and an error unless only variables are missing.
    for end in 0..data.len() {
        let result = loaded.load_binary(&data[..end]);
        assert_eq!(result.is_ok(), end >= data.len() - 4, "{end}");
    }
}

#[test]
fn damaged_binaries() {
    const HEADER: &[u8] = b"\0raP\x04\0\0\0";
    let error = |body: &[u8]| ParamFile::new().load_binary(&[HEADER, body].concat());
    let structure = Err(ParamError::Binary(SerializeError::FileStructure));
    for body in [
        &b"\0\0\0\xff\xff\xff\xff\x07"[..], // count
        b"\0\0\0\x80",
        b"\xff\xff\xff\xff\x07",                            // index of a text
        b"\0\0x\0",                                         // base of the root
        b"\0\0\0\x02\x01\x02\x01v\0\0\0\0\0\0\x02c\0v\0\0", // base is a value
    ] {
        assert_eq!(error(body), structure, "{body:?}");
    }
    let mut file = parse("old=1;");
    let version = file.load_binary(b"\0raP\x01\0\0\0\0\0\0\0");
    assert_eq!(version, Err(ParamError::Binary(SerializeError::BadVersion)));
    let corrupt = file.load_binary(b"CORRUPT DATA NOT A VALID BINARY FORMAT");
    assert_eq!(corrupt, Err(ParamError::Binary(SerializeError::BadFileType)));
    assert!(file.root().is_empty());

    // Nested arrays, each of which claims to be as long as the rest of the file. The elements
    // past the end would add up to millions, and more with every byte.
    const PADDING: usize = 8000;
    let mut body = b"\0\0\0\x01\x02\x01a\0".to_vec();
    for level in (0..400).rev() {
        let rest = PADDING + level * 3;
        body.extend([rest as u8 | 0x80, (rest >> 7) as u8, 3]);
    }
    body.resize(body.len() + PADDING, 0);
    assert_eq!(error(&body), Err(ParamError::TooManyEntries));
}

/// In the main thread of a program there is more stack than the 2 MiB of a test.
#[test]
fn nesting_is_limited() {
    let classes = |n: usize| ["class a { x=1; ".repeat(n), "};".repeat(n)].concat();
    let arrays = |n: usize| ["a[]=", &"{1,".repeat(n), &"}".repeat(n), ";"].concat();
    // The root counts as one level.
    for text in [classes(MAX_DEPTH - 1), arrays(MAX_DEPTH - 1)] {
        let file = parse(&text);
        let saved = file.to_text();
        assert_eq!(parse(std::str::from_utf8(&saved).unwrap()).to_text(), saved);
        let binary = file.to_binary();
        let mut loaded = ParamFile::new();
        loaded.load_binary(&binary).unwrap();
        assert_eq!(loaded.to_binary(), binary);
        let mut merged = ParamFile::new();
        merged.root_mut().update(file.root());
        merged.root_mut().set_access_for_all(AccessMode::VERIFIED);
        merged.bind();
        merged.root().add_to_crc(&mut Crc32::new());
        assert!(merged.root().has_checksum());
        assert!(merged.root().select_checked_class(0).is_some());
    }
    let mut file = ParamFile::new();
    for text in [classes(MAX_DEPTH), arrays(MAX_DEPTH), arrays(1_000_000)] {
        assert_eq!(file.parse(text.as_bytes()), Err(ParamError::TooDeep));
        assert!(file.root().is_empty());
    }
    let mut data = b"\0raP\x04\0\0\0".to_vec();
    data.extend(b"\0\0\0\x01".iter().chain(b"\0\0\0\x01".iter().cycle().take(40_000)));
    assert_eq!(file.load_binary(&data), Err(ParamError::TooDeep));
}

#[test]
fn checksums() {
    let crc = |file: &ParamFile| {
        let mut crc = Crc32::new();
        file.root().add_to_crc(&mut crc);
        crc.result()
    };
    let file = parse(
        "class A { access=3; t=\"ab\"; i=1; f=1.5; l[]={2,\"c\"}; class Open { access=0; x=1; }; };
         class B: A {}; class C { x=1; }; class D { class E { access=3; }; };",
    );
    let mut content = b"ab".to_vec();
    content.splice(0..0, 3i32.to_le_bytes()); // `access` itself comes first
    content.extend(1i32.to_le_bytes());
    content.extend(1.5f32.to_le_bytes());
    content.extend(2i32.to_le_bytes());
    content.extend(b"cABA");
    content.extend(3i32.to_le_bytes());
    content.extend(b"E");
    assert_eq!(crc(&file), Crc32::of(&content));
    assert_eq!(crc(&parse("a=1;")), 0);

    let root = file.root();
    let checked = |name: &str| root.class(name).unwrap().has_checksum();
    assert_eq!(["A", "B", "C", "D"].map(checked), [true, true, false, true]);
    assert_eq!(root.checked_classes(), 5);
    let selected = (0..6).map(|i| root.select_checked_class(i).map(Class::name));
    let expected = [Some(&b"A"[..]), Some(b"B"), Some(b"E"), Some(b"D"), Some(b""), None];
    assert!(selected.eq(expected));
}

struct Table(AtomicU32);

impl Localizer for Table {
    fn localize(&self, key: &[u8]) -> Vec<u8> {
        let czech = self.generation() % 2 == 0;
        match key {
            b"STR_BURST" if czech => "Davka",
            b"STR_BURST" => "Burst",
            b"STR_NESTED" => "$STR_BURST",
            _ => return [b"$", key].concat(),
        }
        .into()
    }

    fn generation(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }

    fn decode(&self, text: Vec<u8>) -> Vec<u8> {
        text.iter().map(|&c| if c == 0xc8 { b'C' } else { c }).collect()
    }
}

#[test]
fn localization() {
    let table = Arc::new(Table(AtomicU32::new(1)));
    let mut file = ParamFile::with(Box::new(NoEvaluator), table.clone());
    let text = b"loc=\"$STR_BURST\"; nested=$STR_NESTED; plain=\"Plain\"; missing=\"$STR_X\";
        a[]={\"$STR_BURST\"}; legacy=\"\xc8MOD\";";
    file.parse(text).unwrap();
    check(&file, &["/: loc=Burst nested=$STR_BURST plain=Plain missing=$STR_X a=Burst"]);
    let entry = |name: &str| file.root().find(name).unwrap();
    assert_eq!(entry("loc").raw_text(), &b"$STR_BURST"[..]);
    assert_eq!(entry("legacy").text(), &b"\xc8MOD"[..]);

    let mut text = LocalizedString::default();
    assert!(!text.is_bound());
    assert_eq!(text.get(&*table), b"");
    text.bind(entry("loc"));
    assert_eq!(text.get(&*table), b"Burst");
    assert_eq!(text.get(&*table), b"Burst");
    table.0.store(2, Ordering::Relaxed);
    assert_eq!(text.get(&*table), b"Davka");
    text.bind(entry("legacy"));
    assert_eq!(text.get(&*table), b"CMOD");
    text.clear();
    assert!(!text.is_bound());
    assert_eq!(text.get(&*table), b"");
}

/// The variables of a file go through the binary form, and through a merge.
#[test]
fn variables_belong_to_the_file() {
    #[derive(Default)]
    struct Constants(Vec<(Vec<u8>, f32)>);
    impl Evaluator for Constants {
        fn reset(&mut self) {
            self.0.clear();
        }
        fn evaluate_float(&self, name: &[u8]) -> f32 {
            self.0.iter().find(|(known, _)| known == name).map_or(-1.0, |(_, value)| *value)
        }
        fn set_constant(&mut self, name: &[u8], value: f32) {
            self.0.push((name.into(), value));
        }
        fn load(&mut self, f: &mut poseidon_core::serialize::BinLoader<'_>) {
            let count = f.count().unwrap_or(0);
            self.0 = (0..count).map(|_| (f.string(), f.value().unwrap_or(0.0))).collect();
        }
        fn save(&self, out: &mut poseidon_core::OutStream) {
            out.write_i32(self.0.len() as i32);
            for (name, value) in &self.0 {
                out.write_cstr(name);
                out.write(&value.to_le_bytes());
            }
        }
    }
    let new = || ParamFile::with(Box::<Constants>::default(), Arc::new(NoStringtable));
    let mut base = new();
    base.parse(b"enum { dead, weapon, combat }; class C { voices[]={Adam,Dan}; action=combat; };")
        .unwrap();
    let mut loaded = new();
    loaded.load_binary(&base.to_binary()).unwrap();
    loaded.root_mut().update(parse("class C { voices[]={Adam}; more=weapon; };").root());
    let mut again = new();
    again.load_binary(&loaded.to_binary()).unwrap();
    check(&again, &["C: voices=Adam action=combat more=weapon"]);
    let class = again.root().class("C").unwrap();
    assert_eq!((class.int("action"), class.int("more")), (2, 1));
    assert_eq!(class.find("voices").unwrap().at(0).int(), -1);
}

#[test]
fn fixtures() {
    check(
        &fixture("description_ext.txt"),
        &["Header: maxPlayers=12", "Params/TimeOfDay: x=-", "Params/Weather: x=-", "CfgRadio: x=-"],
    );
    let file = fixture("description_ext.txt");
    assert_eq!(file.root().int("respawn"), 3);
    assert_eq!(file.root().text("onLoadName"), &b"Defend Petrovice"[..]);

    let file = fixture("weapon_config.txt");
    let weapons = file.root().class("CfgWeapons").unwrap();
    for name in ["Default", "Rifle", "SyntheticSupport", "Binocular", "Throw", "Put"] {
        assert!(weapons.class(name).is_some(), "{name}");
    }
    let rifle = weapons.class("SyntheticRifle").unwrap();
    assert_eq!(rifle.text("displayName"), &b"SyntheticRifle"[..]);
    assert!(["Single", "FullAuto"].iter().all(|mode| rifle.class(mode).is_some()));
    // `burst = 3` comes before `class Burst`. The C++ test does not notice, because `GetClass`
    // returns an error object instead of a null pointer.
    assert!(rifle.class("Burst").is_none());
    assert_eq!(rifle.int("Burst"), 3);

    let file = fixture("vehicle_config.txt");
    let vehicles = file.root().class("CfgVehicles").unwrap();
    let tank = vehicles.class("SyntheticTankAlpha").unwrap();
    assert_eq!(tank.int("armor"), 900);
    assert!(tank.class("Turret").unwrap().find("weapons").unwrap().is_array());
    assert!(tank.is_derived_from(vehicles.class("All").unwrap()));
}

#[test]
fn default_names() {
    for (name, dir, extension, want) in [
        ("s01r01", "sound\\", ".wss", "sound\\s01r01.wss"),
        ("sound/s01r01.ogg", "sound\\", ".wss", "sound/s01r01.ogg"),
        ("sound\\s01r01.ogg", "sound\\", ".wss", "sound\\s01r01.ogg"),
        ("SOUND/s01r01.ogg", "sound\\", ".wss", "sound/s01r01.ogg"),
        ("\\anim\\walk.rtm", "anim\\", ".rtm", "anim\\walk.rtm"),
        ("walk", "anim\\", ".rtm", "anim\\walk.rtm"),
        ("data/pic.paa", "data\\", ".paa", "data/pic.paa"),
        ("dataset", "data\\", ".paa", "data\\dataset.paa"),
        ("", "data\\", ".paa", ""),
    ] {
        let found = default_name(name.as_bytes(), dir.as_bytes(), extension.as_bytes());
        assert_eq!(String::from_utf8(found).unwrap(), want, "{name}");
    }
    assert_eq!(sound_name(b"sound/s01r01.ogg"), b"sound/s01r01.ogg");
}

#[test]
fn worlds() {
    for (prefer_demo, exists, demo_exists, want) in [
        (false, true, true, "Intro"),
        (false, false, true, "Demo"),
        (false, false, false, "Intro"),
        (true, true, true, "Demo"),
    ] {
        let found = select_menu_init_world(b"Intro", b"Demo", prefer_demo, exists, demo_exists);
        assert_eq!(found, want.as_bytes());
    }
    assert_eq!(select_menu_init_world(b"Intro", b"", true, false, false), b"Intro");

    let config = parse(
        "class CfgWorlds { initWorld=Intro; demoWorld=Demo; class Intro { worldName=\"Isle\"; };
         class Demo { worldName=\"\\Other\\Demo.wrp\"; }; };",
    );
    assert_eq!(world_name(&config, b"demo"), b"other\\demo.wrp");
    assert_eq!(world_name(&config, b"nowhere"), b"worlds\\isle.wrp");
    assert_eq!(world_name(&ParamFile::new(), b"x"), b"", "null pointer in C++");
    let only = |file: &'static [u8]| move |name: &[u8]| name == file;
    assert_eq!(menu_init_world(&config, false, &only(b"worlds\\isle.wrp")), b"Intro");
    assert_eq!(menu_init_world(&config, false, &only(b"other\\demo.wrp")), b"Demo");
    assert_eq!(menu_init_world(&config, false, &|_| false), b"Intro");
    assert_eq!(menu_init_world(&config, true, &|_| false), b"Demo");
}

#[test]
fn typed_arrays() {
    let config = parse(
        "c[]={1,0.5,0,2}; s[]={\"Fire\",db-20,1.5}; short[]={1}; list[]={{\"x.ogg\",1,1}};
         class CfgFonts { class Czech { Tahoma=\"fonts\\Cz\"; }; };",
    );
    let entry = |name: &str| config.root().find(name).unwrap();
    assert_eq!(color(entry("c")), Some([1.0, 0.5, 0.0, 2.0]));
    assert_eq!(packed_color(entry("c")), Some(0xffff_8000));
    assert_eq!((color(entry("short")), packed_color(entry("s"))), (None, None));
    let fire = sound(entry("s")).unwrap();
    assert_eq!(
        (fire.name.as_slice(), fire.volume, fire.frequency),
        (&b"sound\\fire.wss"[..], 0.1, 1.5)
    );
    assert_eq!(sound(entry("list").at(0)).unwrap().name, b"sound\\x.ogg");
    assert_eq!(sound(entry("short")), None);

    let czech = Font { name: b"fonts\\cz".to_vec(), for_language: true };
    assert_eq!(font(&config, b"Czech", b"\\Fonts/tahoma"), czech);
    let other = Font { name: b"fonts\\tahoma".to_vec(), for_language: false };
    assert_eq!(font(&config, b"English", b"Tahoma"), other);
}

#[test]
fn config_paths() {
    let config = parse("class A { access=3; class B { x=1; }; }; v=1;");
    let resources = parse("class R { access=3; };");
    let find = |path: &str| {
        let class = find_config_class(&config, &resources, path.as_bytes());
        class.map(|class| String::from_utf8(class.context(None)).unwrap())
    };
    for (path, want) in [
        ("cfg/A/B", Some("/A/B/")),
        ("CFG/a/b/", Some("/A/B/")),
        ("cfg/A/missing/B", Some("/A/")),
        ("cfg/v", Some("/")),
        ("rsc/R", Some("/R/")),
        ("cfg", None),
        ("other/A", None),
        ("", None),
    ] {
        assert_eq!(find(path).as_deref(), want, "{path}");
    }
    let mut both = Crc32::new();
    config.root().add_to_crc(&mut both);
    resources.root().add_to_crc(&mut both);
    assert_eq!(config_crc(&config, &resources, b""), both.result());
    assert_ne!(config_crc(&config, &resources, b"rsc/R"), both.result());
}
