//! The text form of [`Scenario`] reads back as written, and rejects everything else.

use hegel::TestCase;
use hegel::generators as gs;
use openchaos::{Clock, Fault, NodeId, Request, Scenario, Seed, SimConfig};

const NODES: u32 = 3;

fn rejection(text: &str) -> String {
    match text.parse::<Scenario<u8>>() {
        Ok(scenario) => format!("{text:?} was accepted and read as {scenario:?}"),
        Err(error) => error.to_string(),
    }
}

#[hegel::test]
fn drawn_scenarios_read_back_as_written(tc: TestCase) {
    let max_steps = tc.draw(gs::integers::<u64>());
    let scenario = Scenario::draw(&tc, NODES, gs::integers::<u8>(), max_steps);
    assert_eq!(scenario.to_string().parse(), Ok(scenario));
}

#[test]
fn comments_blank_lines_and_omitted_settings_are_accepted() {
    let text = "# why\n\n  seed 7  \r\nmax-steps 9\nat 4 partition\nat 2 request 1 200\n";
    let expected = Scenario {
        seed: Seed::new(7),
        config: SimConfig::default(),
        faults: vec![(Clock::new(4), Fault::Partition(Vec::new()))],
        workload: vec![Request {
            at: Clock::new(2),
            to: NodeId::new(1),
            op: 200,
        }],
        max_steps: 9,
    };
    assert_eq!(text.parse(), Ok(expected));
}

#[test]
fn malformed_lines_are_rejected_with_their_line_number() {
    for (line, why) in [
        ("seed", "cannot read ``"),
        ("seed -1", "cannot read `-1`"),
        ("seed 18446744073709551616", "cannot read"),
        ("latency 5", "cannot read ``"),
        ("latency 1 2 3", "cannot read `2 3`"),
        ("link 0 1 5", "cannot read ``"),
        ("link 0 x 5 6", "cannot read `x`"),
        ("reorder yes", "cannot read `yes`"),
        ("jitter 4", "unknown setting `jitter`"),
        ("at", "cannot read ``"),
        ("at 5", "unknown event ``"),
        ("at five heal", "cannot read `five`"),
        ("at 5 heal 1", "unknown event `heal 1`"),
        ("at 5 crash", "cannot read ``"),
        ("at 5 crash 0 1", "cannot read `0 1`"),
        ("at 5 partition 0 b", "cannot read `b`"),
        ("at 5 explode 0", "unknown event `explode 0`"),
        ("at 5 request 0", "cannot read ``"),
        ("at 5 request 0 256", "cannot read `256`"),
    ] {
        let error = rejection(&format!("# header\n{line}\n"));
        assert!(error.starts_with(&format!("line 2: {why}")), "{error}");
    }
}

#[test]
fn repeated_and_missing_settings_are_rejected() {
    assert_eq!(rejection("seed 1\nseed 1"), "line 2: second `seed`");
    let links = "link 0 1 2 3\nlink 0 1 4 5";
    assert_eq!(rejection(links), "line 2: second `link 0 1`");
    assert_eq!(rejection("max-steps 5"), "missing `seed`");
    assert_eq!(rejection("seed 5"), "missing `max-steps`");
}
