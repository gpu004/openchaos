//! The same plan must run the same way twice, and openchaos must say so when it does not.

#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "these tests check the randomness and the leaks that the lints ban"
)]

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use openchaos::{Fault, Kind, Plan, note};
use std::collections::HashSet;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tokio::time::sleep;

const PLAN: Plan = Plan {
    seed: 7,
    latency_ms: 1,
    faults: Vec::new(),
};

#[test]
#[should_panic(expected = "always fails")]
fn hash_order_repeats_because_the_os_randomness_behind_it_does() {
    PLAN.check(&[], |sim| {
        sim.client("client", async {
            note(format_args!("{:?}", (0..100).collect::<HashSet<u32>>()));
            Err("always fails".into())
        });
    });
}

#[test]
#[should_panic(expected = "the same plan ran differently twice")]
fn a_leak_is_reported() {
    static RUNS: AtomicU64 = AtomicU64::new(0);
    PLAN.check(&[], |sim| {
        sim.client("client", async {
            Err(format!("run {}", RUNS.fetch_add(1, Ordering::Relaxed)).into())
        });
    });
}

#[test]
fn shrinking_on_all_cores_ends_at_the_same_plan_as_one_at_a_time() {
    let fails = |plan: &Plan| plan.faults.len() > 1 && plan.faults[1].for_ms > plan.seed;
    for seed in 0..100 {
        let mut expected = Plan::random(seed, 3);
        let plan = expected.clone();
        while let Some(smaller) = expected.smaller().into_iter().find(fails) {
            expected = smaller;
        }
        assert_eq!(plan.shrink(fails), expected);
    }
}

#[test]
fn shrinking_tries_a_plan_that_passed_only_once() {
    static RUNS_WITHOUT_A_FAULT: AtomicU64 = AtomicU64::new(0);
    let plan = Plan {
        faults: vec![Fault {
            at_ms: 0,
            for_ms: 3_000,
            kind: Kind::Crash(0),
        }],
        ..PLAN
    };
    let smallest = plan.shrink(|plan| {
        if plan.faults.is_empty() {
            RUNS_WITHOUT_A_FAULT.fetch_add(1, Ordering::Relaxed);
        }
        plan.faults.iter().any(|fault| fault.for_ms > 100)
    });
    assert!(smallest.faults[0].for_ms < 3_000);
    assert_eq!(RUNS_WITHOUT_A_FAULT.load(Ordering::Relaxed), 32);
}

#[test]
#[should_panic(expected = "Ok(1767225601)")]
fn the_std_clocks_follow_simulated_time() {
    PLAN.check(&[], |sim| {
        sim.client("client", async {
            let start = Instant::now();
            sleep(Duration::from_millis(1_500)).await;
            let error = start.elapsed().abs_diff(Duration::from_millis(1_500));
            assert!(error < Duration::from_millis(1), "{error:?} off");
            let date = SystemTime::now().duration_since(UNIX_EPOCH);
            Err(format!("{:?}", date.map(|date| date.as_secs())).into())
        });
    });
}

#[test]
fn a_loop_that_waits_for_a_std_clock_ends() {
    PLAN.check(&[], |sim| {
        sim.client("client", async {
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(1) {}
            Ok(())
        });
    });
}
