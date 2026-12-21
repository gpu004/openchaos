//! Benchmarks a simulated run of three idle hosts and of three hosts answering requests.

use core::time::Duration;
use openchaos::Plan;
use openchaos_bench::bench;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::sleep;
use turmoil::net::{TcpListener, TcpStream};

const HOSTS: [&str; 3] = ["n0", "n1", "n2"];
const PLAN: Plan = Plan {
    seed: 0,
    latency_ms: 1,
    faults: Vec::new(),
};

async fn echo() -> turmoil::Result {
    let listener = TcpListener::bind("0.0.0.0:80").await?;
    loop {
        let (mut stream, _) = listener.accept().await?;
        let byte = stream.read_u8().await?;
        stream.write_u8(byte).await?;
    }
}

async fn ask(rounds: u8) -> turmoil::Result {
    for round in 0..rounds {
        for host in HOSTS {
            let mut stream = TcpStream::connect((host, 80)).await?;
            stream.write_u8(round).await?;
            stream.read_u8().await?;
        }
    }
    Ok(())
}

fn main() {
    bench(c"run/idle_1s", || {
        PLAN.check(&HOSTS, |sim| {
            for host in HOSTS {
                sim.host(host, echo);
            }
            sim.client("client", async {
                sleep(Duration::from_secs(1)).await;
                Ok(())
            });
        });
    });
    bench(c"run/30_requests", || {
        PLAN.check(&HOSTS, |sim| {
            for host in HOSTS {
                sim.host(host, echo);
            }
            sim.client("client", ask(10));
        });
    });
}
