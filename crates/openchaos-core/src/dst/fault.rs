//! Faults a test can inject into a [`crate::Cluster`] at a chosen time.

use super::node::NodeId;
use crate::sim::InPast;
use core::fmt;

/// A scheduled fault. Crashing a down node, restarting an up node, or healing a whole
/// network does nothing and leaves no [`crate::TraceEntry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// Cuts the listed nodes off from all other nodes, replacing any active partition.
    /// `Partition(vec![n])` isolates `n`; listing half the nodes splits the cluster in two.
    Partition(Vec<NodeId>),
    /// Removes the active partition.
    Heal,
    /// Stops the node and calls [`crate::Node::on_crash`].
    Crash(NodeId),
    /// Brings a crashed node back and calls [`crate::Node::on_restart`].
    Restart(NodeId),
}

impl Fault {
    /// Every node the fault names.
    pub(crate) fn nodes(&self) -> &[NodeId] {
        match self {
            Self::Partition(nodes) => nodes,
            Self::Heal => &[],
            Self::Crash(node) | Self::Restart(node) => core::slice::from_ref(node),
        }
    }
}

/// Why a [`crate::Cluster`] refused to queue a fault or request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleError {
    /// The time is earlier than [`crate::Cluster::now`].
    InPast(InPast),
    /// The cluster has no node with this id.
    UnknownNode(NodeId),
}

impl From<InPast> for ScheduleError {
    fn from(error: InPast) -> Self {
        Self::InPast(error)
    }
}

impl fmt::Display for ScheduleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InPast(error) => write!(f, "{error}"),
            Self::UnknownNode(node) => write!(f, "the cluster has no node {}", node.get()),
        }
    }
}

impl core::error::Error for ScheduleError {}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Partition(nodes) => {
                f.write_str("partition")?;
                for node in nodes {
                    write!(f, " {}", node.get())?;
                }
                Ok(())
            }
            Self::Heal => f.write_str("heal"),
            Self::Crash(node) => write!(f, "crash {}", node.get()),
            Self::Restart(node) => write!(f, "restart {}", node.get()),
        }
    }
}
