use super::*;

fn no_files(_: &[u8]) -> Option<Vec<u8>> {
    None
}

/// Result with only a main file.
fn single(text: &str) -> Result<String, ErrorKind> {
    let result = preprocess(b"main.txt", text.as_bytes(), &mut no_files);
    result.map(|output| String::from_utf8(output).unwrap()).map_err(|error| error.kind)
}

fn ok(text: &str) -> String {
    single(text).unwrap()
}

/// Result when `mission/main.hpp` holds `text`.
fn with_files(text: &str, files: &[(&str, &str)]) -> Result<String, Error> {
    let mut source = |name: &[u8]| {
        files.iter().find(|(known, _)| known.as_bytes() == name).map(|(_, data)| (*data).into())
    };
    let result = preprocess(b"mission/main.hpp", text.as_bytes(), &mut source);
    result.map(|output| String::from_utf8(output).unwrap())
}

// From tests/unit/engine/Poseidon/IO/PreprocC/test_preprocC.cpp, with the exact output.

#[test]
fn plain_text_starts_with_a_line_end() {
    assert_eq!(ok(""), "\n");
    assert_eq!(ok("value = 42;\nname = \"test\";\n"), "\nvalue = 42;\nname = \"test\";\n");
}

#[test]
fn comments() {
    assert_eq!(ok("value = 1; // comment\nname = \"test\";"), "\nvalue = 1; \nname = \"test\";");
    assert_eq!(ok("value = 1;\n/* a\n   b */\nname;"), "\nvalue = 1;\n\nname;");
    assert_eq!(ok("a \"/* // */\" b /* open\n"), "\na \"/* // */\" b ");
}

#[test]
fn object_macros() {
    assert_eq!(ok("#define MAX_VALUE 100\nlimit = MAX_VALUE;"), "\nlimit = 100;");
    assert_eq!(
        ok("#define PI 3.14\n#define RADIUS 10\nc = 2 * PI * RADIUS;"),
        "\nc = 2 * 3.14 * 10;"
    );
    assert_eq!(
        ok("#define T 1\nbefore = T;\n#undef T\n#define T 2\nafter = T;"),
        "\nbefore = 1;\nafter = 2;"
    );
    assert_eq!(ok("#define A B\n#define B C\n#define C 42\nvalue = A;"), "\nvalue = 42;");
}

#[test]
fn function_macros() {
    let text = "#define SQUARE(x) ((x) * (x))\nresult = SQUARE(5);";
    assert_eq!(ok(text), "\nresult = ((5) * (5));");
}

#[test]
fn conditionals() {
    let feature = "feature = 1;\n#endif\nother = 2;";
    let on = "\nfeature = 1;\nother = 2;";
    assert_eq!(ok(&format!("#define F\n#ifdef F\n{feature}")), on);
    assert_eq!(ok(&format!("#ifdef F\n{feature}")), "\nother = 2;");
    assert_eq!(ok(&format!("#ifndef F\n{feature}")), on);
    assert_eq!(ok(&format!("#define F\n#ifndef F\n{feature}")), "\nother = 2;");
    assert_eq!(ok("#ifdef U\nbranch = 1;\n#else\nbranch = 2;\n#endif"), "\nbranch = 2;");
    assert_eq!(ok("#ifndef U\nbranch = 1;\n#else\nbranch = 2;\n#endif"), "\nbranch = 1;");
    let nested = "#define O\n#define I\n#ifdef O\nouter = 1;\n#ifdef I\ninner = 2;\n#endif\n#endif";
    assert_eq!(ok(nested), "\nouter = 1;\ninner = 2;");
}

#[test]
fn directive_errors() {
    assert_eq!(single("#include\n"), Err(ErrorKind::IncludeSyntax));
    assert_eq!(single("#include \"missing.txt\"\n"), Err(ErrorKind::IncludeNotFound));
    assert_eq!(
        single("#ifdef TEST\nvalue = 1;\n#endif\n#endif\n"),
        Err(ErrorKind::StrayConditional)
    );
    assert_eq!(single("#define f(1) x"), Err(ErrorKind::DefineSyntax));
    assert_eq!(single("#ifdef 1\n#endif"), Err(ErrorKind::NameExpected));
    assert_eq!(single("#undef\n"), Err(ErrorKind::NameExpected));
    // Blanks may come before the #, not after it.
    assert_eq!(single(" \t# define A"), Err(ErrorKind::UnknownDirective));
    // Even in a skipped part.
    assert_eq!(single("#ifdef A\n#error\n#endif"), Err(ErrorKind::UnknownDirective));
}

#[test]
fn large_file() {
    let text: String = (0..1000).map(|i| format!("value{i} = {i};\n")).collect();
    assert_eq!(ok(&text), format!("\n{text}"));
}

#[test]
fn nested_includes_are_relative_to_their_file() {
    let files = [
        ("mission/defs/outer.inc", "#include \"inner.inc\"\nouterValue = 2;\n"),
        ("mission/defs/inner.inc", "innerValue = 3;\n"),
    ];
    let output = with_files("#include \"defs/outer.inc\"\nmainValue = 1;\n", &files);
    assert_eq!(output.unwrap(), "\ninnerValue = 3;\n\nouterValue = 2;\n\nmainValue = 1;\n");
}

// The cases of tests/unit/engine/Poseidon/IO/ParamFile/test_paramfile_preprocessing.cpp that do
// something. Those tests parse from memory, which skips the preprocessor, and check nothing.

#[test]
fn line_continuation() {
    let text = "#define LONG_MACRO \\\n    value1 = 1; \\\r\n    value2 = 2;\nLONG_MACRO\n";
    assert_eq!(ok(text), "\n    value1 = 1;     value2 = 2;\n");
    // Outside a #define it stays, and does not start a line.
    assert_eq!(ok("a \\\n#b"), "\na \\\n#b");
}

#[test]
fn stringify_and_paste() {
    assert_eq!(ok("#define STR(x) #x\nname = STR(Hello);"), "\nname = \"Hello\";");
    assert_eq!(ok("#define CONCAT(a, b) a##b\nCONCAT(value, 123) = 456;"), "\nvalue 123 = 456;");
    // Only in a macro, and not across a blank.
    assert_eq!(ok("#define S(x) # x\nS(a) a##b a#b"), "\n a a##b a#b");
}

#[test]
fn if_is_not_supported() {
    for text in ["#if 0\n#endif", "#if defined(A)\n#endif", "#ifdef A\n#elif B\n#endif"] {
        assert_eq!(single(text), Err(ErrorKind::UnknownDirective));
    }
    assert_eq!(ok("__FILE__ __LINE__"), "\n__FILE__ __LINE__");
}

#[test]
fn macros_are_shared_between_files() {
    let files = [("mission/a.hpp", "#define A 1\n#undef B\n")];
    let output = with_files("#define B 2\n#include <a.hpp>\nA B", &files);
    assert_eq!(output.unwrap(), "\n\n1 B");
}

// Behaviour the C++ tests do not cover.

#[test]
fn include_names() {
    let files = [
        ("a.hpp", "root"),
        ("mission/a.hpp", "mission"),
        ("mission/b.hpp", "b"),
        ("mission/sub\\c.hpp", "#include \"b.hpp\""),
    ];
    // As written first, then next to the including file, whose folder ends at the last slash
    // even if there is a backslash after it.
    assert_eq!(with_files("#include \"a.hpp\"", &files).unwrap(), "\nroot");
    assert_eq!(with_files("#include \"sub\\c.hpp\"", &files).unwrap(), "\nb");
    assert_eq!(beside(b"dir\\main.hpp", b"x"), Some(b"dir/x".to_vec()));
    assert_eq!(beside(b"main.hpp", b"x"), None);
    assert_eq!(beside(b"/main.hpp", b"x"), None);

    // Scripts only look as written.
    let mut source = |name: &[u8]| (name == b"mission/b.hpp").then(|| b"b".to_vec());
    let script = preprocess_script(b"mission/m.sqs", b"#include \"b.hpp\"", &mut source);
    assert_eq!(script.unwrap_err().kind, ErrorKind::IncludeNotFound);
    assert!(preprocess_script(b"m.sqs", b"#include \"mission/b.hpp\"", &mut source).is_ok());
}

#[test]
fn include_names_are_cut_at_127_bytes() {
    let mut asked = Vec::new();
    let text = format!("#include \"{}xy\"z\n", "n".repeat(127));
    let output = preprocess(b"main", text.as_bytes(), &mut |name: &[u8]| {
        asked.push(name.len());
        Some(Vec::new())
    });
    // The rest of the name is text; the first token of it is lost.
    assert_eq!(asked, [127]);
    assert_eq!(output.unwrap(), b"\n\"z\n");
}

#[test]
fn error_position() {
    let files = [("mission/a.hpp", "1\n2 A\n#bad"), ("mission/empty.hpp", "")];
    let error = with_files("\n#define A x\n#include \"a.hpp\"\n", &files).unwrap_err();
    assert_eq!((error.kind, error.line), (ErrorKind::UnknownDirective, 2));
    assert_eq!((&error.file[..], &error.output[..]), (&b"a.hpp"[..], &b"\n\n1\n2 x"[..]));
    assert_eq!(error.to_string(), "a.hpp line 2: unknown directive");
    // Back in the main file, counting goes on from the #include.
    let error = with_files("\n#include \"empty.hpp\"\n\n#bad", &files).unwrap_err();
    assert_eq!((&error.file[..], error.line), (&b"mission/main.hpp"[..], 3));
}

#[test]
fn skipped_conditionals_do_not_nest() {
    assert_eq!(ok("#ifdef A\n#ifdef B\n#endif\nx"), "\nx");
    assert_eq!(single("#ifdef A\n#ifdef B\n#endif\nx\n#endif"), Err(ErrorKind::StrayConditional));
}

#[test]
fn an_included_file_can_close_a_conditional() {
    let files = [("mission/a.hpp", "2\n#endif\n#bad")];
    let output = with_files("#ifndef A\n1\n#include \"a.hpp\"\n3", &files);
    assert_eq!(output.unwrap(), "\n1\n2\"\n3", "with the quote after the include name");
}

#[test]
fn unterminated_conditionals() {
    assert_eq!(single("#ifndef A\nx"), Err(ErrorKind::UnterminatedConditional));
    assert_eq!(single("#ifndef A\n#else"), Err(ErrorKind::MissingEndIf));
    assert_eq!(single("#ifndef A\n#else\n#else\n#endif"), Err(ErrorKind::MissingEndIf));
    // The kind depends on what happened before.
    assert_eq!(single("#ifndef A\n#endif\n#ifndef A\n"), Err(ErrorKind::MissingEndIf));
    let bad_call = "#define f(x) x\n#ifndef A\nf(1,2)";
    assert_eq!(single(bad_call), Err(ErrorKind::TooManyArguments));
}

#[test]
fn macro_arguments() {
    let define = "#define f(a) <a>\n#define g(a,b) a+b\n#define c() 1\n#define v 7\n";
    let calls = |text: &str| ok(&format!("{define}{text}"))[1..].to_owned();
    assert_eq!(calls("f(f(v)) f(\"v,)\")"), "<<7>> <\"v)\">");
    assert_eq!(calls("f((1,2))"), "<(12)>", "the inner comma is lost");
    assert_eq!(calls("g( 1 , 2 )"), " 1 + 2 ");
    assert_eq!(calls("f v f;"), "<a> 7 <a>;", "without brackets");
    // A bad call disappears up to where it went wrong.
    assert_eq!(calls("[f(1,2)] [f(1,2,3)]"), "[] [3)]");
    assert_eq!(calls("[g(1)]"), "[]");
    assert_eq!(calls("[c()]"), "[]");
    assert_eq!(calls("f(1"), "<>");
}

#[test]
fn inner_macros_see_outer_parameters() {
    assert_eq!(ok("#define in(x) x out\n#define f(out) in(out 2)\nf(1)"), "\n1 2 1");
}

#[test]
fn macros_do_not_expand_in_themselves_or_in_strings() {
    assert_eq!(ok("#define A B A\n#define B A \"A\" 2\nA"), "\nA \"A\" 2 A");
    // Names start anywhere outside a name, so 1A holds A.
    assert_eq!(ok("#define A x\n1A A1 \"A\\\" A"), "\n1x A1 \"A\\\" x");
}

#[test]
fn undef_stops_the_next_macro_in_the_hash_chain() {
    let text =
        "#define A 1\n#define P 2\n#define _ 3\n#undef A\nA P _\n#ifdef P\n#define P 4\nP\n#endif";
    assert_eq!(ok(text), "\nA P 3\n4");
}

#[test]
fn carriage_returns_and_nuls_are_dropped() {
    assert_eq!(ok("a\r\n\"b\r\n\0c\""), "\na\n\"b\nc\"");
}

/// Runs in the 1 MB a Windows thread gets, also without optimisation.
fn in_small_stack(test: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(1 << 20).spawn(test).unwrap().join().unwrap();
}

#[test]
fn endless_includes_stop() {
    in_small_stack(|| {
        // The last file uses all of the macro depth as well.
        let deep = format!("#define f(x) x\n{}1", "f(".repeat(MAX_MACRO_DEPTH));
        for (at_end, kind) in [
            (&b"#include \"again\""[..], ErrorKind::IncludeDepth),
            (deep.as_bytes(), ErrorKind::MacroDepth),
        ] {
            let mut left = MAX_INCLUDE_DEPTH - 1;
            let error = preprocess(b"main", b"#include \"again\"", &mut |_: &[u8]| {
                left = left.saturating_sub(1);
                Some(if left == 0 { at_end.to_vec() } else { b"#include \"again\"".to_vec() })
            });
            assert_eq!(error.unwrap_err().kind, kind);
        }
    });
}

#[test]
fn deep_macros_stop() {
    in_small_stack(|| {
        let calls = |n: usize| format!("#define f(x) x\n{}1{}", "f(".repeat(n), ")".repeat(n));
        assert_eq!(ok(&calls(MAX_MACRO_DEPTH - 1)), "\n1");
        assert_eq!(single(&calls(100_000)), Err(ErrorKind::MacroDepth));
        let chain = |n: usize| -> String {
            (0..n).map(|i| format!("#define m{i} m{}\n", i + 1)).chain(["m0".into()]).collect()
        };
        assert_eq!(ok(&chain(MAX_MACRO_DEPTH - 1)), format!("\nm{}", MAX_MACRO_DEPTH - 1));
        assert_eq!(single(&chain(100_000)), Err(ErrorKind::MacroDepth));
    });
}

#[test]
fn conditionals_nest_without_limit() {
    in_small_stack(|| {
        let text = "#ifndef A\n".repeat(100_000) + "x\n#endif";
        assert_eq!(single(&text), Err(ErrorKind::MissingEndIf));
        let text = ["#ifndef A\n".repeat(100_000), "#endif\n".repeat(100_000)].concat();
        assert_eq!(ok(&text), "\n");
    });
}

#[test]
fn growing_text_stops() {
    let text = format!("#define f(x) x x\n{}y{}", "f(".repeat(60), ")".repeat(60));
    assert_eq!(single(&text), Err(ErrorKind::TooMuchWork));
}
