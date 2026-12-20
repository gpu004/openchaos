//! Runs a scenario on a named model and renders the result as text.

use crate::replicated_kv::{Ack, Put, no_acked_write_lost, replicas};
use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use core::fmt::Write;
use openchaos::{NodeId, Scenario, Unsettled};
use std::fs;
use std::path::{Path, PathBuf};

const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Model {
    /// Replicated KV store that acknowledges a write once a follower has stored it.
    Kv,
    /// The same store acknowledging at once, which loses writes.
    KvEarly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Pass,
    Fail,
    Unsettled,
}

pub(crate) fn run(model: Model, text: &str) -> Result<(Verdict, String)> {
    let scenario: Scenario<Put> = text.parse()?;
    let ack = match model {
        Model::Kv => Ack::Replicated,
        Model::KvEarly => Ack::Early,
    };
    let (cluster, settled) = scenario.replay(replicas(ack));
    let ids: Vec<NodeId> = cluster.ids().collect();
    for (from, to) in scenario.config.network.links.keys() {
        let known = ids.contains(from) && ids.contains(to);
        ensure!(known, "link {} {}: no such node", from.get(), to.get());
    }
    let (verdict, why) = match settled {
        Err(error @ Unsettled::Rejected(_)) => return Err(error.into()),
        Err(error @ Unsettled::OutOfSteps { .. }) => {
            (Verdict::Unsettled, format!("unsettled: {error}"))
        }
        Ok(settled) => match no_acked_write_lost(&cluster, settled) {
            Ok(()) => (Verdict::Pass, "pass".to_owned()),
            Err(why) => (Verdict::Fail, format!("fail: {why}")),
        },
    };
    let mut report = cluster.trace().to_string();
    for id in ids {
        writeln!(report, "node {} {}", id.get(), cluster.node(id))?;
    }
    writeln!(report, "verdict {why}")?;
    writeln!(report, "hash {:#018x}", cluster.trace().hash())?;
    Ok((verdict, report))
}

pub(crate) struct Golden {
    pub(crate) trace: PathBuf,
    pub(crate) report: String,
}

impl Golden {
    pub(crate) fn unchanged(&self) -> bool {
        fs::read_to_string(&self.trace).is_ok_and(|saved| saved == self.report)
    }
}

pub(crate) fn goldens() -> Result<Vec<Golden>> {
    let mut goldens = Vec::new();
    for dir in entries(Path::new(GOLDEN))? {
        let name = dir.file_name().unwrap_or_default().to_string_lossy();
        let model = Model::from_str(&name, false)
            .map_err(anyhow::Error::msg)
            .with_context(|| dir.display().to_string())?;
        for path in entries(&dir)? {
            if path.extension().is_some_and(|e| e == "scenario") {
                let text = fs::read_to_string(&path)?;
                let (_, report) = run(model, &text).with_context(|| path.display().to_string())?;
                let trace = path.with_extension("trace");
                goldens.push(Golden { trace, report });
            }
        }
    }
    ensure!(!goldens.is_empty(), "no golden scenarios in {GOLDEN}");
    Ok(goldens)
}

fn entries(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir).with_context(|| dir.display().to_string())? {
        paths.push(entry?.path());
    }
    paths.sort();
    Ok(paths)
}
