//! A key-value server that logs to disk, over real tokio tasks and TCP. The buggy version
//! acknowledges a write before `sync_all`.

use core::time::Duration;
use openchaos::turmoil::fs::shim::std::fs::{self, OpenOptions};
use openchaos::turmoil::net::{TcpListener, TcpStream};
use openchaos::{CALM, note};
use std::collections::BTreeSet;
use std::io::{self, Write};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::time::{sleep, timeout};

const LOG: &str = "/wal";

async fn serve(sync_first: bool) -> turmoil::Result {
    let listener = TcpListener::bind("0.0.0.0:80").await?;
    loop {
        let (stream, _) = listener.accept().await?;
        tokio::spawn(async move {
            drop(connection(stream, sync_first).await);
        });
    }
}

async fn connection(stream: TcpStream, sync_first: bool) -> io::Result<()> {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    while stream.read_line(&mut line).await? > 0 {
        if line == "dump\n" {
            let log = fs::read_to_string(LOG)
                .unwrap_or_default()
                .replace('\n', " ");
            stream.write_all(format!("{log}\n").as_bytes()).await?;
        } else {
            let mut log = OpenOptions::new().create(true).append(true).open(LOG)?;
            log.write_all(line.as_bytes())?;
            if sync_first {
                sync(&log)?;
                stream.write_all(b"ok\n").await?;
            } else {
                stream.write_all(b"ok\n").await?;
                sleep(Duration::from_millis(5)).await;
                sync(&log)?;
            }
        }
        line.clear();
    }
    Ok(())
}

fn sync(log: &fs::File) -> io::Result<()> {
    log.sync_all()?;
    fs::sync_dir("/")
}

async fn ask(request: &str) -> io::Result<String> {
    let exchange = async {
        let mut stream = BufReader::new(TcpStream::connect("db:80").await?);
        stream.write_all(format!("{request}\n").as_bytes()).await?;
        let mut reply = String::new();
        stream.read_line(&mut reply).await?;
        if reply.is_empty() {
            Err(io::ErrorKind::UnexpectedEof.into())
        } else {
            Ok(reply)
        }
    };
    timeout(Duration::from_millis(500), exchange).await?
}

async fn client() -> turmoil::Result {
    let mut acked = BTreeSet::new();
    let busy = async {
        let mut id = 0;
        loop {
            if ask(&id.to_string()).await.is_ok() {
                note(format_args!("write {id} acknowledged"));
                acked.insert(id.to_string());
            }
            id += 1;
            sleep(Duration::from_millis(50)).await;
        }
    };
    drop(timeout(CALM, busy).await);
    let kept = ask("dump").await?;
    let kept: BTreeSet<String> = kept.split_whitespace().map(str::to_owned).collect();
    match acked.difference(&kept).next() {
        Some(id) => Err(format!("write {id} was acknowledged and then lost").into()),
        None => Ok(()),
    }
}

fn check(sync_first: bool) {
    openchaos::check(100, &["db"], |sim| {
        sim.host("db", move || serve(sync_first));
        sim.client("client", client());
    });
}

#[test]
fn synced_writes_survive() {
    check(true);
}

#[test]
#[should_panic(expected = "was acknowledged and then lost")]
fn unsynced_writes_are_lost() {
    check(false);
}
