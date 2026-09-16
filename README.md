# openchaos

Deterministic simulation library with first-class property-based testing.

Same seed + same schedule ⇒ same event trace and logical metrics. Properties are expressed with [Hegel](https://hegel.dev/) (`TestCase.draw` + shrinking). Measurement ideas (single-run, instrumented regions, exclude nondeterministic noise) are informed by [CodSpeed](https://github.com/CodSpeedHQ/codspeed) — without vendoring CodSpeed.

## Requirements

- Node.js 20.11+

## Setup

```bash
npm install
npm test
```

## Quick demos

```bash
# Deterministic ledger simulation (atomic transfers)
npm run demo

# Same seed, buggy split read-modify-write (lost updates)
npm run demo -- --mode split-rmw --seed 42

# Built-in Hegel checks + determinism smoke
npm run check

# Minimal event-queue example
npm run example
```

Re-run any command with the same `--seed` — traces and metrics match.

## Library sketch

```ts
import { Simulator, check, gs } from "openchaos";
import { test } from "vitest";

type Ctx = { values: number[] } & {
  rng: import("openchaos").SeededRng;
  instrument: import("openchaos").Instrument;
};

test("inbox order is a permutation of scheduled messages", () =>
  check((tc) => {
    const seed = tc.draw(gs.integers({ minValue: 1, maxValue: 1_000_000 }));
    const a = tc.draw(gs.integers({ minValue: 0, maxValue: 50 }));
    const b = tc.draw(gs.integers({ minValue: 0, maxValue: 50 }));
    const sim = new Simulator<Ctx>({ values: [] }, { seed });
    sim.schedule(a, "A", (ctx) => ctx.values.push(1));
    sim.schedule(b, "B", (ctx) => ctx.values.push(2));
    const result = sim.runUntilIdle();
    const sorted = [...result.state.values].sort();
    if (sorted.join(",") !== "1,2") {
      throw new Error(`unexpected values: ${result.state.values}`);
    }
  }));
```

### Core pieces

| Module | Role |
|--------|------|
| `SeededRng` | Reproducible PRNG |
| `Clock` + `EventQueue` | Logical time + stable tie-break by event id |
| `Simulator` | Discrete-event loop, trace, replay stability |
| `Instrument` | CodSpeed-inspired region/step counters (logical cost, not wall time) |
| `check` / `gs` | Hegel PBT façade (`@hegeldev/hegel`) |
| `runLedgerWorld` | Demo concurrent ledger (`atomic` vs `split-rmw`) |

## Attribution

See [NOTICE](./NOTICE). PBT engine: Hegel (MIT). Simulation/harness ideas: CodSpeed (Apache-2.0, reference only).

## Status

First slice: sim primitives + Hegel integration + ledger demo. Not a multi-language protocol server, not CPU microarchitecture simulation.
