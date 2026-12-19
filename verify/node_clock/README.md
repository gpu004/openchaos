# Proof of the node clock

Covers `local`, `global_at` and `saturate` in `crates/openchaos-core/src/dst/node_clock.rs`.

| File | Contents |
| --- | --- |
| `specs/Lib.antt` | What `local` and `global_at` promise. Read this first. |
| `specs/Lemmas.antt` | The proof, for a model that follows the code step by step |
| `check-math.sh RATTLE_REPO [ANTT_BINARY_DIR]` | Checks the proof, then computes the test vectors with the model |
| `crates/openchaos-core/testdata/node_clock_vectors.tsv` | 164 cases that the Rust tests check too |

AnTT is part of [Rattle](https://github.com/anthropics/rattle). CI does not run this check.

The proof is about the model, not the compiled Rust. Only the vectors and a reader connect the two.

`global_at` reaches its target exactly when the clock can read the target by global time `u64::MAX`
(`reaches_iff_possible`). `NodeClock::due` is not in the model. It relies on that theorem: if the
clock reads less than the target at the time `global_at` gives, no later time would do, so the timer
is never queued.

After a deliberate change to the arithmetic, copy the table that `vectors_match_the_verified_model`
prints into `node_clock_vectors.tsv`, change `computed` in `Lemmas.antt` to match, and run
`check-math.sh`.
