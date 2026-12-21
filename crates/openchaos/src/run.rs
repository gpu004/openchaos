use crate::os;
use crate::plan::{Kind, Plan};
use core::cell::RefCell;
use core::fmt;
use core::num::NonZero;
use core::panic::AssertUnwindSafe;
use core::time::Duration;
use std::panic::{self, catch_unwind};
use std::sync::Once;
use std::thread::{self, ScopedJoinHandle};
use turmoil::{Builder, Sim};

const TIME_LIMIT: Duration = Duration::from_secs(60);

/// Runs the simulation `build` sets up `runs` times, each time with other faults aimed at `hosts`.
/// The plans are always the same ones in the same order, so a test does not pass by luck.
///
/// A run passes when every [`Sim::client`] returns `Ok`. It fails when one returns an error,
/// anything panics, or a client is still running after 60 simulated seconds.
///
/// # Panics
///
/// When a run fails, with a timeline and the smallest plan that still fails.
pub fn check(runs: u64, hosts: &[&str], build: impl Fn(&mut Sim<'_>) + Sync) {
    let fails = |plan: &Plan| plan.fails(hosts, &build);
    let plans = (0..runs).map(|seed| Plan::random(seed, hosts.len()));
    if let Some(plan) = first_failing(plans, fails) {
        plan.shrink(fails).check(hosts, build);
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "the earliest failing plan wins, whichever thread is done first"
)]
pub(crate) fn first_failing(
    mut plans: impl Iterator<Item = Plan>,
    fails: impl Fn(&Plan) -> bool + Sync,
) -> Option<Plan> {
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    loop {
        let batch: Vec<Plan> = plans.by_ref().take(cores).collect();
        if batch.is_empty() {
            return None;
        }
        let failed: Vec<bool> = thread::scope(|scope| {
            let runs: Vec<_> = batch
                .iter()
                .map(|plan| scope.spawn(|| fails(plan)))
                .collect();
            runs.into_iter().map(join).collect()
        });
        if let Some(first) = failed.iter().position(|&failed| failed) {
            return batch.into_iter().nth(first);
        }
    }
}

fn join<T>(run: ScopedJoinHandle<'_, T>) -> T {
    match run.join() {
        Ok(result) => result,
        Err(payload) => panic::resume_unwind(payload),
    }
}

/// Adds a line to the timeline shown when the run fails.
pub fn note(text: impl fmt::Display) {
    let at = turmoil::sim_elapsed().unwrap_or_default();
    record(at, &text);
}

thread_local! {
    static TIMELINE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static PANIC: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn record(at: Duration, text: &dyn fmt::Display) {
    TIMELINE.with_borrow_mut(|lines| lines.push(format!("{:>6}ms  {text}", at.as_millis())));
}

#[derive(PartialEq, Eq)]
struct Outcome {
    failure: Option<String>,
    timeline: Vec<String>,
}

impl Plan {
    /// Whether this plan breaks the simulation. Together with [`Plan::random`] and
    /// [`Plan::shrink`] this is all another search needs.
    pub fn fails(&self, hosts: &[&str], build: &(impl Fn(&mut Sim<'_>) + Sync)) -> bool {
        self.run(hosts, build).failure.is_some()
    }

    /// Runs this exact plan. Use it to keep a failure as a regression test.
    ///
    /// # Panics
    ///
    /// When the run fails, as [`check`] does.
    #[expect(clippy::panic, reason = "a test fails by panicking")]
    pub fn check(&self, hosts: &[&str], build: impl Fn(&mut Sim<'_>) + Sync) {
        let first = self.run(hosts, &build);
        let Some(failure) = &first.failure else {
            return;
        };
        let again = self.run(hosts, &build);
        assert!(
            first == again,
            "the same plan ran differently twice, so something outside the simulation leaks in \
             (a real thread, a real socket, a static)\n{self}\nfirst: {failure}\nthen:  {}",
            again.failure.as_deref().unwrap_or("passed")
        );
        panic!("{failure}\n\n{}\n\n{self}", first.timeline.join("\n"));
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "a new thread gives every thread-local a fresh start, and nothing else shares it"
    )]
    fn run(&self, hosts: &[&str], build: &(impl Fn(&mut Sim<'_>) + Sync)) -> Outcome {
        catch_panics_quietly();
        let simulate = || {
            os::simulate(self.seed);
            let mut now = Duration::ZERO;
            let result = catch_unwind(AssertUnwindSafe(|| self.simulate(hosts, build, &mut now)));
            let failure = match result {
                Ok(result) => result.err(),
                Err(_) => Some(PANIC.take().unwrap_or_else(|| "panicked".to_owned())),
            };
            record(now, &if failure.is_some() { "fails" } else { "passes" });
            Outcome {
                failure,
                timeline: TIMELINE.take(),
            }
        };
        thread::scope(|scope| join(scope.spawn(simulate)))
    }

    fn simulate(
        &self,
        hosts: &[&str],
        build: &impl Fn(&mut Sim<'_>),
        now: &mut Duration,
    ) -> Result<(), String> {
        let mut sim = Builder::new()
            .rng_seed(self.seed)
            .max_message_latency(Duration::from_millis(self.latency_ms))
            .simulation_duration(TIME_LIMIT)
            .tcp_capacity(4096)
            .build();
        build(&mut sim);
        let mut before = Vec::new();
        loop {
            *now = sim.elapsed();
            os::set_elapsed(*now);
            let active: Vec<&Kind> = self.active(*now).collect();
            if active != before {
                apply(&mut sim, hosts, &before, &active);
            }
            before = active;
            if sim.step().map_err(|error| error.to_string())? {
                return Ok(());
            }
        }
    }
}

fn apply(sim: &mut Sim<'_>, hosts: &[&str], before: &[&Kind], active: &[&Kind]) {
    let now = sim.elapsed();
    let changed = |hit: &dyn Fn(&Kind) -> bool| {
        let is_hit = active.iter().any(|kind| hit(kind));
        (is_hit != before.iter().any(|kind| hit(kind))).then_some(is_hit)
    };
    for (host, &name) in hosts.iter().enumerate() {
        match changed(&|kind| *kind == Kind::Crash(host)) {
            Some(true) => {
                record(now, &format_args!("{name} crashes"));
                sim.crash(name);
            }
            Some(false) => {
                record(now, &format_args!("{name} restarts"));
                sim.bounce(name);
            }
            None => {}
        }
        for (peer, &other) in hosts.iter().enumerate().skip(host + 1) {
            let there = changed(&|kind| kind.blocks(host, peer));
            let back = changed(&|kind| kind.blocks(peer, host));
            let lines = [
                relink(sim, name, other, there),
                relink(sim, other, name, back),
            ];
            match (there, back) {
                (Some(true), Some(true)) => {
                    record(now, &format_args!("{name} and {other} lose contact"));
                }
                (Some(false), Some(false)) => {
                    record(now, &format_args!("{name} and {other} reconnect"));
                }
                _ => lines.iter().flatten().for_each(|line| record(now, line)),
            }
        }
    }
}

fn relink(sim: &Sim<'_>, from: &str, to: &str, blocked: Option<bool>) -> Option<String> {
    Some(if blocked? {
        sim.partition_oneway(from, to);
        format!("{to} stops hearing {from}")
    } else {
        sim.repair_oneway(from, to);
        format!("{to} hears {from} again")
    })
}

fn catch_panics_quietly() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let default = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if os::is_simulated() {
                PANIC.with_borrow_mut(|first| {
                    first.get_or_insert_with(|| info.to_string());
                });
            } else {
                default(info);
            }
        }));
    });
}
