//! openchaos — deterministic simulation with first-class property-based testing.
//!
//! # Modules
//!
//! - [`sim`] — seeded RNG, logical clock, event scheduler, replayable worlds
//! - [`pbt`] — Hegel-inspired generators, `TestCase::draw`, shrinking, `check`
//! - [`instrument`] — CodSpeed-inspired simulation meters and `bench_sim`
//!
//! API shapes are adapted from [Hegel](https://hegel.dev/) (MIT) and instrumentation
//! ideas from [CodSpeed](https://github.com/CodSpeedHQ/codspeed) (Apache-2.0).
//! This crate does not vend or link those projects.

#![deny(missing_docs)]

pub mod instrument;
pub mod pbt;
pub mod sim;

pub use instrument::{bench_sim, Meter, SimReport, Span};
pub use pbt::{check, check_with, generators, CheckConfig, CheckError, CheckResult, TestCase};
pub use sim::{Clock, EventId, Seed, SimRng, SimWorld, TimedEvent};
