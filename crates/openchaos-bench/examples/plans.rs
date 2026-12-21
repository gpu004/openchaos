//! Benchmarks drawing fault plans and listing smaller ones. Both stay on one thread, so callgrind
//! counts the same instructions every time.

use openchaos::Plan;
use openchaos_bench::bench;

fn main() {
    bench(c"plan/draw_1000", || {
        (0..1_000)
            .map(|seed| Plan::random(seed, 5).faults.len())
            .sum::<usize>()
    });
    bench(c"plan/smaller_100", || {
        (0..100)
            .map(|seed| Plan::random(seed, 5).smaller().len())
            .sum::<usize>()
    });
}
