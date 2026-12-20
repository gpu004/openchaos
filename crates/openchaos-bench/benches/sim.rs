//! Divan benchmarks of the simulator hot paths: the `SimWorld` event loop, a whole
//! `Scenario::replay` of a replicated cluster under network, clock and node faults, and
//! hashing and printing the resulting `Trace`. The `codspeed` workflow measures them on
//! every pull request; `cargo bench -p openchaos-bench --bench sim` runs them locally.

use divan::Bencher;
use openchaos::{Request, Scenario, Settled, Unsettled};
use openchaos_core::{
    Clock, ClockConfig, Cluster, Ctx, Fault, Latency, NetworkConfig, Node, NodeId, Seed, SimConfig,
    SimWorld, Trace,
};
use std::collections::{BTreeMap, BTreeSet};

const HEARTBEAT: u64 = 0;
const HEARTBEAT_EVERY: u64 = 10;
const HEARTBEATS: u64 = 40;
const REQUESTS: u64 = 60;
const MAX_STEPS: u64 = 1_000_000;

fn main() {
    divan::main();
}

#[derive(Debug, Clone)]
enum Msg {
    Write(u64),
    Ack,
    Heartbeat(usize),
    Sync,
}

impl From<u64> for Msg {
    fn from(value: u64) -> Self {
        Self::Write(value)
    }
}

#[derive(Debug, Default)]
struct Replica {
    values: BTreeSet<u64>,
    acks: u64,
    beats: u64,
}

impl Replica {
    fn peers(ctx: &Ctx<'_, Msg>) -> impl Iterator<Item = NodeId> + use<> {
        let me = ctx.id();
        (0..ctx.node_count())
            .map(NodeId::new)
            .filter(move |&peer| peer != me)
    }
}

impl Node for Replica {
    type Msg = Msg;

    fn on_start(&mut self, ctx: &mut Ctx<'_, Msg>) {
        ctx.set_timer(HEARTBEAT_EVERY, HEARTBEAT);
    }

    fn on_message(&mut self, ctx: &mut Ctx<'_, Msg>, from: NodeId, msg: Msg) {
        match msg {
            Msg::Write(value) => {
                self.values.insert(value);
                ctx.send(from, Msg::Ack);
            }
            Msg::Ack => self.acks += 1,
            Msg::Heartbeat(known) if known > self.values.len() => ctx.send(from, Msg::Sync),
            Msg::Heartbeat(_) => {}
            Msg::Sync => {
                for &value in &self.values {
                    ctx.send(from, Msg::Write(value));
                }
            }
        }
    }

    fn on_request(&mut self, ctx: &mut Ctx<'_, Msg>, msg: Msg) {
        if let Msg::Write(value) = msg {
            self.values.insert(value);
            for peer in Self::peers(ctx) {
                ctx.send(peer, Msg::Write(value));
            }
        }
    }

    fn on_timer(&mut self, ctx: &mut Ctx<'_, Msg>, _tag: u64) {
        self.beats += 1;
        let known = self.values.len();
        for peer in Self::peers(ctx) {
            ctx.send(peer, Msg::Heartbeat(known));
        }
        if self.beats < HEARTBEATS {
            ctx.set_timer(HEARTBEAT_EVERY, HEARTBEAT);
        }
    }

    fn on_crash(&mut self) {
        self.acks = 0;
    }
}

fn faulty_network() -> NetworkConfig {
    NetworkConfig {
        latency: Latency { min: 1, max: 20 },
        links: BTreeMap::from([(
            (NodeId::new(0), NodeId::new(1)),
            Latency { min: 30, max: 60 },
        )]),
        drop_per_million: 20_000,
        duplicate_per_million: 20_000,
        reorder: true,
    }
}

fn fifo_network() -> NetworkConfig {
    NetworkConfig {
        latency: Latency { min: 1, max: 20 },
        ..NetworkConfig::default()
    }
}

fn scenario(nodes: u32, network: NetworkConfig) -> Scenario<u64> {
    let last = NodeId::new(nodes - 1);
    let half = (0..nodes / 2).map(NodeId::new).collect();
    let faults = vec![
        (Clock::new(60), Fault::Partition(vec![NodeId::new(0)])),
        (Clock::new(120), Fault::Heal),
        (Clock::new(150), Fault::Crash(NodeId::new(1))),
        (Clock::new(220), Fault::Restart(NodeId::new(1))),
        (Clock::new(260), Fault::Partition(half)),
        (Clock::new(330), Fault::Heal),
        (Clock::new(360), Fault::Crash(last)),
        (Clock::new(420), Fault::Restart(last)),
    ];
    let workload = (0..REQUESTS)
        .map(|op| Request {
            at: Clock::new(op * 5),
            to: NodeId::new(u32::try_from(op % u64::from(nodes)).unwrap_or(0)),
            op,
        })
        .collect();
    Scenario {
        seed: Seed::new(7),
        config: SimConfig {
            network,
            clock: ClockConfig {
                max_skew: 50,
                max_drift_ppm: 100_000,
            },
        },
        faults,
        workload,
        max_steps: MAX_STEPS,
    }
}

fn replicas(nodes: u32) -> Vec<Replica> {
    (0..nodes).map(|_| Replica::default()).collect()
}

fn run_scenario(
    scenario: &Scenario<u64>,
    nodes: u32,
) -> (Cluster<Replica>, Result<Settled, Unsettled>) {
    scenario.replay(replicas(nodes))
}

mod sim_world {
    use super::{Seed, SimWorld};

    #[divan::bench(args = [1_000, 10_000])]
    fn run_events(initial: u64) -> u64 {
        let mut world = SimWorld::new(Seed::new(42));
        for i in 0..initial {
            world.schedule_in(i % 97, i);
        }
        world
            .run(u64::MAX, &mut |w: &mut SimWorld<u64>, n: u64| {
                if n.is_multiple_of(4) {
                    let delay = 1 + w.rng().gen_range(8);
                    w.schedule_in(delay, n + 1);
                }
            })
            .delivered
    }
}

mod replay {
    use super::{Bencher, faulty_network, fifo_network, run_scenario, scenario};

    #[divan::bench(args = [3, 5, 9])]
    fn faulty(bencher: Bencher<'_, '_>, nodes: u32) {
        let scenario = scenario(nodes, faulty_network());
        bencher.bench_local(|| run_scenario(&scenario, nodes));
    }

    #[divan::bench(args = [5])]
    fn fifo(bencher: Bencher<'_, '_>, nodes: u32) {
        let scenario = scenario(nodes, fifo_network());
        bencher.bench_local(|| run_scenario(&scenario, nodes));
    }
}

mod trace {
    use super::{Bencher, Trace, faulty_network, run_scenario, scenario};

    fn five_node_trace() -> Trace {
        let (cluster, _) = run_scenario(&scenario(5, faulty_network()), 5);
        cluster.trace().clone()
    }

    #[divan::bench]
    fn hash(bencher: Bencher<'_, '_>) {
        let trace = five_node_trace();
        bencher.bench_local(|| trace.hash());
    }

    #[divan::bench]
    fn display(bencher: Bencher<'_, '_>) {
        let trace = five_node_trace();
        bencher.bench_local(|| trace.to_string());
    }
}
