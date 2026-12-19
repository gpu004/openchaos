//! Regression tests for what [`Cluster`] promises at its edges.

use openchaos_core::{
    Clock, ClockConfig, Cluster, Ctx, Fault, Node, NodeId, Seed, SimConfig, TraceEntry,
};

const MAX_STEPS: u64 = 10;

#[derive(Debug, Default)]
struct OneTimer {
    delay: u64,
    advanced: Option<u64>,
    armed_at: u64,
}

impl OneTimer {
    fn new(delay: u64) -> Self {
        Self {
            delay,
            ..Self::default()
        }
    }
}

impl Node for OneTimer {
    type Msg = ();

    fn on_start(&mut self, ctx: &mut Ctx<'_, ()>) {
        self.armed_at = ctx.now().ticks();
        ctx.set_timer(self.delay, 0);
    }

    fn on_message(&mut self, _ctx: &mut Ctx<'_, ()>, _from: NodeId, _msg: ()) {}

    fn on_timer(&mut self, ctx: &mut Ctx<'_, ()>, _tag: u64) {
        self.advanced = Some(ctx.now().ticks() - self.armed_at);
    }

    fn on_restart(&mut self, _ctx: &mut Ctx<'_, ()>) {}
}

#[derive(Debug)]
struct SendsTo(NodeId);

impl Node for SendsTo {
    type Msg = ();

    fn on_start(&mut self, ctx: &mut Ctx<'_, ()>) {
        ctx.send(self.0, ());
    }

    fn on_message(&mut self, _ctx: &mut Ctx<'_, ()>, _from: NodeId, _msg: ()) {}

    fn on_timer(&mut self, _ctx: &mut Ctx<'_, ()>, _tag: u64) {}
}

fn one_node(seed: u64, clock: ClockConfig, delay: u64) -> Cluster<OneTimer> {
    let config = SimConfig {
        clock,
        ..SimConfig::default()
    };
    Cluster::new(Seed::new(seed), config, vec![OneTimer::new(delay)])
}

#[test]
fn largest_max_skew_draws_fast_and_slow_clocks() {
    let config = SimConfig {
        clock: ClockConfig {
            max_skew: u64::MAX,
            max_drift_ppm: 0,
        },
        ..SimConfig::default()
    };
    let nodes = (0..1000).map(|_| OneTimer::new(0)).collect();
    let cluster = Cluster::new(Seed::new(1), config, nodes);
    let ahead = cluster
        .ids()
        .filter(|&id| cluster.local_clock(id) > Clock::new(0))
        .count();
    assert!((400..600).contains(&ahead), "{ahead} of 1000 run ahead");
}

#[test]
fn timer_a_slow_clock_cannot_reach_never_fires() {
    let clock = ClockConfig {
        max_skew: 0,
        max_drift_ppm: 999_999,
    };
    let delay = 1 << 60;
    let mut never = 0;
    for seed in 0..200 {
        let mut cluster = one_node(seed, clock, delay);
        assert!(cluster.run(MAX_STEPS).drained);
        if let Some(advanced) = cluster.node(NodeId::new(0)).advanced {
            assert!(advanced >= delay, "seed {seed}: fired after {advanced}");
        } else {
            assert_eq!(cluster.now(), Clock::new(0));
            never += 1;
        }
    }
    assert!(never > 0);
}

#[test]
fn timer_due_after_the_last_local_tick_never_fires() {
    let clock = ClockConfig {
        max_skew: 1_000,
        max_drift_ppm: 0,
    };
    let mut ahead = 0;
    for seed in 0..20 {
        let mut cluster = one_node(seed, clock, u64::MAX);
        if cluster.local_clock(NodeId::new(0)) > Clock::new(0) {
            assert!(cluster.run(MAX_STEPS).drained);
            assert_eq!(cluster.node(NodeId::new(0)).advanced, None, "seed {seed}");
            assert_eq!(cluster.now(), Clock::new(0));
            ahead += 1;
        }
    }
    assert!(ahead > 0);
}

#[test]
fn crash_discards_timers_without_spending_time_or_steps() {
    let a = NodeId::new(0);
    let nodes = vec![OneTimer::new(1_000_000), OneTimer::new(5)];
    let mut cluster = Cluster::new(Seed::new(1), SimConfig::default(), nodes);
    cluster
        .schedule_fault(Clock::new(1), Fault::Crash(a))
        .unwrap();
    cluster
        .schedule_fault(Clock::new(2), Fault::Restart(a))
        .unwrap();
    let summary = cluster.run(MAX_STEPS);
    assert!(summary.drained);
    assert_eq!((cluster.now(), summary.delivered), (Clock::new(5), 3));
    assert_eq!(cluster.node(a).advanced, None);
    assert_eq!(cluster.node(NodeId::new(1)).advanced, Some(5));
}

#[test]
fn faults_that_change_nothing_are_not_traced() {
    let a = NodeId::new(0);
    let mut cluster = one_node(1, ClockConfig::default(), 0);
    let crash = Fault::Crash(a);
    let restart = Fault::Restart(a);
    let schedule = [&restart, &Fault::Heal, &crash, &crash, &restart, &restart];
    for (at, &fault) in (1..).zip(&schedule) {
        cluster
            .schedule_fault(Clock::new(at), fault.clone())
            .unwrap();
    }
    assert!(cluster.run(MAX_STEPS).drained);
    let traced: Vec<&Fault> = cluster
        .trace()
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            TraceEntry::Fault { fault, .. } => Some(fault),
            _ => None,
        })
        .collect();
    assert_eq!(traced, [&crash, &restart]);
}

#[test]
fn unknown_nodes_are_rejected_when_scheduled() {
    let (known, unknown) = (NodeId::new(0), NodeId::new(1));
    let mut cluster = one_node(1, ClockConfig::default(), 0);
    let at = Clock::new(1);
    for fault in [
        Fault::Crash(unknown),
        Fault::Restart(unknown),
        Fault::Partition(vec![known, unknown]),
    ] {
        assert!(cluster.schedule_fault(at, fault).is_err());
    }
    assert!(cluster.inject(at, unknown, ()).is_err());
    let summary = cluster.run(MAX_STEPS);
    assert_eq!((summary.delivered, summary.drained), (1, true));
}

#[test]
#[should_panic(expected = "node 0 sent to unknown node 1")]
fn sending_to_an_unknown_node_panics_in_the_sender() {
    let nodes = vec![SendsTo(NodeId::new(1))];
    let mut cluster = Cluster::new(Seed::new(1), SimConfig::default(), nodes);
    while cluster.step() {}
}
