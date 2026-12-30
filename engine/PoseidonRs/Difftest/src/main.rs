//! Runs the original C++ (through `PoseidonOracle`) and the Rust port on the same inputs and
//! reports every difference. See `engine/PoseidonRs/PORTING.md`.

mod dump;
mod mutate;
mod ops;

use std::fs;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

use anyhow::{ensure, Context, Result};
use clap::Parser;

use dump::Dump;
use mutate::{mutate, Rng};
use ops::{Op, OPS};

#[derive(Parser)]
struct Args {
    /// The C++ program (CMake target PoseidonOracle).
    #[arg(long, env = "POSEIDON_ORACLE")]
    oracle: PathBuf,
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

#[derive(Default)]
struct Tally {
    same: usize,
    /// C++ crashed or ran out of memory; Rust only has to survive.
    cpp_crash: usize,
    different: Vec<String>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let selected: Vec<&Op> = OPS
        .iter()
        .filter(|op| {
            args.ops.is_empty() || args.ops.iter().any(|p| op.name.starts_with(p.as_str()))
        })
        .collect();
    ensure!(!selected.is_empty(), "no op matches {:?}", args.ops);

    let temp = tempfile::tempdir()?;
    let root = args.keep.clone().unwrap_or_else(|| temp.path().to_path_buf());
    let mut failed = false;
    for op in selected {
        let tally = run_op(op, &args, &root.join(op.name))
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

fn run_op(op: &Op, args: &Args, dir: &Path) -> Result<Tally> {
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

    let chunk = inputs.len().div_ceil(args.jobs.max(1));
    thread::scope(|scope| {
        let workers: Vec<_> = inputs
            .chunks(chunk)
            .map(|chunk| scope.spawn(|| run_oracle(&args.oracle, op.name, chunk)))
            .collect();
        workers.into_iter().try_for_each(|w| w.join().expect("oracle thread panicked"))
    })?;

    let mut tally = Tally::default();
    for (path, data) in &inputs {
        let cpp = fs::read_to_string(suffixed(path, op.name, "cpp"))?;
        let rust = catch_unwind(AssertUnwindSafe(|| {
            let mut out = Dump::default();
            (op.run)(path, data, &mut out);
            out.into_text()
        }))
        .unwrap_or_else(|_| "PANIC\n".into());
        if args.keep.is_some() {
            fs::write(suffixed(path, op.name, "rust"), &rust)?;
        }
        if rust == cpp {
            tally.same += 1;
        } else if cpp.starts_with("CRASH") && rust != "PANIC\n" {
            tally.cpp_crash += 1;
        } else {
            tally.different.push(describe(path, &cpp, &rust));
        }
    }
    Ok(tally)
}

fn suffixed(path: &Path, op: &str, side: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{op}.{side}.txt"));
    name.into()
}

fn run_oracle(oracle: &Path, op: &str, inputs: &[(PathBuf, Vec<u8>)]) -> Result<()> {
    let mut child = Command::new(oracle)
        .arg(op)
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
