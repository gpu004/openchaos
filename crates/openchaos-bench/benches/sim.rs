use core::time::Duration;
use openchaos::turmoil::Sim;
use openchaos::turmoil::fs::shim::std::fs::{self, OpenOptions};
use openchaos::turmoil::net::{TcpListener, TcpStream};
use openchaos::{CALM, Fault, Kind, Plan};
use std::io;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::time::{Instant, sleep, timeout};

const HOSTS: [&str; 5] = ["n0", "n1", "n2", "n3", "n4"];

fn main() {
    divan::main();
}

async fn serve() -> openchaos::turmoil::Result {
    let listener = TcpListener::bind("0.0.0.0:80").await?;
    loop {
        let (stream, _) = listener.accept().await?;
        tokio::spawn(store(stream));
    }
}

async fn store(stream: TcpStream) -> io::Result<()> {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    while stream.read_line(&mut line).await? > 0 {
        let mut log = OpenOptions::new().create(true).append(true).open("/log")?;
        io::Write::write_all(&mut log, line.as_bytes())?;
        log.sync_all()?;
        fs::sync_dir("/")?;
        stream.write_all(b"ok\n").await?;
        line.clear();
    }
    Ok(())
}

async fn write(host: &str) -> io::Result<()> {
    let exchange = async {
        let mut stream = BufReader::new(TcpStream::connect((host, 80)).await?);
        stream.write_all(b"value\n").await?;
        let mut reply = String::new();
        match stream.read_line(&mut reply).await? {
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            _ => Ok(()),
        }
    };
    timeout(Duration::from_millis(500), exchange).await?
}

async fn write_until_calm(hosts: &[&str]) {
    let busy = async {
        loop {
            for host in hosts {
                drop(write(host).await);
            }
            sleep(Duration::from_millis(50)).await;
        }
    };
    drop(timeout(CALM, busy).await);
}

async fn write_for_a_second(host: &str) -> openchaos::turmoil::Result {
    let end = Instant::now() + Duration::from_secs(1);
    while Instant::now() < end {
        write(host).await?;
        sleep(Duration::from_millis(250)).await;
    }
    Ok(())
}

fn store_cluster(sim: &mut Sim<'_>, hosts: &'static [&'static str]) {
    for host in hosts {
        sim.host(*host, serve);
    }
    sim.client("client", async move {
        write_until_calm(hosts).await;
        Ok(())
    });
}

mod run {
    use super::{CALM, Fault, HOSTS, Kind, Plan, serve, sleep, store_cluster};

    #[divan::bench]
    fn idle() {
        let plan = Plan {
            seed: 0,
            latency_ms: 1,
            faults: Vec::new(),
        };
        plan.check(&HOSTS[..3], |sim| {
            for host in &HOSTS[..3] {
                sim.host(*host, serve);
            }
            sim.client("client", async {
                sleep(CALM).await;
                Ok(())
            });
        });
    }

    #[divan::bench(args = [1, 3, 5])]
    fn faulty(hosts: usize) {
        let hosts = &HOSTS[..hosts];
        let plan = Plan {
            seed: 0,
            latency_ms: 10,
            faults: vec![
                Fault {
                    at_ms: 500,
                    for_ms: 1_000,
                    kind: Kind::Crash(0),
                },
                Fault {
                    at_ms: 2_000,
                    for_ms: 1_000,
                    kind: Kind::Cut(vec![0]),
                },
            ],
        };
        plan.check(hosts, |sim| store_cluster(sim, hosts));
    }
}

mod search {
    use super::{Fault, HOSTS, Kind, Plan, Sim, serve, store_cluster, write_for_a_second};

    #[divan::bench(args = [4])]
    fn passing(runs: u64) {
        let hosts = &HOSTS[..3];
        openchaos::check(runs, hosts, |sim| store_cluster(sim, hosts));
    }

    #[divan::bench]
    fn shrinking() -> Plan {
        let hosts = &HOSTS[..1];
        let build = |sim: &mut Sim<'_>| {
            sim.host(hosts[0], serve);
            sim.client("client", write_for_a_second(hosts[0]));
        };
        let crash = |at_ms, for_ms| Fault {
            at_ms,
            for_ms,
            kind: Kind::Crash(0),
        };
        let plan = Plan {
            seed: 0,
            latency_ms: 1,
            faults: vec![crash(100, 50), crash(400, 400)],
        };
        let smallest = plan.shrink(|plan| plan.fails(hosts, &build));
        assert_eq!(smallest.faults.len(), 1, "{smallest}");
        smallest
    }
}
