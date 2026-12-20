//! Hegel properties of the replicated KV store in `examples/sim/replicated_kv.rs`.

#[path = "../examples/sim/replicated_kv.rs"]
mod replicated_kv;

use hegel::generators as gs;
use hegel::{Generator, TestCase};
use openchaos::Scenario;
use replicated_kv::{Ack, Put, no_acked_write_lost, replicas};

const NODES: u32 = 3;
const MAX_STEPS: u64 = 50_000;

fn draw_scenario(tc: &TestCase) -> Scenario<Put> {
    let put = gs::tuples!(gs::integers::<u8>().max_value(3), gs::integers::<u8>())
        .map(|(key, value)| Put { key, value });
    Scenario::draw(tc, NODES, put.print_as_debug(), MAX_STEPS)
}

#[hegel::test(test_cases = 1000)]
fn replicated_acks_survive_crashes_and_partitions(tc: TestCase) {
    draw_scenario(&tc).check(replicas(Ack::Replicated), no_acked_write_lost);
}

#[hegel::test(test_cases = 1000)]
#[should_panic(expected = "property failed: acknowledged write")]
fn early_acks_lose_writes(tc: TestCase) {
    draw_scenario(&tc).check(replicas(Ack::Early), no_acked_write_lost);
}

#[hegel::test]
fn replay_reproduces_the_trace_hash(tc: TestCase) {
    let scenario = draw_scenario(&tc);
    let run = |scenario: &Scenario<Put>| {
        let (cluster, settled) = scenario.replay(replicas(Ack::Replicated));
        (cluster.trace().hash(), settled)
    };
    assert_eq!(run(&scenario), run(&scenario.clone()));
}
