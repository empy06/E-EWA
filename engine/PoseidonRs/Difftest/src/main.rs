//! Runs the original C++ (through `PoseidonOracle`) and the Rust port on the same inputs and
//! reports every difference. See `engine/PoseidonRs/PORTING.md`.

mod dump;
mod mutate;
mod ops;

use std::fs;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{self, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

use anyhow::{ensure, Context, Result};
use clap::Parser;

use dump::Dump;
use mutate::{mutate, Rng};
use ops::Op;

#[derive(Parser)]
struct Args {
    /// The C++ program (CMake target PoseidonOracle).
    #[arg(long, env = "POSEIDON_ORACLE")]
    oracle: Option<PathBuf>,
    /// For the gl33 ops, PoseidonOracleGL33 without and with POSEIDON_USE_RUST. They are only run
    /// if both are given.
    #[arg(long, requires = "gl33_rust")]
    gl33: Option<PathBuf>,
    #[arg(long, requires = "gl33")]
    gl33_rust: Option<PathBuf>,
    /// The same for the net ops and PoseidonOracleNet.
    #[arg(long, requires = "net_rust")]
    net: Option<PathBuf>,
    #[arg(long, requires = "net")]
    net_rust: Option<PathBuf>,
    /// Damaged variants to generate per seed input.
    #[arg(long, default_value_t = 200)]
    variants: usize,
    /// Different values damage the seeds differently.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Oracle processes to run at once.
    #[arg(long, default_value_t = 2)]
    jobs: usize,
    /// Keep inputs and both descriptions here instead of in a temporary folder.
    #[arg(long)]
    keep: Option<PathBuf>,
    /// Ops to run, by name prefix. All when empty.
    ops: Vec<String>,
}

/// What makes the two descriptions of an input.
struct Sides<'a> {
    cpp: &'a Path,
    /// The same program with the Rust port in it, or `None` to call [`Op::run`].
    rust: Option<&'a Path>,
}

#[derive(Default)]
struct Tally {
    same: usize,
    /// C++ crashed or ran out of memory; Rust only has to survive.
    cpp_crash: usize,
    different: Vec<String>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let functions =
        args.oracle.as_deref().map(|cpp| (ops::all().collect(), Sides { cpp, rust: None }));
    let backend = args
        .gl33
        .as_deref()
        .map(|cpp| (ops::gl33().collect(), Sides { cpp, rust: args.gl33_rust.as_deref() }));
    let network = args
        .net
        .as_deref()
        .map(|cpp| (ops::net().collect(), Sides { cpp, rust: args.net_rust.as_deref() }));
    let groups: Vec<(Vec<&Op>, Sides)> =
        functions.into_iter().chain(backend).chain(network).collect();
    ensure!(!groups.is_empty(), "give --oracle, --gl33 and --gl33-rust, or --net and --net-rust");
    let selected: Vec<(&Op, &Sides)> = groups
        .iter()
        .flat_map(|(ops, sides)| ops.iter().map(move |op| (*op, sides)))
        .filter(|(op, _)| {
            args.ops.is_empty() || args.ops.iter().any(|p| op.name.starts_with(p.as_str()))
        })
        .collect();
    ensure!(!selected.is_empty(), "no op matches {:?}", args.ops);

    let temp = tempfile::tempdir()?;
    let root = args.keep.clone().unwrap_or_else(|| temp.path().to_path_buf());
    let mut failed = false;
    for (op, sides) in selected {
        let tally = run_op(op, sides, &args, &root.join(op.name))
            .with_context(|| format!("running {}", op.name))?;
        println!(
            "{:<16} {:>6} same {:>4} C++ crashes {:>4} DIFFERENT",
            op.name,
            tally.same,
            tally.cpp_crash,
            tally.different.len()
        );
        for report in tally.different.iter().take(5) {
            println!("{report}");
        }
        failed |= !tally.different.is_empty();
    }
    ensure!(!failed, "the port differs from C++");
    Ok(())
}

fn run_op(op: &Op, sides: &Sides, args: &Args, dir: &Path) -> Result<Tally> {
    fs::create_dir_all(dir)?;
    let mut inputs = Vec::new();
    for (s, seed) in (op.seeds)()?.iter().enumerate() {
        let mut rng = Rng::new(args.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (s as u64) << 8);
        for v in 0..=args.variants {
            let data = if v == 0 { seed.clone() } else { mutate(seed, &mut rng) };
            let path = dir.join(format!("{s:03}_{v:05}.{}", op.extension));
            fs::write(&path, &data)?;
            (op.prepare)(&path, &data)?;
            inputs.push((path, data));
        }
    }

    let programs = [(sides.cpp, "cpp")].into_iter().chain(sides.rust.map(|p| (p, "rust")));
    for (program, side) in programs {
        let chunk = inputs.len().div_ceil(args.jobs.max(1));
        thread::scope(|scope| {
            let workers: Vec<_> = inputs
                .chunks(chunk)
                .map(|chunk| scope.spawn(move || run_oracle(program, op.name, side, chunk)))
                .collect();
            workers.into_iter().try_for_each(|w| w.join().expect("oracle thread panicked"))
        })?;
    }

    let mut tally = Tally::default();
    for (path, data) in &inputs {
        let cpp = fs::read_to_string(suffixed(path, op.name, "cpp"))?;
        let rust = if sides.rust.is_some() {
            fs::read_to_string(suffixed(path, op.name, "rust"))?
        } else {
            describe_in_rust(op, path, data)
        };
        if args.keep.is_some() {
            fs::write(suffixed(path, op.name, "rust"), &rust)?;
        }
        // Rust has to survive also what C++ does not.
        let rust_crashed = rust == "PANIC\n" || rust.starts_with("CRASH");
        if cpp.starts_with("CRASH") && !rust_crashed {
            tally.cpp_crash += 1;
        } else if rust == cpp && !rust_crashed {
            tally.same += 1;
        } else {
            tally.different.push(describe(path, &cpp, &rust));
        }
    }
    Ok(tally)
}

fn describe_in_rust(op: &Op, path: &Path, data: &[u8]) -> String {
    catch_unwind(AssertUnwindSafe(|| {
        let mut out = Dump::default();
        (op.run)(path, data, &mut out);
        out.into_text()
    }))
    .unwrap_or_else(|_| "PANIC\n".into())
}

fn suffixed(path: &Path, op: &str, side: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{op}.{side}.txt"));
    name.into()
}

fn run_oracle(oracle: &Path, op: &str, side: &str, inputs: &[(PathBuf, Vec<u8>)]) -> Result<()> {
    let mut command = Command::new(oracle);
    if let Some(folder) = inputs.first().and_then(|(path, _)| path.parent()) {
        // What an op leaves there if it crashes goes away with the inputs.
        command.env("TMPDIR", path::absolute(folder)?);
    }
    let mut child = command
        .args([op, side])
        .stdin(Stdio::piped())
        .spawn()
        .with_context(|| format!("starting {}", oracle.display()))?;
    let mut stdin = child.stdin.take().context("oracle has no stdin")?;
    for (path, _) in inputs {
        writeln!(stdin, "{}", path.display())?;
    }
    drop(stdin);
    let status = child.wait()?;
    ensure!(status.success(), "oracle failed: {status}");
    Ok(())
}

/// The first line that differs, with a little context.
fn describe(path: &Path, cpp: &str, rust: &str) -> String {
    let line = cpp.lines().zip(rust.lines()).take_while(|(c, r)| c == r).count();
    let show = |text: &str| -> String {
        text.lines()
            .skip(line.saturating_sub(3))
            .take(5)
            .map(|l| format!("      {l:.160}\n"))
            .collect()
    };
    format!(
        "  {} line {}\n    C++:\n{}    Rust:\n{}",
        path.display(),
        line + 1,
        show(cpp),
        show(rust)
    )
}
