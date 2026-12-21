# openchaos-ephyra

Use [openchaos](../../README.md) inside an [Ephyra](https://crates.io/crates/ephyra) property.
Ephyra picks the data your clients send, and openchaos breaks the servers.

```toml
[dev-dependencies]
ephyra = "0.0.1"
openchaos = { git = "https://github.com/gpu004/openchaos" }
openchaos-ephyra = { git = "https://github.com/gpu004/openchaos" }
```

Set up tokio and turmoil as the openchaos README says. `plans(hosts)` is an ordinary Ephyra
generator of fault plans, with openchaos's shrinker and a mutator for targeted search. Combine it
with your own generators and call `check` on the plan:

```rust
use ephyra::{Config, check, gens};
use openchaos_ephyra::plans;

#[test]
fn no_accepted_write_is_lost() {
    let writes = gens::vec(gens::int(0u8..));
    check(&Config::default().tests(100), (plans(1), writes), |(plan, writes)| {
        plan.check(&["db"], |sim| {
            sim.host("db", my_server);
            sim.client("client", send_and_read_back(writes.clone()));
        });
    })
    .assert_passed();
}

async fn my_server() -> openchaos::turmoil::Result {
    Ok(())
}

async fn send_and_read_back(_writes: Vec<u8>) -> openchaos::turmoil::Result {
    Ok(())
}
```

Ephyra shrinks both. [`tests/store.rs`](tests/store.rs) has a server that forgets to sync writes of
100 and more. Ephyra found it with the writes `[60, 245]` and five crashes, and shrank that in 288
tries to the write `[100]` and one crash of 1 ms.
