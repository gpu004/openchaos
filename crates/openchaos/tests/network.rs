//! What a cut and a mute do to the messages between two hosts.

use core::time::Duration;
use openchaos::turmoil::net::UdpSocket;
use openchaos::{Fault, Kind, Plan, note};
use std::{panic, thread};
use tokio::time::{sleep, timeout};

const HOSTS: [&str; 2] = ["a", "b"];

async fn send_and_listen(peer: &'static str) -> turmoil::Result {
    let socket = UdpSocket::bind("0.0.0.0:80").await?;
    let mut heard = [0; 1];
    loop {
        socket.send_to(b"x", (peer, 80)).await?;
        let mut count = 0;
        while let Ok(Ok(_)) =
            timeout(Duration::from_millis(400), socket.recv_from(&mut heard)).await
        {
            count += 1;
        }
        note(format_args!("{count} from {peer}"));
    }
}

fn run(kind: Kind) -> thread::Result<()> {
    let plan = Plan {
        seed: 0,
        latency_ms: 1,
        faults: vec![Fault {
            at_ms: 900,
            for_ms: 1_000,
            kind,
        }],
    };
    panic::catch_unwind(|| {
        plan.check(&HOSTS, |sim| {
            sim.host("a", || send_and_listen("b"));
            sim.host("b", || send_and_listen("a"));
            sim.client("client", async {
                sleep(Duration::from_secs(4)).await;
                Err("shows the timeline".into())
            });
        });
    })
}

#[test]
fn a_muted_host_still_hears_the_others() {
    let failure = run(Kind::Mute(vec![0])).unwrap_err();
    let report = failure.downcast::<String>().unwrap();
    assert!(report.contains("900ms  b stops hearing a\n"), "{report}");
    assert!(report.contains("1900ms  b hears a again\n"), "{report}");
    assert!(report.contains("0 from a\n"), "{report}");
    assert!(!report.contains("0 from b\n"), "{report}");
    assert!(report.contains("Kind::Mute(vec![0])"), "{report}");
}

#[test]
fn a_cut_works_both_ways() {
    let failure = run(Kind::Cut(vec![0])).unwrap_err();
    let report = failure.downcast::<String>().unwrap();
    assert!(report.contains("900ms  a and b lose contact\n"), "{report}");
    assert!(report.contains("1900ms  a and b reconnect\n"), "{report}");
    assert!(report.contains("0 from a\n"), "{report}");
    assert!(report.contains("0 from b\n"), "{report}");
}
