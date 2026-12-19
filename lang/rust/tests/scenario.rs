//! What [`Scenario::check`] accepts, rejects and reports.

use hegel::generators as gs;
use hegel::TestCase;
use openchaos::{Clock, Cluster, Ctx, Fault, Node, NodeId, Scenario, Seed, Settled, SimConfig};
use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};

const NODES: u32 = 3;

/// Sets its next timer forever, like a leader that sends heartbeats.
#[derive(Debug)]
struct Heartbeat;

impl Node for Heartbeat {
    type Msg = u8;

    fn on_start(&mut self, ctx: &mut Ctx<'_, u8>) {
        ctx.set_timer(20, 0);
    }

    fn on_message(&mut self, _ctx: &mut Ctx<'_, u8>, _from: NodeId, _msg: u8) {}

    fn on_timer(&mut self, ctx: &mut Ctx<'_, u8>, _tag: u64) {
        ctx.set_timer(20, 0);
    }
}

/// Panics on requests of 10 and above, and at start unless `starts` is set.
#[derive(Debug)]
struct Fragile {
    starts: bool,
}

impl Node for Fragile {
    type Msg = u8;

    fn on_start(&mut self, _ctx: &mut Ctx<'_, u8>) {
        assert!(self.starts, "cannot start");
    }

    fn on_message(&mut self, _ctx: &mut Ctx<'_, u8>, _from: NodeId, _msg: u8) {}

    fn on_request(&mut self, _ctx: &mut Ctx<'_, u8>, msg: u8) {
        assert!(msg < 10, "request {msg} is too big");
    }

    fn on_timer(&mut self, _ctx: &mut Ctx<'_, u8>, _tag: u64) {}
}

fn crash_at_199(max_steps: u64) -> Scenario<u8> {
    Scenario {
        seed: Seed::new(0),
        config: SimConfig::default(),
        faults: vec![(Clock::new(199), Fault::Crash(NodeId::new(0)))],
        workload: Vec::new(),
        max_steps,
    }
}

fn heartbeats() -> Vec<Heartbeat> {
    (0..NODES).map(|_| Heartbeat).collect()
}

fn fragile() -> Vec<Fragile> {
    (0..NODES).map(|_| Fragile { starts: true }).collect()
}

/// The text `run` panics with, or an empty string if it returns.
fn panic_text(run: impl FnOnce()) -> String {
    let payload: Box<dyn Any + Send> = match catch_unwind(AssertUnwindSafe(run)) {
        Ok(()) => return String::new(),
        Err(payload) => payload,
    };
    payload
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default()
}

/// 27 timers fire before the crash, then come the crash, the heal and 3 restarts.
#[test]
fn check_fails_until_the_last_restart_has_run() {
    for max_steps in [0, 5, 27, 28, 29, 31] {
        let text = panic_text(|| {
            crash_at_199(max_steps).check(heartbeats(), |_: &Cluster<Heartbeat>, _| Ok(()));
        });
        assert!(text.contains("before the settle step"), "{text}");
        assert!(text.contains("max_steps: "), "{text}");
    }
    crash_at_199(32).check(heartbeats(), |cluster: &Cluster<Heartbeat>, settled| {
        assert!(cluster.ids().all(|id| cluster.is_up(id)));
        assert_eq!(settled, Settled::Running);
        Ok(())
    });
}

#[test]
fn check_tells_the_property_that_the_cluster_drained() {
    crash_at_199(32).check(fragile(), |_: &Cluster<Fragile>, settled| {
        assert_eq!(settled, Settled::Drained);
        Ok(())
    });
}

#[test]
fn check_reports_a_scenario_made_for_more_nodes() {
    let mut scenario = crash_at_199(100);
    scenario.faults = vec![(Clock::new(1), Fault::Crash(NodeId::new(3)))];
    let text = panic_text(|| scenario.check(fragile(), |_: &Cluster<Fragile>, _| Ok(())));
    assert!(text.contains("no node 3"), "{text}");
}

/// Hegel keys shrinking on the panic's source line, so the shrunk request is the smallest one
/// that the handler rejects.
#[hegel::test]
#[should_panic(expected = "request 10 is too big\nScenario { seed: Seed(0)")]
fn handler_panics_shrink_and_carry_the_scenario(tc: TestCase) {
    let scenario = Scenario::draw(&tc, NODES, gs::integers::<u8>(), 1_000);
    scenario.check(fragile(), |_: &Cluster<Fragile>, _| Ok(()));
}

#[test]
fn handler_and_property_panics_carry_the_trace() {
    let mut scenario = crash_at_199(100);
    let crash_only = "t=199 crash 0\n";
    let text = panic_text(|| {
        scenario.check(fragile(), |_: &Cluster<Fragile>, _| panic!("bad state"));
    });
    assert!(text.contains("bad state\nScenario {"), "{text}");
    assert!(text.contains(crash_only), "{text}");

    scenario.workload = vec![openchaos::Request {
        at: Clock::new(3),
        to: NodeId::new(1),
        op: 200,
    }];
    let text = panic_text(|| scenario.check(fragile(), |_: &Cluster<Fragile>, _| Ok(())));
    assert!(text.contains("request 200 is too big\nScenario {"), "{text}");
    assert!(text.contains("\ntrace hash 0x"), "{text}");
    assert!(text.ends_with("t=3 request ->1 #0\n"), "{text}");

    let nodes = vec![Fragile { starts: false }];
    let text = panic_text(|| scenario.check(nodes, |_: &Cluster<Fragile>, _| Ok(())));
    assert!(text.contains("cannot start\nScenario {"), "{text}");
}
