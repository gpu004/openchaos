use crate::run::first_failing;
use core::fmt;
use core::time::Duration;
use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};
use std::collections::BTreeSet;

const MAX_FAULTS: u64 = 6;
const LAST_FAULT_MS: u64 = 3_000;
const LONGEST_FAULT_MS: u64 = 3_000;
const SEEDS_TRIED_WITHOUT_A_FAULT: u64 = 32;

/// From this moment nothing is broken and nothing breaks again. Keep the system busy until then
/// and check it afterwards.
pub const CALM: Duration = Duration::from_millis(LAST_FAULT_MS + LONGEST_FAULT_MS);

/// Everything that decides a run. Equal plans give equal runs.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Plan {
    /// Seeds message delays, task order, `rand` and `HashMap`.
    pub seed: u64,
    /// Longest message delay.
    pub latency_ms: u64,
    pub faults: Vec<Fault>,
}

/// Something that breaks at `at_ms` and is repaired `for_ms` later.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fault {
    pub at_ms: u64,
    pub for_ms: u64,
    pub kind: Kind,
}

/// Numbers are positions in the host list given to [`check`](crate::check).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// The host stops. Its memory and every write it had not synced are gone.
    Crash(usize),
    /// These hosts cannot reach the other hosts. Clients still reach everyone.
    Cut(Vec<usize>),
    /// The other hosts stop hearing these hosts, which still hear everyone. Clients still reach
    /// everyone and get answers.
    Mute(Vec<usize>),
}

impl Plan {
    /// The plan number `seed` for this many hosts. [`check`](crate::check) tries 0, 1, 2 and so on.
    #[must_use]
    pub fn random(seed: u64, hosts: usize) -> Self {
        let mut rng = SmallRng::seed_from_u64(seed);
        Self::draw(seed, hosts, &mut |max| rng.random_range(0..=max))
    }

    fn draw(seed: u64, hosts: usize, choose: &mut impl FnMut(u64) -> u64) -> Self {
        let latency_ms = any_scale(choose, &[1, 10, 100]);
        let faults = if hosts == 0 { 0 } else { choose(MAX_FAULTS) };
        let faults = (0..faults)
            .map(|_| Fault {
                at_ms: choose(LAST_FAULT_MS),
                for_ms: any_scale(choose, &[10, 100, 1_000, LONGEST_FAULT_MS]),
                kind: Kind::draw(hosts, choose),
            })
            .collect();
        Self {
            seed,
            latency_ms,
            faults,
        }
    }

    /// Makes the plan smaller for as long as it still `fails`.
    #[must_use]
    pub fn shrink(mut self, fails: impl Fn(&Self) -> bool + Sync) -> Self {
        let mut passed = BTreeSet::new();
        loop {
            let mut untried = self.smaller();
            untried.retain(|plan| !passed.contains(plan));
            let Some(smaller) = first_failing(untried.iter().cloned(), &fails) else {
                return self;
            };
            passed.extend(untried.into_iter().take_while(|plan| *plan != smaller));
            self = smaller;
        }
    }

    /// Simpler plans to try, the biggest steps first. Every change reshuffles the messages, so a
    /// plan with a fault removed comes with several seeds.
    #[must_use]
    pub fn smaller(&self) -> Vec<Self> {
        let mut plans = Vec::new();
        for skipped in 0..self.faults.len() {
            let mut fewer = self.clone();
            fewer.faults.remove(skipped);
            plans.extend((0..SEEDS_TRIED_WITHOUT_A_FAULT).map(|seed| Self {
                seed,
                ..fewer.clone()
            }));
        }
        let mut change = |edit: &dyn Fn(&mut Self)| {
            let mut plan = self.clone();
            edit(&mut plan);
            if plan != *self {
                plans.push(plan);
            }
        };
        change(&|plan| plan.latency_ms = 1);
        for i in 0..self.faults.len() {
            for part in [1, 2, 4, 8] {
                change(&|plan| {
                    let for_ms = &mut plan.faults[i].for_ms;
                    *for_ms = (*for_ms - *for_ms / part).max(1);
                });
            }
        }
        plans
    }

    pub(crate) fn active(&self, now: Duration) -> impl Iterator<Item = &Kind> {
        let now = now.as_millis();
        self.faults
            .iter()
            .filter(move |fault| {
                (u128::from(fault.at_ms)..u128::from(fault.at_ms + fault.for_ms)).contains(&now)
            })
            .map(|fault| &fault.kind)
    }
}

impl Kind {
    fn draw(hosts: usize, choose: &mut impl FnMut(u64) -> u64) -> Self {
        let mut left: Vec<usize> = (0..hosts).collect();
        let mut take = |choose: &mut dyn FnMut(u64) -> u64| {
            let at = below(choose, left.len());
            left.remove(at)
        };
        match if hosts == 1 { 0 } else { choose(3) } {
            0 | 1 => Self::Crash(take(choose)),
            2 => {
                let size = 1 + below(choose, hosts / 2);
                Self::Cut((0..size).map(|_| take(choose)).collect())
            }
            _ => {
                let size = 1 + below(choose, hosts - 1);
                Self::Mute((0..size).map(|_| take(choose)).collect())
            }
        }
    }

    pub(crate) fn blocks(&self, from: usize, to: usize) -> bool {
        match self {
            Self::Crash(_) => false,
            Self::Cut(side) => side.contains(&from) != side.contains(&to),
            Self::Mute(side) => side.contains(&from) && !side.contains(&to),
        }
    }
}

fn below(choose: &mut dyn FnMut(u64) -> u64, len: usize) -> usize {
    let last = u64::try_from(len - 1).unwrap_or(u64::MAX);
    usize::try_from(choose(last)).unwrap_or(0)
}

fn any_scale(choose: &mut impl FnMut(u64) -> u64, limits: &[u64]) -> u64 {
    let limit = limits[below(choose, limits.len())];
    1 + choose(limit - 1)
}

/// Prints Rust source for the plan.
impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            seed,
            latency_ms,
            faults,
        } = self;
        writeln!(
            f,
            "Plan {{ seed: {seed}, latency_ms: {latency_ms}, faults: vec!["
        )?;
        for Fault {
            at_ms,
            for_ms,
            kind,
        } in faults
        {
            writeln!(
                f,
                "    Fault {{ at_ms: {at_ms}, for_ms: {for_ms}, kind: Kind::{kind} }},"
            )?;
        }
        f.write_str("] }")
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (name, side) = match self {
            Self::Crash(host) => return write!(f, "Crash({host})"),
            Self::Cut(side) => ("Cut", side),
            Self::Mute(side) => ("Mute", side),
        };
        let side: Vec<String> = side.iter().map(usize::to_string).collect();
        write!(f, "{name}(vec![{}])", side.join(", "))
    }
}
