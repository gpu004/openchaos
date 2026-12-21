//! Three nodes of a real library, [openraft](https://github.com/databendlabs/openraft), over TCP
//! and a log on disk. Two bugs must be found, and the same cluster must pass without them:
//!
//! - [#2167](https://github.com/databendlabs/openraft/issues/2167), a real one in this release: a
//!   leader that crashes before its own flush resumes and reuses a log position for another write.
//! - A classic misuse: a leader answers reads from memory, so once cut off it answers stale.

mod node;

use core::time::Duration;
use node::{Consistency, NODES, Request, call, node};
use openchaos::{CALM, Fault, Kind, Plan, note};
use std::collections::BTreeSet;
use std::panic;
use tokio::time::{sleep, timeout};

const RUNS: u64 = 200;

async fn write_to_any_node(id: u64) -> Option<&'static str> {
    for node in NODES {
        if let Ok(Ok(())) =
            timeout(Duration::from_millis(500), call(node, &Request::Write(id))).await
        {
            note(format_args!("{node} accepts write {id}"));
            return Some(node);
        }
    }
    None
}

async fn find_stale_read(accepted: &BTreeSet<u64>, consistency: Consistency) -> Result<(), String> {
    for node in NODES {
        let request = Request::Read(consistency);
        let answer = timeout(
            Duration::from_millis(500),
            call::<BTreeSet<u64>>(node, &request),
        );
        if let Ok(Ok(writes)) = answer.await
            && let Some(id) = accepted.difference(&writes).next()
        {
            return Err(format!("stale read: {node} does not know write {id}"));
        }
    }
    Ok(())
}

async fn client(consistency: Option<Consistency>) -> turmoil::Result {
    let mut accepted = BTreeSet::new();
    let mut id = 0;
    let busy = async {
        loop {
            if let Some(consistency) = consistency
                && let Err(stale) = find_stale_read(&accepted, consistency).await
            {
                return stale;
            }
            if write_to_any_node(id).await.is_some() {
                accepted.insert(id);
            }
            id += 1;
            sleep(Duration::from_millis(20)).await;
        }
    };
    if let Ok(stale) = timeout(CALM, busy).await {
        return Err(stale.into());
    }
    id += 1;
    while write_to_any_node(id).await.is_none() {
        id += 1;
    }
    sleep(Duration::from_secs(2)).await;
    let mut histories = Vec::new();
    for node in NODES {
        histories.push((
            node,
            call::<Vec<u64>>(node, &Request::Read(Consistency::Local)).await?,
        ));
    }
    for pair in histories.windows(2) {
        let [(a, left), (b, right)] = pair else {
            continue;
        };
        if let Some(at) = left.iter().zip(right).position(|(x, y)| x != y) {
            let (x, y) = (left[at], right[at]);
            return Err(format!("{a} and {b} disagree: write {x} or write {y} at {at}").into());
        }
    }
    let longest = histories.iter().map(|(_, h)| h).max_by_key(|h| h.len());
    let kept: BTreeSet<u64> = longest.into_iter().flatten().copied().collect();
    match accepted.difference(&kept).next() {
        Some(id) => Err(format!("write {id} was accepted and then lost").into()),
        None => Ok(()),
    }
}

fn cluster(leader_restore: bool, reads: Option<Consistency>) -> impl Fn(&mut turmoil::Sim<'_>) {
    move |sim| {
        for (id, name) in (0..).zip(NODES) {
            sim.host(name, move || node(id, leader_restore));
        }
        sim.client("client", client(reads));
    }
}

#[test]
fn finds_openraft_issue_2167_and_shrinks_it_to_one_crash() {
    let search = || openchaos::check(RUNS, &NODES, cluster(true, None));
    let report = *panic::catch_unwind(search)
        .unwrap_err()
        .downcast::<String>()
        .unwrap();
    assert!(report.contains("disagree"), "{report}");
    assert_eq!(report.matches("Fault {").count(), 1, "{report}");
    assert!(report.contains("Kind::Crash(0)"), "{report}");
}

#[test]
#[should_panic(expected = "stale read")]
fn finds_stale_reads() {
    openchaos::check(RUNS, &NODES, cluster(false, Some(Consistency::Leader)));
}

#[test]
fn passes_without_either_bug() {
    openchaos::check(
        RUNS,
        &NODES,
        cluster(false, Some(Consistency::Linearizable)),
    );
}

fn cut_off_leader() -> Plan {
    let cut = Fault {
        at_ms: 1_000,
        for_ms: 2_000,
        kind: Kind::Cut(vec![0]),
    };
    Plan {
        seed: 0,
        latency_ms: 1,
        faults: vec![cut],
    }
}

#[test]
#[should_panic(expected = "stale read: n0")]
fn a_cut_off_leader_answers_stale() {
    cut_off_leader().check(&NODES, cluster(false, Some(Consistency::Leader)));
}

#[test]
fn a_cut_off_leader_refuses_a_linearizable_read() {
    cut_off_leader().check(&NODES, cluster(false, Some(Consistency::Linearizable)));
}
