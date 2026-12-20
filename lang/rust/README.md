# openchaos (Rust)

Re-exports [`openchaos-core`](../../crates/openchaos-core) and adds
`draw_seed` / `draw_world`, which draw a seed from a Hegel test case, and
`draw_sim_config`, which draws a `SimConfig` for a `Cluster`. `draw_faults`
and `draw_workload` draw timed faults and client requests. `Scenario` bundles
all of these; see the quick start in the [top-level README](../../README.md).
A failing test case prints each draw as a named value, such as
`let faults_1 = [(Clock(0), Crash(NodeId(0)))];` or
`let scenario_1 = Scenario { .. };`.

The workspace `hegel.toml` sets `nondeterminism_strictness = "error"` in the
`development` and `ci` profiles. Since hegeltest 0.48, Hegel accepts a test
that gives different results on the same input and reports its failure with a
caveat. Here, that test fails with `Flaky`, because openchaos simulations must
replay exactly from a seed. Hegel replays only failing test cases, so this
catches a failure that does not reproduce, not a passing run that would trace
differently a second time. The `same_seed_*` and
`replay_reproduces_the_trace_hash` tests check that.

Hegel finds `hegel.toml` by walking up from the test process's working
directory. `cargo test` starts in `lang/rust`, so it finds the file at the
workspace root. A runner that starts tests elsewhere must set `HEGEL_CONFIG`
to the file's path. Otherwise the strictness falls back to Hegel's default, and
`replicated_acks_survive_crashes_and_partitions` fails with an unknown-profile
error.

A setting in `#[hegel::test(...)]` wins over `HEGEL_TEST_CASES` and the other
`HEGEL_*` variables. A test that needs a larger default budget and should still
follow those variables uses a profile instead, as
`replicated_acks_survive_crashes_and_partitions` uses `thorough`.

```rust
use hegel::TestCase;
use openchaos::{draw_world, Clock};

#[hegel::test]
fn example(tc: TestCase) {
    let mut world = draw_world::<u64>(&tc);
    world.schedule_at(Clock::new(0), 1).unwrap();
    assert!(world.step().is_some());
}
```
