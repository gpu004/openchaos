//! Drives a set of [`Node`]s over a [`SimWorld`] with network and clock faults.

use super::fault::{Fault, ScheduleError};
use super::network::{MsgId, Network, NetworkConfig};
use super::node::{Ctx, Effect, Node, NodeId};
use super::node_clock::{ClockConfig, NodeClock};
use super::trace::{DropReason, Trace, TraceEntry};
use crate::sim::{Clock, EventId, RunSummary, Seed, SimWorld};
use alloc::vec::Vec;

/// Every fault parameter of a run, in one value a property test can generate.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SimConfig {
    /// Latency, loss, duplication, and ordering.
    pub network: NetworkConfig,
    /// Per-node skew and drift bounds.
    pub clock: ClockConfig,
}

#[derive(Debug)]
enum Event<M> {
    Deliver {
        from: NodeId,
        to: NodeId,
        msg: MsgId,
        payload: M,
    },
    Timer {
        node: NodeId,
        tag: u64,
    },
    Request {
        to: NodeId,
        msg: MsgId,
        payload: M,
    },
    Fault(Fault),
}

#[derive(Debug)]
struct Slot<N> {
    node: N,
    clock: NodeClock,
    up: bool,
}

/// A deterministic cluster: same seed, config, nodes, and faults give the same [`Trace`].
#[derive(Debug)]
pub struct Cluster<N: Node> {
    world: SimWorld<Event<N::Msg>>,
    slots: Vec<Slot<N>>,
    network: Network,
    trace: Trace,
    next_msg: u64,
    pending_faults: usize,
}

impl<N: Node> Cluster<N> {
    /// Builds the cluster, draws each node's clock, then calls [`Node::on_start`] in id order.
    #[must_use]
    pub fn new(seed: Seed, config: SimConfig, nodes: Vec<N>) -> Self {
        let mut world = SimWorld::new(seed);
        let slots = nodes
            .into_iter()
            .map(|node| Slot {
                node,
                clock: NodeClock::draw(config.clock, world.rng()),
                up: true,
            })
            .collect();
        let mut cluster = Self {
            world,
            slots,
            network: Network::new(config.network),
            trace: Trace::default(),
            next_msg: 0,
            pending_faults: 0,
        };
        for id in cluster.ids() {
            cluster.invoke(id, N::on_start);
        }
        cluster
    }

    /// Queues `fault` to take effect at global time `at`.
    ///
    /// # Errors
    ///
    /// [`ScheduleError`] if `at` is earlier than [`Cluster::now`] or `fault` names an unknown node.
    pub fn schedule_fault(&mut self, at: Clock, fault: Fault) -> Result<EventId, ScheduleError> {
        self.check_known(fault.nodes())?;
        let id = self.world.schedule_at(at, Event::Fault(fault))?;
        self.pending_faults += 1;
        Ok(id)
    }

    /// Queues a client request: [`Node::on_request`] runs on `to` at global time `at`.
    /// Clients sit outside the network, so partitions and loss never touch requests,
    /// but a request to a down node is dropped.
    ///
    /// # Errors
    ///
    /// [`ScheduleError`] if `at` is earlier than [`Cluster::now`] or `to` is an unknown node.
    pub fn inject(
        &mut self,
        at: Clock,
        to: NodeId,
        payload: N::Msg,
    ) -> Result<EventId, ScheduleError> {
        self.check_known(&[to])?;
        let msg = MsgId::new(self.next_msg);
        let id = self
            .world
            .schedule_at(at, Event::Request { to, msg, payload })?;
        self.next_msg += 1;
        Ok(id)
    }

    /// Handles the next event. Returns false when nothing is pending.
    pub fn step(&mut self) -> bool {
        let Some(event) = self.world.step() else {
            return false;
        };
        let at = event.at;
        match event.payload {
            Event::Deliver {
                from,
                to,
                msg,
                payload,
            } => self.deliver(at, from, to, msg, payload),
            Event::Timer { node, tag } => self.fire(at, node, tag),
            Event::Request { to, msg, payload } => self.request(at, to, msg, payload),
            Event::Fault(fault) => self.apply(at, fault),
        }
        true
    }

    /// Steps until no events remain or `max_steps` events are handled.
    pub fn run(&mut self, max_steps: u64) -> RunSummary {
        let mut delivered = 0;
        while delivered < max_steps && self.step() {
            delivered += 1;
        }
        RunSummary {
            delivered,
            drained: self.world.pending() == 0,
        }
    }

    /// Global logical time.
    #[must_use]
    pub fn now(&self) -> Clock {
        self.world.clock()
    }

    /// Number of scheduled faults whose time hasn't come yet.
    #[must_use]
    pub fn pending_faults(&self) -> usize {
        self.pending_faults
    }

    /// `id`'s local clock reading at the current global time.
    #[must_use]
    pub fn local_clock(&self, id: NodeId) -> Clock {
        self.slots[id.index()].clock.local(self.now())
    }

    /// The state machine for `id`.
    #[must_use]
    pub fn node(&self, id: NodeId) -> &N {
        &self.slots[id.index()].node
    }

    /// False between a [`Fault::Crash`] and the matching [`Fault::Restart`].
    #[must_use]
    pub fn is_up(&self, id: NodeId) -> bool {
        self.slots[id.index()].up
    }

    /// Every node id, in order.
    pub fn ids(&self) -> impl Iterator<Item = NodeId> + use<N> {
        (0u32..).map(NodeId::new).take(self.slots.len())
    }

    /// Everything that happened so far.
    #[must_use]
    pub fn trace(&self) -> &Trace {
        &self.trace
    }

    fn check_known(&self, ids: &[NodeId]) -> Result<(), ScheduleError> {
        ids.iter()
            .find(|id| id.index() >= self.slots.len())
            .map_or(Ok(()), |&id| Err(ScheduleError::UnknownNode(id)))
    }

    fn deliver(&mut self, at: Clock, from: NodeId, to: NodeId, msg: MsgId, payload: N::Msg) {
        let reason = if !self.is_up(to) {
            Some(DropReason::NodeDown)
        } else if self.network.separates(from, to) {
            Some(DropReason::Partitioned)
        } else {
            None
        };
        if let Some(reason) = reason {
            self.trace.push(TraceEntry::Drop { at, msg, reason });
            return;
        }
        self.trace.push(TraceEntry::Deliver { at, from, to, msg });
        self.invoke(to, |node, ctx| node.on_message(ctx, from, payload));
    }

    fn request(&mut self, at: Clock, to: NodeId, msg: MsgId, payload: N::Msg) {
        if !self.is_up(to) {
            let reason = DropReason::NodeDown;
            self.trace.push(TraceEntry::Drop { at, msg, reason });
            return;
        }
        self.trace.push(TraceEntry::Request { at, to, msg });
        self.invoke(to, |node, ctx| node.on_request(ctx, payload));
    }

    fn fire(&mut self, at: Clock, node: NodeId, tag: u64) {
        self.trace.push(TraceEntry::Timer { at, node, tag });
        self.invoke(node, |n, ctx| n.on_timer(ctx, tag));
    }

    fn apply(&mut self, at: Clock, fault: Fault) {
        self.pending_faults -= 1;
        if !self.has_effect(&fault) {
            return;
        }
        self.trace.push(TraceEntry::Fault {
            at,
            fault: fault.clone(),
        });
        match fault {
            Fault::Partition(nodes) => self.network.partition(&nodes),
            Fault::Heal => self.network.heal(),
            Fault::Crash(id) => {
                let slot = &mut self.slots[id.index()];
                slot.up = false;
                slot.node.on_crash();
                self.world
                    .retain(|event| !matches!(event, Event::Timer { node, .. } if *node == id));
            }
            Fault::Restart(id) => {
                self.slots[id.index()].up = true;
                self.invoke(id, N::on_restart);
            }
        }
    }

    fn has_effect(&self, fault: &Fault) -> bool {
        match fault {
            Fault::Partition(_) => true,
            Fault::Heal => self.network.is_partitioned(),
            Fault::Crash(id) => self.is_up(*id),
            Fault::Restart(id) => !self.is_up(*id),
        }
    }

    fn invoke(&mut self, id: NodeId, handler: impl FnOnce(&mut N, &mut Ctx<'_, N::Msg>)) {
        let now = self.now();
        let nodes = u32::try_from(self.slots.len()).unwrap_or(u32::MAX);
        let slot = &mut self.slots[id.index()];
        let mut ctx = Ctx::new(id, slot.clock.local(now), nodes, self.world.rng());
        handler(&mut slot.node, &mut ctx);
        for effect in ctx.into_effects() {
            match effect {
                Effect::Send { to, msg } => self.send(id, to, msg),
                Effect::Timer { delay, tag } => self.set_timer(id, delay, tag),
            }
        }
    }

    fn send(&mut self, from: NodeId, to: NodeId, payload: N::Msg) {
        let at = self.now();
        let msg = MsgId::new(self.next_msg);
        self.next_msg += 1;
        self.trace.push(TraceEntry::Send { at, from, to, msg });
        match self.network.transit(from, to, at, self.world.rng()) {
            Err(reason) => self.trace.push(TraceEntry::Drop { at, msg, reason }),
            Ok((first, duplicate)) => {
                if let Some(again) = duplicate {
                    self.queue(
                        again,
                        Event::Deliver {
                            from,
                            to,
                            msg,
                            payload: payload.clone(),
                        },
                    );
                }
                self.queue(
                    first,
                    Event::Deliver {
                        from,
                        to,
                        msg,
                        payload,
                    },
                );
            }
        }
    }

    fn set_timer(&mut self, node: NodeId, delay: u64, tag: u64) {
        let now = self.now();
        if let Some(at) = self.slots[node.index()].clock.due(now, delay) {
            self.queue(at, Event::Timer { node, tag });
        }
    }

    fn queue(&mut self, at: Clock, event: Event<N::Msg>) {
        let delay = at.ticks().saturating_sub(self.now().ticks());
        self.world.schedule_in(delay, event);
    }
}
