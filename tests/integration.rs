//! End-to-end checks tying sim + PBT + instrumentation together.

use openchaos::generators;
use openchaos::{bench_sim, check_with, CheckConfig, Clock, Seed, SimWorld};

#[test]
fn pbt_over_sim_schedule_is_deterministic() {
    let result = check_with(
        CheckConfig {
            examples: 40,
            seed: Seed::new(123),
            max_rejects: 10,
        },
        |tc| {
            let seed = Seed::new(tc.draw(generators::integers().max_value(10_000)));
            let delays = tc.draw(
                generators::vecs(generators::integers().min_value(0).max_value(20)).max_size(8),
            );

            let mut a = SimWorld::new(seed);
            let mut b = SimWorld::new(seed);
            for d in &delays {
                a.schedule_in(*d, *d);
                b.schedule_in(*d, *d);
            }
            while a.step().is_some() {}
            while b.step().is_some() {}
            assert_eq!(a.trace(), b.trace());
        },
    );
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn bench_sim_over_world_reports_steps() {
    let report = bench_sim("queue", |meter| {
        let mut world = SimWorld::new(Seed::new(9));
        for i in 0..10u64 {
            world.schedule_at(Clock::new(i), i);
        }
        while world.step().is_some() {}
        meter.merge(world.meter());
    });
    assert_eq!(report.meter.steps, 10);
    assert_eq!(report.meter.events, 10);
}
