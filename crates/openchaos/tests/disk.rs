//! Correct code must not fail because of the simulated disk. turmoil 0.7.2 fails all three.

use core::time::Duration;
use openchaos::turmoil::fs::shim::std::fs::{self, File};
use openchaos::{Fault, Kind, Plan, turmoil};
use std::io;
use tokio::time::sleep;

fn on_a_host(work: fn() -> io::Result<()>) {
    let plan = Plan {
        seed: 0,
        latency_ms: 1,
        faults: Vec::new(),
    };
    plan.check(&[], |sim| sim.client("client", async move { Ok(work()?) }));
}

#[test]
fn a_rotated_log_keeps_its_lines() {
    on_a_host(|| {
        fs::write("/log", b"old")?;
        fs::rename("/log", "/log.1")?;
        fs::write("/log", b"new")?;
        assert_eq!(fs::read_to_string("/log.1")?, "old");
        Ok(())
    });
}

#[test]
fn a_renamed_file_keeps_its_bytes() {
    on_a_host(|| {
        fs::write("/new", b"value")?;
        fs::rename("/new", "/file")?;
        fs::sync_dir("/")?;
        assert_eq!(fs::read_to_string("/file")?, "value");
        Ok(())
    });
}

#[test]
fn a_file_synced_after_its_rename_survives_a_crash() {
    let crash = Fault {
        at_ms: 10,
        for_ms: 1,
        kind: Kind::Crash(0),
    };
    let plan = Plan {
        seed: 0,
        latency_ms: 1,
        faults: vec![crash],
    };
    plan.check(&["db"], |sim| {
        sim.host("db", || async {
            if turmoil::sim_elapsed().is_some_and(|now| now.is_zero()) {
                fs::write("/new", b"value")?;
                fs::rename("/new", "/file")?;
                File::open("/file")?.sync_all()?;
                fs::sync_dir("/")?;
            }
            assert_eq!(fs::read_to_string("/file")?, "value");
            sleep(Duration::MAX).await;
            Ok(())
        });
        sim.client("client", async {
            sleep(Duration::from_millis(20)).await;
            Ok(())
        });
    });
}
