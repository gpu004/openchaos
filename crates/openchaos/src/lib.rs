#![doc = include_str!("../README.md")]
#![forbid(clippy::disallowed_types)]
#![expect(clippy::test_attr_in_doctest, reason = "the README shows a whole test")]

#[cfg(not(tokio_unstable))]
compile_error!(
    "openchaos needs tokio's seeded scheduler. Put this in .cargo/config.toml:\n\n\
     [build]\nrustflags = [\"--cfg\", \"tokio_unstable\"]\n"
);

mod os;
mod plan;
mod run;

pub use plan::{CALM, Fault, Kind, Plan};
pub use run::{check, note};
pub use turmoil;
