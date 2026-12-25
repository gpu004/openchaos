//! Hegel picks what the client writes and openchaos breaks the server. Both parts must shrink.

use core::time::Duration;
use hegel::TestCase;
use hegel::generators as gs;
use openchaos::CALM;
use openchaos::turmoil::fs::shim::std::fs::{self, OpenOptions};
use openchaos::turmoil::net::{TcpListener, TcpStream};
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

fn no_write_is_lost(tc: &TestCase, largest: u8) {
    let values: Vec<u8> = tc.draw(gs::vecs(gs::integers().max_value(largest)).max_size(10));
    openchaos_hegel::check(tc, &["db"], |sim| {
        sim.host("db", store);
        sim.client("client", client(values.clone()));
    });
}

#[hegel::test]
fn synced_writes_survive(tc: TestCase) {
    no_write_is_lost(&tc, FIRST_VALUE_NOT_SYNCED - 1);
}

#[hegel::test]
#[should_panic(expected = "100 was accepted and then lost")]
fn an_unsynced_write_is_lost(tc: TestCase) {
    no_write_is_lost(&tc, u8::MAX);
}
