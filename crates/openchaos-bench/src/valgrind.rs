use crate::callgrind::parse_profile;
use crate::report::Report;
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const VALGRIND_ARGS: &[&str] = &[
    "-q",
    "--tool=callgrind",
    "--trace-children=yes",
    "--cache-sim=yes",
    "--I1=32768,8,64",
    "--D1=32768,8,64",
    "--LL=8388608,16,64",
    "--read-inline-info=yes",
    "--instr-atstart=no",
    "--separate-threads=no",
    "--compress-strings=no",
    "--combine-dumps=yes",
    "--dump-line=no",
];

const DETERMINISTIC_RNG: &str = "--deterministic-rng=yes";

const FIRST_DETERMINISTIC_RNG_BUILD: CodspeedBuild = CodspeedBuild {
    upstream: (3, 26, 0),
    iteration: 11,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct CodspeedBuild {
    upstream: (u32, u32, u32),
    iteration: u32,
}

impl CodspeedBuild {
    fn parse(version: &str) -> Option<Self> {
        let version = version.trim();
        let version = version.strip_prefix("valgrind-").unwrap_or(version);
        let (upstream, iteration) = version.split_once(".codspeed")?;
        let mut parts = upstream.split('.').map(str::parse::<u32>);
        let upstream = (
            parts.next()?.ok()?,
            parts.next()?.ok()?,
            parts.next()?.ok()?,
        );
        if parts.next().is_some() {
            return None;
        }
        let iteration = if iteration.is_empty() {
            0
        } else {
            iteration.parse().ok()?
        };
        Some(Self {
            upstream,
            iteration,
        })
    }
}

fn supports_deterministic_rng(version: &str) -> bool {
    CodspeedBuild::parse(version).is_some_and(|build| build >= FIRST_DETERMINISTIC_RNG_BUILD)
}

fn valgrind_args(version: &str) -> Vec<&'static str> {
    let mut args = VALGRIND_ARGS.to_vec();
    if supports_deterministic_rng(version) {
        args.push(DETERMINISTIC_RNG);
    }
    args
}

/// `valgrind --version`.
///
/// # Errors
///
/// Fails if Valgrind is not on `PATH` or `--version` exits non-zero.
pub fn valgrind_version() -> Result<String> {
    let output = Command::new("valgrind")
        .arg("--version")
        .output()
        .context("valgrind not found on PATH; install it, e.g. `sudo apt-get install valgrind`")?;
    ensure!(output.status.success(), "`valgrind --version` failed");
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Run `command` under callgrind and collect the regions marked with
/// [`crate::bench()`] from every traced process.
///
/// Profiles and Valgrind logs go to `out_dir`; files left there by a previous
/// run are deleted first. On a valgrind-codspeed build that supports it, the
/// program's randomness comes from a fixed seed (`--deterministic-rng=yes`).
///
/// # Errors
///
/// Fails if Valgrind is missing, the command fails (the error carries the
/// Valgrind logs), a profile cannot be parsed, or two regions share a name.
pub fn measure(command: &[OsString], out_dir: &Path) -> Result<Report> {
    ensure!(!command.is_empty(), "no command to run");
    let valgrind = valgrind_version()?;
    fs::create_dir_all(out_dir)?;
    for path in files_with_extension(out_dir, "out")?
        .into_iter()
        .chain(files_with_extension(out_dir, "log")?)
    {
        fs::remove_file(path)?;
    }

    let status = Command::new("setarch")
        .arg(std::env::consts::ARCH)
        .arg("--addr-no-randomize")
        .arg("valgrind")
        .args(valgrind_args(&valgrind))
        .arg(format!(
            "--callgrind-out-file={}",
            out_dir.join("%p.out").display()
        ))
        .arg(format!(
            "--log-file={}",
            out_dir.join("valgrind.%p.log").display()
        ))
        .args(command)
        .status()
        .context("failed to start setarch")?;
    if !status.success() {
        let mut logs = String::new();
        for path in files_with_extension(out_dir, "log")? {
            logs.push_str(&fs::read_to_string(&path)?);
        }
        bail!("benchmark command failed: {status}\n{logs}");
    }

    let mut benchmarks = BTreeMap::new();
    for path in files_with_extension(out_dir, "out")? {
        let text = fs::read_to_string(&path)?;
        let regions = parse_profile(&text).with_context(|| path.display().to_string())?;
        for (name, metrics) in regions {
            ensure!(
                benchmarks.insert(name.clone(), metrics).is_none(),
                "benchmark `{name}` was measured more than once"
            );
        }
    }
    Ok(Report {
        valgrind,
        benchmarks,
    })
}

fn files_with_extension(dir: &Path, extension: &str) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == extension) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::{CodspeedBuild, DETERMINISTIC_RNG, valgrind_args};

    #[test]
    fn parses_codspeed_builds() {
        assert_eq!(
            CodspeedBuild::parse("valgrind-3.26.0.codspeed14"),
            Some(CodspeedBuild {
                upstream: (3, 26, 0),
                iteration: 14
            })
        );
        assert_eq!(
            CodspeedBuild::parse("3.25.1.codspeed"),
            Some(CodspeedBuild {
                upstream: (3, 25, 1),
                iteration: 0
            })
        );
    }

    #[test]
    fn rejects_upstream_and_malformed_versions() {
        for version in [
            "valgrind-3.26.0",
            "valgrind-3.26.codspeed14",
            "valgrind-3.26.0.1.codspeed14",
            "valgrind-3.26.0.codspeedx",
        ] {
            assert_eq!(CodspeedBuild::parse(version), None, "{version}");
        }
    }

    #[test]
    fn deterministic_rng_only_on_builds_that_have_it() {
        let enabled = |version| valgrind_args(version).contains(&DETERMINISTIC_RNG);
        assert!(!enabled("valgrind-3.26.0"));
        assert!(!enabled("valgrind-3.26.0.codspeed10"));
        assert!(!enabled("valgrind-3.25.1.codspeed"));
        assert!(enabled("valgrind-3.26.0.codspeed11"));
        assert!(enabled("valgrind-3.26.0.codspeed14"));
        assert!(enabled("valgrind-3.27.0.codspeed1"));
    }
}
