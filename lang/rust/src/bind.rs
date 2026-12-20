use core::fmt::Debug;

use hegel::generators::{self as gs, PrintableGenerator};
use hegel::{Generator, TestCase};
use openchaos_core::{
    Clock, ClockConfig, Fault, Latency, MAX_DRIFT_PPM, NetworkConfig, NodeId, Seed, SimConfig,
    SimWorld,
};

use crate::scenario::Request;

const MAX_FAULTS: usize = 8;
const MAX_REQUESTS: usize = 16;
const MAX_TIME: u64 = 200;
const MAX_LINK_OVERRIDES: usize = 4;
const MAX_PARTITION_SIDE: usize = 4;

/// Draws a seed. A failing test case reports it as `let seed_N = Seed(..);`.
pub fn draw_seed(tc: &TestCase) -> Seed {
    tc.draw_named("seed", gs::integers::<u64>().map(Seed::new))
}

pub fn draw_world<T>(tc: &TestCase) -> SimWorld<T> {
    SimWorld::new(draw_seed(tc))
}

/// Draws every [`SimConfig`] field, with distinct link overrides between nodes `0..nodes`.
/// A failing test case reports it as `let config_N = SimConfig { .. };`.
pub fn draw_sim_config(tc: &TestCase, nodes: u32) -> SimConfig {
    tc.draw_named("config", sim_configs(nodes))
}

/// Draws up to 8 faults over nodes `0..nodes` at times `0..=200`.
/// A partition lists each node at most once.
/// Shrinks toward fewer faults, earlier times, lower node ids, and crashes.
/// A failing test case reports them as `let faults_N = [(Clock(..), Crash(..)), ..];`.
pub fn draw_faults(tc: &TestCase, nodes: u32) -> Vec<(Clock, Fault)> {
    if nodes == 0 {
        return Vec::new();
    }
    tc.draw_named("faults", gs::vecs(fault(nodes)).max_size(MAX_FAULTS))
}

/// Draws up to 16 client requests to nodes `0..nodes` at times `0..=200`, each op from `ops`.
/// Shrinks toward fewer requests, earlier times, and lower node ids.
/// A failing test case reports them as `let workload_N = [Request { .. }, ..];`.
pub fn draw_workload<T: Debug>(
    tc: &TestCase,
    nodes: u32,
    ops: impl PrintableGenerator<T>,
) -> Vec<Request<T>> {
    if nodes == 0 {
        return Vec::new();
    }
    tc.draw_named(
        "workload",
        gs::vecs(request(nodes, ops)).max_size(MAX_REQUESTS),
    )
}

#[hegel::composite]
fn sim_configs(tc: &TestCase, nodes: u32) -> SimConfig {
    let mut network = NetworkConfig {
        latency: draw_latency(tc),
        drop_per_million: draw_per_million(tc),
        duplicate_per_million: draw_per_million(tc),
        reorder: tc.draw(gs::booleans()),
        ..NetworkConfig::default()
    };
    if nodes > 0 {
        let links = tc.draw(
            gs::vecs(gs::tuples!(node(nodes), node(nodes)))
                .unique(true)
                .max_size(MAX_LINK_OVERRIDES),
        );
        for (from, to) in links {
            network.links.insert((from, to), draw_latency(tc));
        }
    }
    let clock = ClockConfig {
        max_skew: tc.draw(gs::integers::<u64>().min_value(0).max_value(1_000)),
        max_drift_ppm: tc.draw(gs::integers::<u32>().min_value(0).max_value(MAX_DRIFT_PPM)),
    };
    SimConfig { network, clock }
}

fn fault(nodes: u32) -> impl PrintableGenerator<(Clock, Fault)> {
    gs::tuples!(
        time(),
        gs::integers::<u8>().min_value(0).max_value(3),
        node(nodes),
        gs::vecs(node(nodes))
            .unique(true)
            .max_size(MAX_PARTITION_SIDE),
    )
    .map(|(at, kind, node, side)| {
        let fault = match kind {
            0 => Fault::Crash(node),
            1 => Fault::Restart(node),
            2 => Fault::Partition(side),
            _ => Fault::Heal,
        };
        (at, fault)
    })
}

fn request<T: Debug>(
    nodes: u32,
    ops: impl PrintableGenerator<T>,
) -> impl PrintableGenerator<Request<T>> {
    gs::tuples!(time(), node(nodes), ops).map(|(at, to, op)| Request { at, to, op })
}

fn time() -> impl PrintableGenerator<Clock> {
    gs::integers::<u64>()
        .min_value(0)
        .max_value(MAX_TIME)
        .map(Clock::new)
}

fn node(nodes: u32) -> impl PrintableGenerator<NodeId> {
    gs::integers::<u32>()
        .min_value(0)
        .max_value(nodes.saturating_sub(1))
        .map(NodeId::new)
}

fn draw_latency(tc: &TestCase) -> Latency {
    let min = tc.draw(gs::integers::<u64>().min_value(0).max_value(20));
    let max = tc.draw(gs::integers::<u64>().min_value(min).max_value(min + 50));
    Latency { min, max }
}

fn draw_per_million(tc: &TestCase) -> u32 {
    tc.draw(gs::integers::<u32>().min_value(0).max_value(500_000))
}
