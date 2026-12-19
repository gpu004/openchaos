# AGENTS.md

## Check

Needs Rust and [uv](https://docs.astral.sh/uv/). CI runs the same script.

```bash
git config core.hooksPath .githooks
sh scripts/check.sh
```

## Rules

Each rule says why no type, lint or script enforces it. A new rule must do the same. If a check could enforce it, write the check instead.

- When a lint fails, fix the code. If an exception is right, put `#[expect(lint, reason = "...")]` on the smallest item. No tool can judge the reason.
- Randomness comes from `SimRng` and time from the logical `Clock`. Lints ban the known alternatives but can't recognize a new one.
- When a review finds a pattern that a check could catch, add the check in the same PR. Only a reader can tell that one finding is a pattern.
- When you change the simulator, put the proof from the table below in the PR. No script can tell whether a trace reaches your change.

## Simulator changes

Run a scenario that reaches the change: `cargo run -p openchaos --example sim -- run <kv|kv-early> <file|->`. Then compare the golden traces in `lang/rust/tests/golden`: `cargo run -p openchaos --example sim -- check`. Use `check --bless` only for an intended trace change, and explain the diff in the PR.

| Changed | Scenario | Proof for the PR |
| --- | --- | --- |
| `network.rs`: latency, loss, duplicates, order, partitions | `kv`, with a message in flight when a partition starts | Trace before and after, showing the `send`, `deliver` and `drop` lines |
| `cluster.rs`: faults, timers, requests | `kv`, with a crash and restart while timers and requests are pending | Trace before and after, showing the `crash`, `restart` and `timer` lines |
| `scenario.rs`, `bind.rs`: drawing, shrinking, replay | `kv-early`, which must still lose a write | The shrunk scenario, and the same trace hash from two runs |

## Skills

- `.agents/skills/structural-review`: before a PR that adds or restructures modules.
- `.agents/skills/correct`: when the operator corrects you, or CI fails on main.
