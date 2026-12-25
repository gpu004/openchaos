---
name: structural-review
description: "Review your unlanded work for simpler structure: wrong owner, duplicate state, bolted-on branches, needless wrappers. Use before landing a change that adds or restructures modules."
---

# Structural review

Read the whole diff against main and every file it touches. Look for a change of structure that keeps behavior the same and deletes a branch, mode, helper or layer. Moving the same complexity elsewhere does not count.

Flag these, most serious first:

1. **Wrong owner.** What a fault is, how it is drawn and how it shrinks belong in `crates/openchaos/src/plan.rs`. Turmoil belongs in `run.rs`. Property-testing libraries never belong in `crates/openchaos`.
2. **Two sources of truth.** The same fact is stored, or the same rule written, in two places.
3. **Half-applied state.** An early return or error leaves some fields updated and others not.
4. **Bolted-on branches.** A special case, flag or `Option` parameter changes an unrelated flow. Prefer an enum or a separate type.
5. **Needless layers.** A wrapper only forwards, or a helper repeats an existing one.
6. **Loose types.** A fallback or a wide type hides a state that should be impossible.
7. **Size.** `scripts/lint-arch.sh` fails a non-test file over 500 lines. Split a file by concern before it gets there, not by line count.

Skip naming nits and anything `scripts/check.sh` reports. A few findings you are sure of beat a long list.

Fix what you accept, then run `scripts/dev land`. Do not land while a finding from 1 to 4 is open, unless the commit message says why.

In your reply, give each finding as `file:line`, the problem, and the simpler structure. If you also wrote the change, say so, because a self-review is not independent.
