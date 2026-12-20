//! The saved traces in `tests/golden` still hold, and each way a run can end is told apart.

#[path = "../examples/sim/replicated_kv.rs"]
mod replicated_kv;
#[path = "../examples/sim/report.rs"]
mod report;

use report::{Model, Verdict, goldens, run};

const LOST_WRITE: &str = "seed 0\nmax-steps 100\nat 0 request 0 put 0 0\nat 1 crash 0\n";

#[test]
fn golden_traces_are_unchanged() {
    for golden in goldens().unwrap() {
        assert!(
            golden.unchanged(),
            "{} changed. `cargo run -p openchaos --example sim -- check` prints the diff.",
            golden.trace.display()
        );
    }
}

#[test]
fn verdicts_tell_pass_fail_and_unsettled_apart() {
    let verdict = |model, text: &str| run(model, text).unwrap().0;
    assert_eq!(verdict(Model::Kv, LOST_WRITE), Verdict::Pass);
    assert_eq!(verdict(Model::KvEarly, LOST_WRITE), Verdict::Fail);
    let short = LOST_WRITE.replace("max-steps 100", "max-steps 3");
    assert_eq!(verdict(Model::Kv, &short), Verdict::Unsettled);
}

#[test]
fn bad_scenarios_are_errors() {
    for (line, why) in [
        ("at 2 crash 7", "no node 7"),
        ("at 2 partition 0 3", "no node 3"),
        ("at 2 request 9 put 0 0", "no node 9"),
        ("link 0 5 1 1", "link 0 5: no such node"),
        ("at 2 request 0 put 1", "expected `put <key> <value>`"),
        ("at 2 request 0 put 1 256", "expected `put <key> <value>`"),
    ] {
        let error = run(Model::Kv, &format!("{LOST_WRITE}{line}\n")).unwrap_err();
        assert!(error.to_string().contains(why), "{error}");
    }
}
