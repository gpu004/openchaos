//! Ephyra picks what the client writes and what breaks. Both parts must shrink.

use core::time::Duration;
use ephyra::{Config, Report, check, gens};
use openchaos::CALM;
use openchaos::turmoil::fs::shim::std::fs::{self, OpenOptions};
use openchaos::turmoil::net::{TcpListener, TcpStream};
use openchaos_ephyra::plans;
use std::io::{self, Write};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{Instant, sleep, sleep_until, timeout};

const FIRST_VALUE_NOT_SYNCED: u8 = 100;

async fn store() -> openchaos::turmoil::Result {
    let listener = TcpListener::bind("0.0.0.0:80").await?;
    loop {
        let (mut stream, _) = listener.accept().await?;
        let value = stream.read_u8().await?;
        let mut log = OpenOptions::new().create(true).append(true).open("/log")?;
        log.write_all(&[value])?;
        if value < FIRST_VALUE_NOT_SYNCED {
            log.sync_all()?;
            fs::sync_dir("/")?;
        }
        let kept = fs::read("/log")?;
        stream.write_u8(u8::try_from(kept.len())?).await?;
        stream.write_all(&kept).await?;
    }
}

async fn send(value: u8) -> io::Result<Vec<u8>> {
    let exchange = async {
        let mut stream = TcpStream::connect("db:80").await?;
        stream.write_u8(value).await?;
        let mut kept = vec![0; usize::from(stream.read_u8().await?)];
        stream.read_exact(&mut kept).await?;
        Ok(kept)
    };
    timeout(Duration::from_millis(500), exchange).await?
}

async fn client(values: Vec<u8>) -> openchaos::turmoil::Result {
    let mut accepted = Vec::new();
    for value in values {
        if send(value).await.is_ok() {
            accepted.push(value);
        }
        sleep(Duration::from_millis(300)).await;
    }
    sleep_until(Instant::now() + CALM).await;
    let kept = send(0).await?;
    match accepted.iter().find(|value| !kept.contains(value)) {
        Some(value) => Err(format!("{value} was accepted and then lost").into()),
        None => Ok(()),
    }
}

fn no_write_is_lost(largest: u8) -> Report {
    let values = gens::vec(gens::int(0..=largest));
    let mut config = Config::default().tests(100).seed(1).no_regressions();
    config.shrink.timeout_ms = None;
    check(&config, (plans(1), values), |(plan, values)| {
        plan.check(&["db"], |sim| {
            sim.host("db", store);
            sim.client("client", client(values.clone()));
        });
    })
}

#[test]
fn synced_writes_survive() {
    no_write_is_lost(FIRST_VALUE_NOT_SYNCED - 1).assert_passed();
}

#[test]
fn an_unsynced_write_is_lost() {
    let report = no_write_is_lost(u8::MAX).to_string();
    let smallest = report
        .lines()
        .find(|line| line.contains("counterexample:"))
        .unwrap_or_default();
    assert!(smallest.ends_with("}] }, [100])"), "{report}");
    assert_eq!(smallest.matches("Fault {").count(), 1, "{report}");
}
