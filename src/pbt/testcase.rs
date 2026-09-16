//! Choice tape + draw surface (Hegel-shaped `TestCase`).

use crate::pbt::generators::Generator;
use crate::sim::{Seed, SimRng};

/// A single property-test case: seeded RNG plus a recorded choice tape.
///
/// Draws append to the tape so shrinking can replay and minimize failures.
#[derive(Debug)]
pub struct TestCase {
    seed: Seed,
    rng: SimRng,
    /// Raw choices consumed by generators (u64 units).
    choices: Vec<u64>,
    /// When replaying a shrunk tape, choices are taken from here first.
    replay: Option<Vec<u64>>,
    replay_idx: usize,
    rejects: u32,
}

impl TestCase {
    /// Fresh test case from a seed (generation mode).
    pub fn new(seed: Seed) -> Self {
        Self {
            seed,
            rng: SimRng::from_seed(seed),
            choices: Vec::new(),
            replay: None,
            replay_idx: 0,
            rejects: 0,
        }
    }

    /// Replay a previously recorded choice tape (still keyed by seed for RNG).
    pub fn from_tape(seed: Seed, tape: Vec<u64>) -> Self {
        Self {
            seed,
            rng: SimRng::from_seed(seed),
            choices: Vec::new(),
            replay: Some(tape),
            replay_idx: 0,
            rejects: 0,
        }
    }

    /// Seed for this case.
    pub fn seed(&self) -> Seed {
        self.seed
    }

    /// Recorded choices so far (generation or replay).
    pub fn choices(&self) -> &[u64] {
        &self.choices
    }

    /// Draw a value from `gen` (Hegel-style).
    pub fn draw<G: Generator>(&mut self, gen: G) -> G::Output {
        gen.generate(self)
    }

    /// Reject this example and ask the runner to try another (precondition).
    pub fn reject(&mut self) {
        self.rejects = self.rejects.saturating_add(1);
    }

    /// How many times [`Self::reject`] was called.
    pub fn reject_count(&self) -> u32 {
        self.rejects
    }

    /// Internal: next raw choice in `0..bound`.
    pub(crate) fn choice(&mut self, bound: u64) -> u64 {
        let value = if let Some(tape) = &self.replay {
            if self.replay_idx < tape.len() {
                let v = tape[self.replay_idx];
                self.replay_idx += 1;
                if bound == 0 {
                    0
                } else {
                    v.min(bound.saturating_sub(1))
                }
            } else {
                // Exhausted replay tape: pad with zeros so shrink stays deterministic.
                0
            }
        } else {
            self.rng.gen_range(bound)
        };
        self.choices.push(value);
        value
    }

    /// Internal: inclusive integer draw.
    pub(crate) fn choice_inclusive(&mut self, min: u64, max: u64) -> u64 {
        debug_assert!(min <= max);
        let span = max - min;
        min + self.choice(span.saturating_add(1))
    }
}
