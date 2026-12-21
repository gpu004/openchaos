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
- In a run, randomness comes from `Plan::seed` and time from turmoil. Lints ban the known alternatives but can't recognize a new one.
- When a review finds a pattern that a check could catch, add the check in the same PR. Only a reader can tell that one finding is a pattern.
- When you change how a run works, put the proof from the table below in the PR. No script can tell whether a timeline reaches your change.

## Changes to a run

`cargo test -p openchaos` must find both openraft bugs and pass without them. For a change below, also put this in the PR:

| Changed | Proof for the PR |
| --- | --- |
| `plan.rs`: how faults are drawn or shrunk | The report of `finds_openraft_issue_2167_and_shrinks_it_to_one_crash` before and after, and how many runs the search and the shrinking took |
| `run.rs`: how faults are applied | A timeline with the crash, restart, cut or reconnect you changed |
| Anything that runs once per simulated millisecond | The CodSpeed result for `run` and `search` |

## Skills

- `.agents/skills/structural-review`: before a PR that adds or restructures modules.
- `.agents/skills/correct`: when the operator corrects you, or CI fails on main.
