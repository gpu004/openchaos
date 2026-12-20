//! `sim` CLI: `run` one scenario, `check` the golden scenarios against their saved traces.

mod replicated_kv;
mod report;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use report::{Golden, Model, Verdict, goldens, run};
use std::fs;
use std::io::{Write, read_to_string, stdin, stdout};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

#[derive(Parser)]
#[command(about = "Replays openchaos scenarios and prints their traces")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Print a scenario's trace, final node state, verdict and trace hash.
    ///
    /// Exits 0 if the property passed, 1 if it failed, 2 on bad input, and 3 if `max-steps` ran
    /// out before the cluster was healed and restarted.
    Run {
        /// Nodes to run the scenario on.
        model: Model,
        /// Scenario file, or `-` for stdin.
        scenario: PathBuf,
    },
    /// Replay every golden scenario and print how its output differs from the saved trace.
    ///
    /// Exits 0 if nothing changed, 1 if something did, and 2 on bad input.
    Check {
        /// Save the new output instead, and exit 0.
        #[arg(long)]
        bless: bool,
    },
}

#[expect(
    clippy::print_stderr,
    reason = "the CLI reports its errors on the terminal"
)]
fn main() -> ExitCode {
    let done = match Cli::parse().command {
        Cmd::Run { model, scenario } => run_file(model, &scenario),
        Cmd::Check { bless } => check(bless),
    };
    done.unwrap_or_else(|error| {
        eprintln!("error: {error:#}");
        ExitCode::from(2)
    })
}

fn run_file(model: Model, path: &Path) -> Result<ExitCode> {
    let text = if path == Path::new("-") {
        read_to_string(stdin())
    } else {
        fs::read_to_string(path)
    };
    let name = || path.display().to_string();
    let (verdict, report) = run(model, &text.with_context(name)?).with_context(name)?;
    stdout().write_all(report.as_bytes())?;
    Ok(ExitCode::from(match verdict {
        Verdict::Pass => 0,
        Verdict::Fail => 1,
        Verdict::Unsettled => 3,
    }))
}

fn check(bless: bool) -> Result<ExitCode> {
    let goldens = goldens()?;
    let total = goldens.len();
    let changed: Vec<Golden> = goldens.into_iter().filter(|g| !g.unchanged()).collect();
    for golden in &changed {
        if bless {
            fs::write(&golden.trace, &golden.report)?;
        } else {
            print_diff(golden)?;
        }
    }
    let verb = if bless { "blessed" } else { "changed" };
    writeln!(stdout(), "{total} goldens, {} {verb}", changed.len())?;
    Ok(ExitCode::from(u8::from(!bless && !changed.is_empty())))
}

fn print_diff(golden: &Golden) -> Result<()> {
    let mut diff = Command::new("diff")
        .arg("-uN")
        .arg("--label")
        .arg(&golden.trace)
        .args(["--label", "now"])
        .arg(&golden.trace)
        .arg("-")
        .stdin(Stdio::piped())
        .spawn()
        .context("failed to start diff")?;
    if let Some(mut input) = diff.stdin.take() {
        input.write_all(golden.report.as_bytes())?;
    }
    diff.wait()?;
    Ok(())
}
