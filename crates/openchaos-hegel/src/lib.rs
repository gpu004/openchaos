#![doc = include_str!("../README.md")]
#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]

use core::cell::Cell;
use hegel::TestCase;
use hegel::generators as gs;
use openchaos::Plan;
use openchaos::turmoil::Sim;

thread_local! {
    static SMALLEST: Cell<Option<Plan>> = const { Cell::new(None) };
}

/// Runs the simulation once, with faults aimed at `hosts` that Hegel picks.
///
/// Hegel shrinks what your test draws. openchaos shrinks the faults, once, at the first failure,
/// and keeps the result while Hegel goes on.
///
/// # Panics
///
/// When the run fails, with a timeline and the smallest plan that still fails.
pub fn check(tc: &TestCase, hosts: &[&str], build: impl Fn(&mut Sim<'_>) + Sync) {
    let seed = tc.draw_silent(gs::integers::<u16>());
    let fails = |plan: &Plan| plan.fails(hosts, &build);
    let drawn = Plan::random(seed.into(), hosts.len());
    if fails(&drawn) {
        let smallest = SMALLEST
            .take()
            .filter(fails)
            .unwrap_or_else(|| drawn.shrink(fails));
        SMALLEST.set(Some(smallest.clone()));
        smallest.check(hosts, build);
    }
}
