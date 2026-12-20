//! Line-based text form of a [`Scenario`], so a failing run can be saved and replayed.

use core::fmt;
use core::str::FromStr;
use std::collections::BTreeSet;

use openchaos_core::{Clock, Fault, Latency, NodeId, Seed, SimConfig};

use crate::scenario::{Request, Scenario};

/// Why a scenario text was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseScenarioError {
    line: Option<usize>,
    why: String,
}

impl fmt::Display for ParseScenarioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {line}: {}", self.why),
            None => f.write_str(&self.why),
        }
    }
}

impl core::error::Error for ParseScenarioError {}

/// One setting or event per line. Parsing it gives back an equal scenario if every `op` prints
/// as one line that `T` can parse, with no space at either end.
impl<T: fmt::Display> fmt::Display for Scenario<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (network, clock) = (&self.config.network, &self.config.clock);
        writeln!(f, "seed {}", self.seed.get())?;
        writeln!(f, "latency {} {}", network.latency.min, network.latency.max)?;
        for ((from, to), latency) in &network.links {
            let (from, to) = (from.get(), to.get());
            writeln!(f, "link {from} {to} {} {}", latency.min, latency.max)?;
        }
        writeln!(f, "drop-per-million {}", network.drop_per_million)?;
        writeln!(f, "duplicate-per-million {}", network.duplicate_per_million)?;
        writeln!(f, "reorder {}", network.reorder)?;
        writeln!(f, "max-skew {}", clock.max_skew)?;
        writeln!(f, "max-drift-ppm {}", clock.max_drift_ppm)?;
        writeln!(f, "max-steps {}", self.max_steps)?;
        for (at, fault) in &self.faults {
            writeln!(f, "at {} {fault}", at.ticks())?;
        }
        for request in &self.workload {
            let (at, to) = (request.at.ticks(), request.to.get());
            writeln!(f, "at {at} request {to} {}", request.op)?;
        }
        Ok(())
    }
}

/// Reads what `Display` writes. Blank lines and lines starting with `#` are skipped. `seed` and
/// `max-steps` are required; other settings default to [`SimConfig::default`].
impl<T> FromStr for Scenario<T>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    type Err = ParseScenarioError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut scenario = Self {
            seed: Seed::new(0),
            config: SimConfig::default(),
            faults: Vec::new(),
            workload: Vec::new(),
            max_steps: 0,
        };
        let mut settings = BTreeSet::new();
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (name, rest) = first_word(line);
            let read = if name == "at" {
                scenario.read_event(rest)
            } else if name != "link" && !settings.insert(name) {
                Err(format!("second `{name}`"))
            } else {
                scenario.read_setting(name, rest)
            };
            read.map_err(|why| ParseScenarioError {
                line: Some(index + 1),
                why,
            })?;
        }
        for name in ["seed", "max-steps"] {
            if !settings.contains(name) {
                return Err(ParseScenarioError {
                    line: None,
                    why: format!("missing `{name}`"),
                });
            }
        }
        Ok(scenario)
    }
}

impl<T> Scenario<T>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    fn read_setting(&mut self, name: &str, value: &str) -> Result<(), String> {
        let (network, clock) = (&mut self.config.network, &mut self.config.clock);
        match name {
            "seed" => self.seed = Seed::new(parse(value)?),
            "latency" => network.latency = parse_latency(value)?,
            "link" => {
                let (from, rest) = first_word(value);
                let (to, latency) = first_word(rest);
                let ends = (parse_node(from)?, parse_node(to)?);
                let replaced = network.links.insert(ends, parse_latency(latency)?);
                if replaced.is_some() {
                    return Err(format!("second `link {from} {to}`"));
                }
            }
            "drop-per-million" => network.drop_per_million = parse(value)?,
            "duplicate-per-million" => network.duplicate_per_million = parse(value)?,
            "reorder" => network.reorder = parse(value)?,
            "max-skew" => clock.max_skew = parse(value)?,
            "max-drift-ppm" => clock.max_drift_ppm = parse(value)?,
            "max-steps" => self.max_steps = parse(value)?,
            _ => return Err(format!("unknown setting `{name}`")),
        }
        Ok(())
    }

    fn read_event(&mut self, text: &str) -> Result<(), String> {
        let (at, event) = first_word(text);
        let at = Clock::new(parse(at)?);
        let (name, rest) = first_word(event);
        let fault = match name {
            "request" => {
                let (to, op) = first_word(rest);
                let (to, op) = (parse_node(to)?, parse(op)?);
                self.workload.push(Request { at, to, op });
                return Ok(());
            }
            "partition" => {
                let side: Result<_, _> = rest.split_whitespace().map(parse_node).collect();
                Fault::Partition(side?)
            }
            "heal" if rest.is_empty() => Fault::Heal,
            "crash" => Fault::Crash(parse_node(rest)?),
            "restart" => Fault::Restart(parse_node(rest)?),
            _ => return Err(format!("unknown event `{event}`")),
        };
        self.faults.push((at, fault));
        Ok(())
    }
}

fn first_word(text: &str) -> (&str, &str) {
    text.split_once(' ').unwrap_or((text, ""))
}

fn parse<V>(text: &str) -> Result<V, String>
where
    V: FromStr,
    V::Err: fmt::Display,
{
    text.parse()
        .map_err(|error| format!("cannot read `{text}`: {error}"))
}

fn parse_node(text: &str) -> Result<NodeId, String> {
    parse(text).map(NodeId::new)
}

fn parse_latency(text: &str) -> Result<Latency, String> {
    let (min, max) = first_word(text);
    Ok(Latency {
        min: parse(min)?,
        max: parse(max)?,
    })
}
