#![no_std]
#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]

extern crate alloc;

mod dst;
mod sim;

pub use dst::{
    ClockConfig, Cluster, Ctx, DropReason, Fault, Latency, MAX_DRIFT_PPM, MsgId, NetworkConfig,
    Node, NodeClock, NodeId, ScheduleError, SimConfig, Trace, TraceEntry,
};
pub use sim::{
    Clock, EventHandler, EventId, InPast, RunSummary, Seed, SimRng, SimWorld, TimedEvent,
};
