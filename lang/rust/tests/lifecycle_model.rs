//! A small model of nodes, timers and in-flight messages, checked against what [`Cluster`]
//! traced and what its nodes saw.

use hegel::generators as gs;
use hegel::TestCase;
use openchaos::{
    draw_faults, draw_seed, draw_sim_config, draw_workload, Clock, Cluster, Ctx, DropReason, Fault,
    Latency, MsgId, Node, NodeId, Scenario, Seed, Settled, SimConfig, TraceEntry,
};
use std::collections::{BTreeMap, BTreeSet};

const NODES: u32 = 3;
const MAX_STEPS: u64 = 100_000;
const MAX_TIMERS: u64 = 12;

/// Every tag is unique, so a fired timer names the boot that armed it.
#[derive(Debug, Default)]
struct Recorder {
    crashes: u64,
    restarts: u64,
    next_tag: u64,
    armed: BTreeMap<u64, (u64, Clock)>,
    violations: Vec<String>,
}

impl Recorder {
    fn arm(&mut self, ctx: &mut Ctx<'_, u8>) {
        if self.next_tag < MAX_TIMERS {
            let delay = ctx.rng().gen_range(60);
            let target = ctx.now().after(delay);
            self.armed.insert(self.next_tag, (self.crashes, target));
            ctx.set_timer(delay, self.next_tag);
            self.next_tag += 1;
        }
    }

    fn gossip(ctx: &mut Ctx<'_, u8>, hops: u8) {
        let count = u64::from(ctx.node_count());
        let to = ctx.rng().gen_range(count);
        ctx.send(NodeId::new(u32::try_from(to).unwrap_or(0)), hops);
    }
}

impl Node for Recorder {
    type Msg = u8;

    fn on_start(&mut self, ctx: &mut Ctx<'_, u8>) {
        for _ in 0..3 {
            Self::gossip(ctx, 2);
            self.arm(ctx);
        }
    }

    fn on_message(&mut self, ctx: &mut Ctx<'_, u8>, _from: NodeId, hops: u8) {
        if let Some(hops) = hops.checked_sub(1) {
            Self::gossip(ctx, hops);
        }
    }

    fn on_request(&mut self, ctx: &mut Ctx<'_, u8>, hops: u8) {
        Self::gossip(ctx, hops % 4);
        self.arm(ctx);
    }

    fn on_timer(&mut self, ctx: &mut Ctx<'_, u8>, tag: u64) {
        match self.armed.remove(&tag) {
            None => self.violations.push(format!("timer {tag} fired twice")),
            Some((boot, _)) if boot != self.crashes => {
                self.violations.push(format!("timer {tag} outlived a crash"));
            }
            Some((_, target)) => {
                if ctx.now() < target || ctx.now() > target.after(1) {
                    self.violations.push(format!(
                        "timer {tag} due at {target} fired at {}",
                        ctx.now()
                    ));
                }
            }
        }
        Self::gossip(ctx, 1);
        self.arm(ctx);
    }

    fn on_crash(&mut self) {
        self.crashes += 1;
    }

    fn on_restart(&mut self, ctx: &mut Ctx<'_, u8>) {
        self.restarts += 1;
        self.on_start(ctx);
    }
}

#[derive(Debug)]
struct Sent {
    at: Clock,
    link: (NodeId, NodeId),
    cut: bool,
    lost: bool,
    arrivals: u32,
}

fn latency_of(config: &SimConfig, link: (NodeId, NodeId)) -> Latency {
    let default = config.network.latency;
    config.network.links.get(&link).copied().unwrap_or(default)
}

fn arrive(sent: &mut Sent, at: Clock, config: &SimConfig, why: &str) {
    sent.arrivals += 1;
    assert!(!sent.cut && !sent.lost, "{why}: arrived after a drop at send");
    let took = at.ticks() - sent.at.ticks();
    let latency = latency_of(config, sent.link);
    assert!(took >= latency.min, "{why}: faster than min latency");
    if config.network.reorder {
        assert!(took <= latency.max, "{why}: slower than max latency");
    }
}

/// Walks the trace of a drained run. A broken rule panics, and `Err` is a message nobody sent.
fn check_against_model(cluster: &Cluster<Recorder>, config: &SimConfig) -> Result<(), String> {
    let mut up: BTreeMap<NodeId, bool> = cluster.ids().map(|id| (id, true)).collect();
    let mut callbacks: BTreeMap<NodeId, (u64, u64)> = BTreeMap::new();
    let mut side: Option<BTreeSet<NodeId>> = None;
    let mut sent = BTreeMap::new();
    let mut newest = BTreeMap::new();
    let cut = |side: &Option<BTreeSet<NodeId>>, a: &NodeId, b: &NodeId| {
        side.as_ref().is_some_and(|s| s.contains(a) != s.contains(b))
    };
    for entry in cluster.trace().entries() {
        let why = entry.to_string();
        match entry {
            TraceEntry::Send { at, from, to, msg } => {
                assert!(up[from], "{why}: sent by a down node");
                let record = Sent {
                    at: *at,
                    link: (*from, *to),
                    cut: cut(&side, from, to),
                    lost: false,
                    arrivals: 0,
                };
                assert!(sent.insert(*msg, record).is_none(), "{why}: id reused");
            }
            TraceEntry::Deliver { at, from, to, msg } => {
                assert!(up[to], "{why}: receiver is down");
                assert!(!cut(&side, from, to), "{why}: partitioned");
                let s = sent.get_mut(msg).ok_or(why.as_str())?;
                assert_eq!(s.link, (*from, *to), "{why}");
                arrive(s, *at, config, &why);
                if !config.network.reorder {
                    let last = newest.insert(s.link, *msg);
                    assert!(last.is_none_or(|l| l <= *msg), "{why}: out of order");
                }
            }
            TraceEntry::Drop { at, msg, reason } => match (sent.get_mut(msg), reason) {
                (None, reason) => assert_eq!(*reason, DropReason::NodeDown, "{why}"),
                (Some(s), DropReason::Lost) => {
                    assert!(*at == s.at && s.arrivals == 0, "{why}");
                    s.lost = true;
                }
                (Some(s), DropReason::Partitioned) if s.cut => assert_eq!(*at, s.at, "{why}"),
                (Some(s), DropReason::Partitioned) => {
                    assert!(cut(&side, &s.link.0, &s.link.1), "{why}: link is whole");
                    arrive(s, *at, config, &why);
                }
                (Some(s), DropReason::NodeDown) => {
                    assert!(!up[&s.link.1], "{why}: receiver is up");
                    arrive(s, *at, config, &why);
                }
            },
            TraceEntry::Request { to, .. } => assert!(up[to], "{why}: receiver is down"),
            TraceEntry::Timer { node, .. } => assert!(up[node], "{why}: node is down"),
            TraceEntry::Fault { fault, .. } => match fault {
                Fault::Partition(nodes) => side = Some(nodes.iter().copied().collect()),
                Fault::Heal => side = None,
                Fault::Crash(id) => {
                    up.insert(*id, false);
                    callbacks.entry(*id).or_default().0 += 1;
                }
                Fault::Restart(id) => {
                    up.insert(*id, true);
                    callbacks.entry(*id).or_default().1 += 1;
                }
            },
        }
    }
    check_arrivals(&sent, config);
    check_nodes(cluster, &up, &callbacks);
    Ok(())
}

fn check_arrivals(sent: &BTreeMap<MsgId, Sent>, config: &SimConfig) {
    let duplicates = config.network.duplicate_per_million;
    for (msg, s) in sent {
        if !s.cut && !s.lost {
            let allowed = match duplicates {
                0 => 1..=1,
                1_000_000 => 2..=2,
                _ => 1..=2,
            };
            assert!(allowed.contains(&s.arrivals), "{msg:?}: {s:?}");
        }
        if config.network.drop_per_million == 1_000_000 {
            assert!(s.cut || s.lost, "{msg:?} survived total loss");
        }
    }
}

fn check_nodes(
    cluster: &Cluster<Recorder>,
    up: &BTreeMap<NodeId, bool>,
    callbacks: &BTreeMap<NodeId, (u64, u64)>,
) {
    for id in cluster.ids() {
        let node = cluster.node(id);
        assert!(node.violations.is_empty(), "{id:?}: {:?}", node.violations);
        let seen = callbacks.get(&id).copied().unwrap_or_default();
        assert_eq!((node.crashes, node.restarts), seen, "{id:?} callbacks");
        assert_eq!(cluster.is_up(id), up[&id]);
        let mut unfired = node.armed.values();
        assert!(
            unfired.all(|(boot, _)| *boot != node.crashes),
            "{id:?}: a timer never fired"
        );
    }
}

/// Reads [`openchaos::Trace::encode`] back into the `Display` lines, which carry every field.
fn decode(bytes: &[u8]) -> Option<String> {
    let mut words = bytes.chunks_exact(8).map(|chunk| {
        let shift_in = |word: u64, &byte: &u8| (word << 8) | u64::from(byte);
        chunk.iter().rev().fold(0, shift_in)
    });
    let mut out = String::new();
    while let Some(tag) = words.next() {
        let mut next = || words.next();
        let at = next()?;
        let line = match tag {
            0 => format!("t={at} send {}->{} #{}", next()?, next()?, next()?),
            1 => format!("t={at} deliver {}->{} #{}", next()?, next()?, next()?),
            2 => {
                let msg = next()?;
                let reason = match next()? {
                    0 => "lost",
                    1 => "partitioned",
                    2 => "node-down",
                    _ => return None,
                };
                format!("t={at} drop #{msg} {reason}")
            }
            3 => format!("t={at} timer {} tag={}", next()?, next()?),
            4 => match next()? {
                0 => {
                    let mut line = format!("t={at} partition");
                    for _ in 0..next()? {
                        line.push(' ');
                        line.push_str(&next()?.to_string());
                    }
                    line
                }
                1 => format!("t={at} heal"),
                2 => format!("t={at} crash {}", next()?),
                3 => format!("t={at} restart {}", next()?),
                _ => return None,
            },
            5 => format!("t={at} request ->{} #{}", next()?, next()?),
            _ => return None,
        };
        out.push_str(&line);
        out.push('\n');
    }
    Some(out)
}

/// The scheduled faults plus the final heal and restarts, in time order, without those that
/// change nothing.
fn effective_faults(scenario: &Scenario<u8>) -> Vec<(Clock, Fault)> {
    let restarts = (0..NODES).map(|id| Fault::Restart(NodeId::new(id)));
    let settle = core::iter::once(Fault::Heal).chain(restarts);
    let mut schedule = scenario.faults.clone();
    schedule.extend(settle.map(|fault| (scenario.end(), fault)));
    schedule.sort_by_key(|(at, _)| *at);
    let mut down = BTreeSet::new();
    let mut partitioned = false;
    schedule.retain(|(_, fault)| match fault {
        Fault::Partition(_) => {
            partitioned = true;
            true
        }
        Fault::Heal => core::mem::take(&mut partitioned),
        Fault::Crash(id) => down.insert(*id),
        Fault::Restart(id) => down.remove(id),
    });
    schedule
}

fn draw_scenario(tc: &TestCase) -> Scenario<u8> {
    let mut config = draw_sim_config(tc, NODES);
    let extreme = gs::integers::<u8>().min_value(0).max_value(3);
    match tc.draw(extreme) {
        0 => config.network.drop_per_million = 0,
        1 => config.network.drop_per_million = 1_000_000,
        2 => config.network.duplicate_per_million = 1_000_000,
        _ => {}
    }
    Scenario {
        seed: draw_seed(tc),
        config,
        faults: draw_faults(tc, NODES),
        workload: draw_workload(tc, NODES, gs::integers::<u8>()),
        max_steps: MAX_STEPS,
    }
}

fn recorders() -> Vec<Recorder> {
    (0..NODES).map(|_| Recorder::default()).collect()
}

#[hegel::test(test_cases = 1000)]
fn trace_and_callbacks_match_the_lifecycle_model(tc: TestCase) {
    let scenario = draw_scenario(&tc);
    let (cluster, settled) = scenario.replay(recorders());
    assert_eq!(settled, Ok(Settled::Drained));
    check_against_model(&cluster, &scenario.config).unwrap();
    let trace = cluster.trace();
    assert_eq!(decode(&trace.encode()), Some(trace.to_string()));
    let traced: Vec<(Clock, Fault)> = trace
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            TraceEntry::Fault { at, fault } => Some((*at, fault.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(traced, effective_faults(&scenario));
}

/// The model also accepts a network that never misbehaves, so this checks that it does.
#[test]
fn configured_faults_actually_happen() {
    let mut config = SimConfig::default();
    config.network.latency = Latency { min: 0, max: 9 };
    config.network.reorder = true;
    config.network.duplicate_per_million = 500_000;
    config.network.drop_per_million = 500_000;
    config.clock.max_skew = 100;
    let mut newest = BTreeMap::new();
    let mut inversions = 0;
    let nodes = (0..40).map(|_| Recorder::default()).collect();
    let mut cluster = Cluster::new(Seed::new(1), config, nodes);
    let readings: Vec<u64> = cluster.ids().map(|id| cluster.local_clock(id).ticks()).collect();
    assert!(readings.contains(&0) && readings.iter().any(|r| *r > 50));
    assert!(cluster.run(MAX_STEPS).drained);
    let mut sent_at = BTreeMap::new();
    let mut delivered: BTreeMap<_, Vec<u64>> = BTreeMap::new();
    let mut lost = 0;
    for entry in cluster.trace().entries() {
        match entry {
            TraceEntry::Send { at, msg, .. } => {
                sent_at.insert(*msg, *at);
            }
            TraceEntry::Deliver { at, from, to, msg } => {
                let last = newest.entry((*from, *to)).or_insert(*msg);
                inversions += u32::from(*msg < *last);
                *last = (*last).max(*msg);
                let took = at.ticks() - sent_at[msg].ticks();
                delivered.entry(*msg).or_default().push(took);
            }
            TraceEntry::Drop { .. } => lost += 1,
            _ => {}
        }
    }
    let twice: Vec<&Vec<u64>> = delivered.values().filter(|d| d.len() == 2).collect();
    assert!(twice.len() * 4 > delivered.len() && twice.len() * 4 < delivered.len() * 3);
    let together = twice.iter().filter(|d| d[0] == d[1]).count();
    assert!(together * 2 < twice.len(), "duplicates share one latency");
    assert!(lost * 4 > sent_at.len() && lost * 4 < sent_at.len() * 3);
    let latencies: BTreeSet<u64> = delivered.into_values().flatten().collect();
    assert_eq!(latencies, (0..=9).collect());
    assert!(inversions > 0, "reorder: true never reordered a link");
}

#[test]
fn drift_makes_some_clocks_fast_and_some_slow() {
    let mut config = SimConfig::default();
    config.clock.max_drift_ppm = 500_000;
    let nodes = (0..40).map(|_| Recorder::default()).collect();
    let mut cluster = Cluster::new(Seed::new(1), config, nodes);
    assert!(cluster.run(MAX_STEPS).drained);
    let global = cluster.now();
    let reading = |id| cluster.local_clock(id);
    assert!(cluster.ids().any(|id| reading(id) > global.after(2)));
    assert!(cluster.ids().any(|id| reading(id).after(2) < global));
}
