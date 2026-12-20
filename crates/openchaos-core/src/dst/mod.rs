//! Nodes, a faulty network, and skewed clocks on top of [`crate::SimWorld`].

mod cluster;
mod fault;
mod network;
mod node;
mod node_clock;
mod trace;

pub use cluster::{Cluster, SimConfig};
pub use fault::{Fault, ScheduleError};
pub use network::{Latency, MsgId, NetworkConfig};
pub use node::{Ctx, Node, NodeId};
pub use node_clock::{ClockConfig, MAX_DRIFT_PPM, NodeClock};
pub use trace::{DropReason, Trace, TraceEntry};
