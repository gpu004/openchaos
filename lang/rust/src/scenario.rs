//! A whole simulated run as one value: Hegel draws it, shrinks it, and prints it on failure.

use core::any::Any;
use core::fmt::{self, Debug};
use core::panic::AssertUnwindSafe;
use std::panic::{catch_unwind, resume_unwind};

use hegel::generators::{BoxedPrintableGenerator, PrintableGenerator};
use hegel::{TestCase, currently_in_test_context};
use openchaos_core::{Clock, Cluster, Fault, Node, NodeId, ScheduleError, Seed, SimConfig, Trace};

use crate::bind::{draw_faults, draw_seed, draw_sim_config, draw_workload};

/// A client operation `op` sent to node `to` at global time `at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request<T> {
    /// Global time.
    pub at: Clock,
    /// Receiving node.
    pub to: NodeId,
    /// The operation, converted into the node's message type on injection.
    pub op: T,
}

/// What was left to do when a settled run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settled {
    /// No events remain, so nothing more can happen.
    Drained,
    /// The run hit `max_steps` with events still queued. Nodes that always have a timer set
    /// end this way. Replies and retries may be missing, so an "eventually" property can fail.
    Running,
}

/// Why a run ended before every settle fault had run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsettled {
    /// The run hit `max_steps` at `now`, before the settle step at `settle_at` finished.
    OutOfSteps {
        /// Global time of the last event.
        now: Clock,
        /// [`Scenario::end`].
        settle_at: Clock,
    },
    /// The cluster refused a fault or request, so no event ran.
    Rejected(ScheduleError),
}

impl From<ScheduleError> for Unsettled {
    fn from(error: ScheduleError) -> Self {
        Self::Rejected(error)
    }
}

impl fmt::Display for Unsettled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfSteps { now, settle_at } => write!(
                f,
                "max_steps ran out at {now}, before the settle step at {settle_at} finished"
            ),
            Self::Rejected(error) => write!(f, "scenario rejected: {error}"),
        }
    }
}

impl core::error::Error for Unsettled {}

/// Everything that determines a run. [`Scenario::replay`] of an equal value gives an equal trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scenario<T> {
    /// World seed.
    pub seed: Seed,
    /// Network and clock fault parameters.
    pub config: SimConfig,
    /// Faults at global times.
    pub faults: Vec<(Clock, Fault)>,
    /// Client requests.
    pub workload: Vec<Request<T>>,
    /// Upper bound on handled events.
    pub max_steps: u64,
}

impl<T: Debug + 'static> Scenario<T> {
    /// Draws a scenario for `nodes` nodes whose client operations come from `ops`.
    /// A failing test case reports it as one value, `let scenario_N = Scenario { .. };`.
    pub fn draw(
        tc: &TestCase,
        nodes: u32,
        ops: impl PrintableGenerator<T> + Send + Sync + 'static,
        max_steps: u64,
    ) -> Self {
        tc.draw_named(
            "scenario",
            scenarios(nodes, ops.boxed_printable(), max_steps),
        )
    }
}

#[hegel::composite]
fn scenarios<T: Debug + 'static>(
    tc: &TestCase,
    nodes: u32,
    ops: BoxedPrintableGenerator<'static, T>,
    max_steps: u64,
) -> Scenario<T> {
    Scenario {
        seed: draw_seed(tc),
        config: draw_sim_config(tc, nodes),
        faults: draw_faults(tc, nodes),
        workload: draw_workload(tc, nodes, ops),
        max_steps,
    }
}

impl<T: Clone> Scenario<T> {
    /// Global time after the last fault and request.
    #[must_use]
    pub fn end(&self) -> Clock {
        let faults = self.faults.iter().map(|(at, _)| *at);
        let requests = self.workload.iter().map(|r| r.at);
        faults.chain(requests).max().unwrap_or_default().after(1)
    }

    /// Runs the scenario on `nodes`. At [`Scenario::end`] it heals the network and restarts
    /// every node, then steps until no events remain or `max_steps` is reached.
    pub fn replay<N>(&self, nodes: Vec<N>) -> (Cluster<N>, Result<Settled, Unsettled>)
    where
        N: Node,
        N::Msg: From<T>,
    {
        let mut cluster = Cluster::new(self.seed, self.config.clone(), nodes);
        let settled = self.run(&mut cluster);
        (cluster, settled)
    }

    fn run<N>(&self, cluster: &mut Cluster<N>) -> Result<Settled, Unsettled>
    where
        N: Node,
        N::Msg: From<T>,
    {
        let end = self.end();
        for (at, fault) in &self.faults {
            cluster.schedule_fault(*at, fault.clone())?;
        }
        for request in &self.workload {
            cluster.inject(request.at, request.to, request.op.clone().into())?;
        }
        cluster.schedule_fault(end, Fault::Heal)?;
        for id in cluster.ids() {
            cluster.schedule_fault(end, Fault::Restart(id))?;
        }
        let drained = cluster.run(self.max_steps).drained;
        if cluster.pending_faults() > 0 {
            return Err(Unsettled::OutOfSteps {
                now: cluster.now(),
                settle_at: end,
            });
        }
        Ok(if drained {
            Settled::Drained
        } else {
            Settled::Running
        })
    }

    /// Replays the scenario and checks `property` on the final cluster. [`Settled`] tells it
    /// whether the run went quiet or was still busy when it hit `max_steps`.
    ///
    /// # Panics
    ///
    /// With the scenario as text it can be parsed from, trace hash, and trace when `property` returns an error, when it or a
    /// node handler panics, or when the run ended before every node was restarted, which leaves
    /// `property` uncalled. The trace is empty if [`Node::on_start`] panicked while the cluster
    /// was being built. A panic whose payload is not text, which is how Hegel ends a test case
    /// early, passes through unchanged.
    /// Hegel shrinks the scenario that reaches the panic.
    #[expect(
        clippy::panic,
        reason = "a panic is how a Hegel property reports failure"
    )]
    pub fn check<N>(
        &self,
        nodes: Vec<N>,
        property: impl FnOnce(&Cluster<N>, Settled) -> Result<(), String>,
    ) where
        N: Node,
        N::Msg: From<T>,
        T: fmt::Display,
    {
        let mut cluster = None;
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let cluster = cluster.insert(Cluster::new(self.seed, self.config.clone(), nodes));
            self.run(cluster).map(|settled| property(cluster, settled))
        }));
        let report = || {
            let unstarted = Trace::default();
            let trace = cluster.as_ref().map_or(&unstarted, Cluster::trace);
            format!("{self}trace hash {:#018x}\n{trace}", trace.hash())
        };
        match outcome {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(why))) => panic!("property failed: {why}\n{}", report()),
            Ok(Err(unsettled)) => panic!("{unsettled}\n{}", report()),
            Err(payload) => match panic_message(&*payload) {
                Some(message) => panic_again(format!("{message}\n{}", report())),
                None => resume_unwind(payload),
            },
        }
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> Option<String> {
    let text = payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned());
    text.or_else(|| payload.downcast_ref::<String>().cloned())
}

#[expect(clippy::panic, reason = "the caller already caught a panic")]
fn panic_again(text: String) -> ! {
    if currently_in_test_context() {
        resume_unwind(Box::new(text))
    }
    panic!("{text}")
}
