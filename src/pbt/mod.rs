//! Hegel-inspired property-based testing surface.
//!
//! The API mirrors Hegel's `TestCase` / `draw` / generators shape
//! ([hegel.dev](https://hegel.dev/)) without linking libhegel.

pub mod generators;

mod check;
mod shrink;
mod testcase;

pub use check::{check, check_with, CheckConfig, CheckError, CheckResult};
pub use testcase::TestCase;
