# AGENTS.md

## Work

`scripts/dev` is the one way to start, test, measure and land work. `scripts/dev --help` lists everything.

| Step | Command |
| --- | --- |
| See unlanded work, overlaps and CI on main | `scripts/dev status` |
| Get your own worktree from the newest main | `scripts/dev start feat/topic` |
| Run the whole gate | `scripts/dev check` |
| Run one command | `scripts/dev run 'cargo test -p openchaos --test wal'` |
| Explain a CodSpeed change | `scripts/dev bench` |
| See failed logs and CodSpeed on your PR | `scripts/dev pr --wait` |
| Merge, and confirm that CI started on main | `scripts/dev land` |
| Remove the landed worktree | `scripts/dev finish feat/topic` |

- `check`, `run` and `bench` send an exact snapshot of your worktree, uncommitted files included, to the compute server. Four jobs run side by side with 8 cores each, and more wait their turn. Start them in the background and end your turn. Do not poll.
- A job survives your session. Any thread can read it with `scripts/dev wait JOB`. Files a command writes to `$OUT` come back to `target/jobs/JOB/out`.
- Keep reports and evidence with `scripts/dev put NAME PATH`, not in a temporary folder. The server is not a backup.
- Exit code 75 means the server is unreachable. Push the branch and let CI check it.

Set up a clone once. Without a server, `sh scripts/check.sh` runs here and needs Rust and [uv](https://docs.astral.sh/uv/). CI runs the same script.

```bash
git config core.hooksPath .githooks
git config openchaos.remote HOST:/FOLDER
git config openchaos.connect PATH_TO_LOGIN_SCRIPT
```

## Rules

Each rule says why no type, lint or script enforces it. A new rule must do the same. If a check could enforce it, write the check instead.

- When a lint fails, fix the code. If an exception is right, put `#[expect(lint, reason = "...")]` on the smallest item. No tool can judge the reason.
- In a run, randomness comes from `Plan::seed` and time from turmoil. Lints ban the known alternatives but can't recognize a new one.
- Before you delegate or repeat an audit, read the unlanded branches in `scripts/dev status` and name them in the brief. No tool can tell that two briefs ask for the same thing.
- When you finish, say which commits are in main and which are not. Only you know what you were asked for.
- When a review finds a pattern that a check could catch, add the check in the same PR. Only a reader can tell that one finding is a pattern.
- When you change how a run works, put the proof from the table below in the PR. No script can tell whether a timeline reaches your change.

## Changes to a run

`cargo test -p openchaos` must find both openraft bugs and pass without them. For a change below, also put this in the PR:

| Changed | Proof for the PR |
| --- | --- |
| `plan.rs`: how faults are drawn or shrunk | The report of `finds_openraft_issue_2167_and_shrinks_it_to_one_crash` before and after, and how many runs the search and the shrinking took |
| `run.rs`: how faults are applied | A timeline with the crash, restart, cut or reconnect you changed |
| Anything that runs once per simulated millisecond | The CodSpeed result for `run` and `search`, and the table from `scripts/dev bench` if it moved |

## Skills

- `.agents/skills/structural-review`: before a PR that adds or restructures modules.
- `.agents/skills/correct`: when the operator corrects you, or CI fails on main.
