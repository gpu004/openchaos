---
name: correct
description: "Find the mistakes agents keep repeating in this repo and make each one impossible. Try architecture first, then types, then a lint whose error names the fix, then a test, and write docs last. Prove each check fails on a real past mistake. Use for /correct, each time the operator corrects you, and when CI fails on main."
---

# Correct

The operator keeps correcting agents in this repo for the same mistakes. Change the repo so the next agent can't make them.

Assume every contributor is an agent that sees only the files it opened, copies the nearest example, and takes the shortest path that compiles. Design the repo so a change that looks right from one file is right for the whole repo.

## Find the mistake classes

First, read failed CI runs (`gh run list --status failure`, then `gh run view <id> --log-failed`), recent commits, reverts, review comments, agent instruction files, and comments that explain workarounds. Include scheduled runs on main, because no PR shows them. Group the mistakes into classes. A class counts once it has happened twice, or once if it is still failing.

Look for causes outside the repo too: a new upstream release, an unpinned tool, a GitHub setting, or a setup step that a clone never ran. Pin the version, or make `scripts/check.sh` fail when the setup is missing. If only the operator can change the cause, name the exact setting and ask.

## Fix each class at the highest level that works

1. **Eliminate it with architecture.** Give each piece of state one owner and each task one supported way. Hide internals so the wrong import fails. Replace hand-synced lists with one source of truth. Delete old ways and dead code an agent would copy.
2. **Enforce it with types so the bad state can't be written.** If bad code still compiles, add a lint or CI check whose error names the file, type, or function to use instead. If the pattern is already common, fail only when a change adds more.
3. **Test the behavior.** Fix or delete any test that would still pass if every function it calls returned nothing.
4. **Write docs or agent rules last, only for judgment calls.** Nothing fails when an agent skips them.

## Fix and prove

Then fix the most frequent classes now, one commit each. Prove each new check fails on a real past mistake. Run the same command locally and in CI. Exceptions go on the offending line with a reason.

## Check that the fix held

A merged fix is not finished until the check that failed has passed on main. Read the next run of the same kind. For a scheduled run, ask the operator before starting one early with `gh workflow run lint.yml --ref main`. If it is still red, the class is still open.

## Keep the rules short

Add a rule to `AGENTS.md` only when no type, lint or script can enforce it, and say why. If the mistake broke a rule that was already there, the rule did not work, so fix the mistake at a higher level in the same change. Delete a rule once its mistake can't happen.

**Reply:** each class with its evidence, the level you picked, why a higher level didn't work, and the run that shows the fix held or what is still waiting on one.
