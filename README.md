# openchaos

Deterministic simulation library with first-class property-based testing.

openchaos combines:

- **Discrete-event simulation** — seeded RNG, logical clock, priority scheduler, replayable traces
- **Hegel-inspired PBT** — `TestCase::draw`, generators, shrinking ([hegel.dev](https://hegel.dev/), MIT ideas/API shape)
- **CodSpeed-inspired instrumentation** — run-once simulation meters for logical work ([CodSpeed](https://github.com/CodSpeedHQ/codspeed), Apache-2.0 ideas)

No auth, database, or external services required.

## Requirements

- Rust 1.70+ (`rustc` / `cargo`)

## Quick start

```bash
cargo test
cargo run --example lru_capacity
cargo run --example sim_bench
```

## Library sketch

```rust
use openchaos::generators;
use openchaos::{check, Seed, SimWorld, Clock, bench_sim};

// Property-based test (Hegel-shaped)
check(|tc| {
    let n = tc.draw(generators::integers().max_value(100));
    assert!(n <= 100);
}).expect("property holds");

// Deterministic sim
let mut world = SimWorld::new(Seed::new(1));
world.schedule_at(Clock::new(5), "hello");
assert_eq!(world.step().unwrap().payload, "hello");

// Simulation bench (CodSpeed-inspired logical metrics)
let report = bench_sim("steps", |m| {
    m.record_step();
    m.record_bytes(32);
});
println!("{report}");
```

## Inspiration & licenses

API *shapes* and concepts are adapted from Hegel (MIT) and CodSpeed (Apache-2.0).
This repository does not vendor those codebases. openchaos is dual-licensed
[MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE).

## Status

First slice: core sim primitives, PBT surface with shrinking, and simulation meters.
