//! The stand-in for the game and the evaluator tool. Ports `tests/unit/apps/Evaluator`, with its
//! scripts in `tests/fixtures/evaluator`.

use std::fs;
use std::path::PathBuf;

use poseidon_script::mock::{GroupId, ObjectId, Side};
use poseidon_script::sqs::SqsScript;
use poseidon_script::tool::Tool;
use poseidon_script::validate::{validate_book, validate_reference, Status};
use poseidon_script::Value;

fn fixture(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "../../../tests/fixtures/evaluator", name].iter().collect()
}

fn read(name: &str) -> Vec<u8> {
    fs::read(fixture(name)).unwrap()
}

/// What the last statement returns, as text.
#[track_caller]
fn eval(tool: &mut Tool, text: &str) -> String {
    let value = tool.state.run(&mut tool.world, text.as_bytes());
    assert_eq!(tool.state.last_error(), None, "{text}");
    String::from_utf8(value.to_text(&tool.world)).unwrap()
}

fn sqs_output(text: &str) -> String {
    let result = Tool::new().run_sqs(text.as_bytes());
    assert!(result.ok, "{text}");
    String::from_utf8(result.output).unwrap()
}

#[test]
fn printing_commands() {
    for (text, want) in [
        ("hint \"a\"", "[HINT] a\n"),
        ("hintC \"a\"", "[HINT] a\n"),
        ("logInfo \"a\"; textLog \"b\"; diag_log \"c\"", "[LOG] a\n[LOG] b\n[LOG] c\n"),
        ("debugLog \"a\"", "[DEBUG] a\n"),
        ("hint format [\"%1=%2\", 1, \"x\"]", "[HINT] 1=x\n"),
        ("format [\"%1 + %2 = %3\", 1, 2, 3]", "\"1 + 2 = 3\"\n"),
        ("format [\"%1\", HDSIN]", "\"scalar bool array string 0xfcffffef\"\n"),
        ("exitWith 42", "42\n"),
        ("[time, isServer]", "[0,true]\n"),
    ] {
        let result = Tool::new().run_sqf(text.as_bytes());
        assert_eq!(String::from_utf8(result.output).unwrap(), want, "{text}");
    }
    let result = Tool::new().run_sqf(b"1 +");
    assert!(!result.ok && result.errors.starts_with(b"Error: "));
}

#[test]
fn units() {
    let tool = &mut Tool::new();
    eval(tool, "u = createVehicle [\"Truck\", [3, 0, 4]]; v = createVehicle [\"Flag\", [0, 0, 0]]");
    for (text, want) in [
        ("[alive u, typeOf u, name u, isNull u]", "[true,\"Truck\",\"Truck\",false]"),
        ("[getPos u, u distance v]", "[[3,0,4],5]"),
        ("u setPos [1, 2, 3]; u setDir 90; [getPos u, getDir u]", "[[1,2,3],90]"),
        ("[fuel u, speed u, rating u, score u]", "[1,0,0,0]"),
        ("[isNull objNull, alive player]", "[true,true]"),
        ("u setDamage 0.75; u allowDamage false; u setDammage 1; damage u", "0.75"),
        ("u setDammage 0.25; getDammage u", "0.25"),
        ("u allowDammage true; u setDammage 1; alive u", "false"),
        ("nearestObject [[0, 0, 0], \"Flag\"] in [v]", "true"),
        ("countType [\"Flag\", [u, v, v]]", "2"),
        ("u setVariable [\"tag\", \"John\"]; u getVariable \"tag\"", "\"John\""),
        ("[u addAction [\"a\", \"\"], u addAction [\"b\", \"\"]]", "[0,1]"),
        ("[west, east, resistance, civilian]", "[WEST,EAST,GUER,CIV]"),
        ("deleteVehicle u; alive u", "false"),
    ] {
        assert_eq!(eval(tool, text), want, "{text}");
    }
    assert!(tool.state.run(&mut tool.world, b"v getVariable \"none\"").is_nil());
}

#[test]
fn groups() {
    let tool = &mut Tool::new();
    eval(
        tool,
        "g = createGroup west; h = createGroup east; a = createUnit [\"A\", [0,0,0], g]; \
         b = createUnit [\"B\", [0,0,0], g]",
    );
    assert_eq!(eval(tool, "[count units g, leader g in [a], side a]"), "[2,true,WEST]");
    assert_eq!(eval(tool, "a join h; [units g, units h]"), "[[<object 2>],[<object 1>]]");
    let value = tool.state.get(b"a");
    assert_eq!(value.object(), Some(&ObjectId(1)));
    assert_eq!(tool.world.units[&1].group, 2);
    let group = tool.state.run(&mut tool.world, b"group a");
    assert_eq!(group.object(), Some(&GroupId(2)));
    assert_eq!(tool.world.groups[&2].side, Side::East);
}

#[test]
fn sqs_lines() {
    let script = SqsScript::parse(
        b"; comment\n\n#start\nhint \"hello\"\n? _x > 5 : hint \"big\"\n@alive player\n~5\n&10\n#end",
    );
    let labels: Vec<_> = script.labels.iter().map(|l| (&*l.name, l.line)).collect();
    assert_eq!(labels, [(&b"start"[..], 0), (b"end", 6)]);
    let lines = &script.lines;
    assert_eq!(lines.len(), 6);
    assert_eq!(lines[0].statement, b"hint \"hello\"");
    assert!(lines[0].condition.is_empty() && lines[0].wait_until.is_empty());
    assert_eq!(lines[1].condition, b"_x > 5 ");
    assert_eq!(lines[1].statement, b"hint \"big\"");
    assert_eq!(lines[2].wait_until, b"alive player");
    assert_eq!(lines[3].statement, b"__waituntil = _time+(5)");
    assert_eq!(lines[4].suspend_until, b"__waituntil");
    assert_eq!(lines[5].suspend_until, b"10");
}

#[test]
fn sqs_scripts() {
    for (text, want) in [
        ("goto \"skip\"\nhint \"no\"\n#skip\nhint \"yes\"\nexit\nhint \"no\"", "[HINT] yes\n"),
        ("_x = 10\n? _x > 5 : hint \"big\"\n? _x < 5 : hint \"small\"", "[HINT] big\n"),
        ("~5\n@true\nhint \"after\"", "[HINT] after\n"),
        (
            "_i = 0\n#loop\n_i = _i + 1\n? _i >= 3 : goto \"done\"\ngoto \"loop\"\n#done\n\
             hint format [\"count: %1\", _i]\nexit",
            "[HINT] count: 3\n",
        ),
        // Old addons test for an undefined variable this way.
        (
            "_null = \"scalar bool array string 0xfcffffef\"\n\
             ?format[\"%1\",HDSIN ] == _null: HDSIN = call {private[\"_i\",\"_result\"]; \
             _result = []; _i = 0; while \"_i < 3\" do {_result = _result + [sin (7.2*_i)*15]; \
             _i = _i+1;}; _result}\nhint format [\"%1\", HDSIN select 0]",
            "[HINT] 0\n",
        ),
        // Ends, but not by itself.
        ("#a\ngoto \"a\"", ""),
    ] {
        assert_eq!(sqs_output(text), want, "{text}");
    }
}

#[test]
fn fixture_files() {
    type Case<'a> = (&'a str, &'a [&'a [u8]], &'a [&'a str]);
    let cases: [Case<'_>; 10] = [
        ("hello.sqf", &[], &["[HINT] hello from sqf"]),
        ("clean.sqf", &[], &["[HINT] 10 + 20 = 30"]),
        ("distance.sqf", &[], &["[HINT] distance: 5"]),
        ("variables.sqf", &[], &["[HINT] action ids:"]),
        ("this_test.sqf", &[b"alpha", b"bravo"], &["alpha"]),
        (
            "squad_management.sqf",
            &[],
            &[
                "Squad size: 4",
                "Leader: SyntheticOfficerWest",
                "Unit 0 role: Commander",
                "Unit 3 role: MG",
                "Alive: 3 of 4",
                "Squad spread: 15",
            ],
        ),
        (
            "utility_functions.sqf",
            &[],
            &[
                "1-2: 25",
                "1-3: 100",
                "Sum of [1..5]: 15",
                "Max of [7,3,9,1,5]: 9",
                "Names: Alpha, Bravo, Charlie",
            ],
        ),
        ("this_sqs.sqs", &[b"alpha"], &["[HINT] arg: alpha"]),
        ("delay.sqs", &[], &[]),
        (
            "mission_init.sqs",
            &[],
            &[
                "West group: 3 units",
                "leader: SyntheticOfficerWest",
                "East group: 2 units",
                "cargo: ammo",
                "capacity: 100",
                "All west units alive: true",
                "Enemy1 alive: false",
                "Enemy alive: 1 of 2",
            ],
        ),
    ];
    for (name, args, wanted) in cases {
        let mut tool = Tool::new();
        let result = if name.ends_with(".sqs") {
            tool.run_sqs_file(&read(name), args)
        } else {
            tool.run_sqf_file(&read(name), args, false)
        };
        let output = String::from_utf8(result.output).unwrap();
        assert!(result.ok, "{name}");
        for want in wanted {
            assert!(output.contains(want), "{name}: {want}\n{output}");
        }
    }
    let result = Tool::new().run_sqf_file(&read("error.sqf"), &[], false);
    assert!(!result.ok && result.errors.starts_with(b"Error:"));
}

#[test]
fn sqs_with_arguments() {
    let tool = &mut Tool::new();
    eval(tool, "w = createVehicle [\"Truck\", [50, 0, 50]]");
    let argument = Value::array([tool.state.get(b"w")]);
    let script = SqsScript::parse(&read("damage_monitor.sqs"));
    script.run(&mut tool.state, &mut tool.world, &argument).unwrap();
    let output = String::from_utf8_lossy(&tool.world.output);
    for want in ["Monitoring", "Truck", "destroyed"] {
        assert!(output.contains(want), "{output}");
    }
}

#[cfg(unix)]
#[test]
fn exec_runs_a_file() {
    let tool = &mut Tool::new();
    let path = fixture("patrol.sqs");
    let text = format!(
        "u = createUnit [\"A\", [0,0,0], createGroup west]; \
         [u, [[50,0,50],[100,0,100]]] exec \"{}\"; 1",
        path.display()
    );
    eval(tool, &text);
    let output = String::from_utf8_lossy(&tool.world.output);
    assert!(output.contains("reached waypoint 0"), "{output}");
    assert!(output.contains("patrol complete (2 waypoints)"), "{output}");
}

#[test]
fn examples_in_documents() {
    let tool = &mut Tool::new();
    let book = validate_book(&fixture("validate_book"), tool, true).unwrap();
    assert_eq!((book.passed, book.failed, book.skipped), (1, 1, 1));
    assert_eq!(book.examples.len(), 3);
    let reference = validate_reference(&fixture("validate_ref"), tool, false).unwrap();
    assert_eq!((reference.passed, reference.failed, reference.skipped), (2, 0, 1));
    assert_eq!(reference.examples[0].status, Status::Skip);
    assert!(validate_book(&fixture("missing"), tool, true).is_err());
}
