//! Property check runner with shrinking.

use crate::pbt::shrink::shrink_tape;
use crate::pbt::testcase::TestCase;
use crate::sim::Seed;
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe, RefUnwindSafe, UnwindSafe};

/// Configuration for [`check_with`].
#[derive(Debug, Clone)]
pub struct CheckConfig {
    /// How many random examples to try.
    pub examples: u32,
    /// Base seed; example `i` uses `base.derive(i as u64)`.
    pub seed: Seed,
    /// Maximum reject retries per example.
    pub max_rejects: u32,
}

impl Default for CheckConfig {
    fn default() -> Self {
        Self {
            examples: 100,
            seed: Seed::new(0x0C_0A05_5EED),
            max_rejects: 50,
        }
    }
}

/// Successful check summary.
#[derive(Debug, Clone)]
pub struct CheckResult {
    /// Examples that ran to completion without failure.
    pub passed: u32,
    /// Base seed used for the run.
    pub seed: Seed,
}

/// Failure after optional shrinking.
#[derive(Debug, Clone)]
pub struct CheckError {
    /// Seed of the failing example.
    pub seed: Seed,
    /// Minimal (or original) choice tape that still fails.
    pub choices: Vec<u64>,
    /// Panic / assertion message if captured.
    pub message: String,
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "property failed (seed {}, choices {:?}): {}",
            self.seed, self.choices, self.message
        )
    }
}

impl std::error::Error for CheckError {}

/// Run `property` under the default config.
pub fn check<F>(property: F) -> Result<CheckResult, CheckError>
where
    F: Fn(&mut TestCase) + UnwindSafe + RefUnwindSafe,
{
    check_with(CheckConfig::default(), property)
}

/// Run `property` with an explicit config.
pub fn check_with<F>(config: CheckConfig, property: F) -> Result<CheckResult, CheckError>
where
    F: Fn(&mut TestCase) + UnwindSafe + RefUnwindSafe,
{
    let mut passed = 0u32;

    for i in 0..config.examples {
        let seed = config.seed.derive(u64::from(i));
        let mut rejects = 0u32;

        loop {
            let mut tc = TestCase::new(seed);
            let outcome = run_property(&property, &mut tc);

            match outcome {
                PropOutcome::Pass => {
                    passed += 1;
                    break;
                }
                PropOutcome::Reject => {
                    rejects += 1;
                    if rejects > config.max_rejects {
                        break;
                    }
                }
                PropOutcome::Fail(message) => {
                    let original = tc.choices().to_vec();
                    let seed_for_shrink = seed;
                    let shrunk = shrink_tape(&original, |tape| {
                        let mut replay = TestCase::from_tape(seed_for_shrink, tape.to_vec());
                        matches!(run_property(&property, &mut replay), PropOutcome::Fail(_))
                    });
                    let mut final_tc = TestCase::from_tape(seed, shrunk.clone());
                    let final_msg = match run_property(&property, &mut final_tc) {
                        PropOutcome::Fail(m) => m,
                        _ => message,
                    };
                    return Err(CheckError {
                        seed,
                        choices: shrunk,
                        message: final_msg,
                    });
                }
            }
        }
    }

    Ok(CheckResult {
        passed,
        seed: config.seed,
    })
}

enum PropOutcome {
    Pass,
    Reject,
    Fail(String),
}

fn run_property<F>(property: &F, tc: &mut TestCase) -> PropOutcome
where
    F: Fn(&mut TestCase) + UnwindSafe,
{
    let rejects_before = tc.reject_count();
    let result = catch_unwind(AssertUnwindSafe(|| property(tc)));
    match result {
        Ok(()) => {
            if tc.reject_count() > rejects_before {
                PropOutcome::Reject
            } else {
                PropOutcome::Pass
            }
        }
        Err(payload) => {
            let message = panic_message(payload);
            PropOutcome::Fail(message)
        }
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "property panicked".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pbt::generators;

    #[test]
    fn passing_property() {
        let result = check(|tc| {
            let n = tc.draw(generators::integers().max_value(50));
            assert!(n <= 50);
        });
        assert!(result.is_ok());
    }

    #[test]
    fn failing_property_shrinks() {
        let err = check_with(
            CheckConfig {
                examples: 50,
                seed: Seed::new(1),
                max_rejects: 10,
            },
            |tc| {
                let n = tc.draw(generators::integers().min_value(0).max_value(100));
                assert!(n < 90, "n was {n}");
            },
        )
        .unwrap_err();
        assert!(!err.choices.is_empty());
        // Shrunk value should still be >= 90.
        assert!(err.choices[0] >= 90);
    }
}
