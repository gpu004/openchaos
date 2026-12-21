# openchaos

[![CodSpeed](https://img.shields.io/endpoint?url=https://codspeed.io/badge.json)](https://app.codspeed.io/gpu004/openchaos?utm_source=badge)

Deterministic discrete-event simulation for property-based tests written with
[Hegel](https://hegel.dev/).

| Package | Path | Contents |
| --- | --- | --- |
| `openchaos-core` | `crates/openchaos-core` | Seed, RNG, clock, event queue, `SimWorld`, and `Cluster` (nodes, faulty network, skewed clocks). No dependencies. |
| `openchaos-bench` | `crates/openchaos-bench` | Runs benchmarks under callgrind and compares instruction-count reports. Trimmed from CodSpeed. Also holds the Divan benchmarks that CodSpeed runs on every pull request. |
| `openchaos` | `lang/rust` | Re-exports core and adds Hegel generators and `Scenario`, a shrinkable run of a `Cluster`. |

Requires Rust 1.100+.

```bash
cargo test --workspace
```

## Benchmarks

`crates/openchaos-bench/benches/sim.rs` measures the `SimWorld` event loop,
`Scenario::replay` of a 3, 5 and 9 node cluster under network, clock and node
faults, and `Trace::hash` and `Display` on the resulting trace. The `codspeed`
workflow runs them in CodSpeed's CPU simulation on every pull request and push
to `main`, and [CodSpeed](https://app.codspeed.io/gpu004/openchaos) comments on
the pull request when a benchmark gets slower or faster.

```bash
cargo bench -p openchaos-bench --bench sim
```

To measure them as CI does, install `cargo-codspeed` and the
[CodSpeed CLI](https://codspeed.io/docs/cli), then run:

```bash
cargo codspeed build -m simulation -p openchaos-bench
codspeed run --mode simulation -- cargo codspeed run -m simulation -p openchaos-bench
```

## Quick start

A `Scenario` holds a seed, a `SimConfig`, timed faults and client requests.
`check` runs it on your nodes, heals the network, restarts every node, runs
until no events remain or `max_steps` is reached, then calls your property. The
property gets `Settled::Drained` or `Settled::Running` to tell those apart. If
`max_steps` runs out before every node is restarted, `check` fails. On any
failure, including a panic in a node, it panics with the shrunk scenario, the
trace hash and the trace.

```rust
use hegel::{generators as gs, TestCase};
use openchaos::{Cluster, Scenario, Settled};

#[hegel::test]
fn no_acked_write_is_lost(tc: TestCase) {
    let scenario = Scenario::draw(&tc, 3, gs::integers::<u8>(), 50_000);
    scenario.check(my_nodes(), |cluster: &Cluster<MyNode>, settled| {
        if settled == Settled::Running {
            Err("still replicating after 50000 steps".to_owned())
        } else if lost_writes(cluster).is_empty() {
            Ok(())
        } else {
            Err("acknowledged write lost".to_owned())
        }
    });
}
```

`replay` converts each request op into the node's message type with `From`
and delivers it to `Node::on_request`. `scenario.replay(nodes)` returns the same
cluster, with the same `trace().hash()`, every time, and how the run ended.

[`lang/rust/examples/sim/replicated_kv.rs`](lang/rust/examples/sim/replicated_kv.rs)
is a 3-node replicated KV store. Its leader acknowledges writes either after a
follower stores them (`kv`) or immediately (`kv-early`). Hegel shrinks the
immediate version to one write at time 0 and a leader crash at time 1:

```text
property failed: acknowledged write WriteId { epoch: 0, index: 0 } missing on node 0
seed 0
...
max-steps 50000
at 1 crash 0
at 0 request 0 put 0 0
trace hash 0x...
t=0 request ->0 #0
t=1 crash 0
t=2 restart 0
...
```

The lines from `seed` up to `trace hash` are the scenario. Save them to a file to
replay the failure without Hegel:

```bash
cargo run -p openchaos --example sim -- run kv-early failure.scenario
cargo run -p openchaos --example sim -- check
```

`run` prints the trace, final node state, verdict and trace hash. `check` compares
the scenarios in `lang/rust/tests/golden` with their saved traces, as `cargo test`
does, and prints a diff. `--help` on either lists its exit codes.

## Design

- `openchaos-core` does not depend on Hegel. Hegel generates test inputs in the
  language packages, and the core only sees the resulting `Seed` and schedule
  calls. A package for another Hegel language can wrap the same core.
- Each `SimWorld` owns one RNG, seeded from its `Seed`. Model code draws
  randomness from `world.rng()` and nowhere else, so a seed replays a run
  exactly. `Seed::stream("net")` derives a separate seed for a subsystem.
- The event queue stores plain payloads, not callbacks. `step` returns the next
  payload and the caller handles it, or `run` passes each payload to an
  `EventHandler`. Handlers can schedule more events.
- The queue owns the clock. `schedule_at` returns `Err(InPast)` for a time
  earlier than `clock()`, so `step` can only move time forward.
- `Cluster<N: Node>` runs user state machines on a `SimWorld`. Handlers get a
  `Ctx` to send messages and set timers; the cluster applies those after the
  handler returns. `SimConfig` holds every fault parameter: per-link latency,
  drop and duplicate rates, reordering, and per-node clock skew and drift.
  Partitions, crashes and restarts are `Fault` values scheduled at a global
  time. A crash discards the node's pending timers and calls `on_crash`, where
  the node resets whatever state it treats as volatile. A fault that names an
  unknown node is rejected when it is scheduled.
- `Cluster::inject` queues a client request for `Node::on_request`. Clients
  are outside the network, so partitions and loss do not affect requests, but
  a request to a down node is dropped.
- `Cluster::trace()` records every send, delivery, request, drop, timer and
  fault that changed something, and `Display` prints one entry per line. It
  leaves out message payloads.
  The same seed, config, nodes and faults give the same `Trace::encode()`
  bytes and the same `Trace::hash()`.

## Not yet simulated

Disk I/O (latency, torn writes, fsync loss) is the planned next fault domain.

## License

MIT OR Apache-2.0. See [NOTICE](NOTICE) for attribution.
