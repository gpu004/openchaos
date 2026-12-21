# openchaos-hegel

Use [openchaos](../../README.md) inside a [Hegel](https://hegel.dev/) test. Hegel picks the data
your clients send, and openchaos breaks the servers.

```toml
[dev-dependencies]
hegeltest = "0.54"
openchaos = { git = "https://github.com/gpu004/openchaos" }
openchaos-hegel = { git = "https://github.com/gpu004/openchaos" }
```

Set up tokio and turmoil as the openchaos README says. Then draw your data as in any Hegel test,
and call `openchaos_hegel::check` with the same hosts and closure as `openchaos::check`:

```rust
use hegel::TestCase;
use hegel::generators as gs;

#[hegel::test]
fn no_accepted_write_is_lost(tc: TestCase) {
    let writes: Vec<u8> = tc.draw(gs::vecs(gs::integers()).max_size(10));
    openchaos_hegel::check(&tc, &["db"], |sim| {
        sim.host("db", my_server);
        sim.client("client", send_and_read_back(writes.clone()));
    });
}

async fn my_server() -> openchaos::turmoil::Result {
    Ok(())
}

async fn send_and_read_back(_writes: Vec<u8>) -> openchaos::turmoil::Result {
    Ok(())
}
```

Each Hegel test case is one run. When one fails, openchaos shrinks the faults once. Hegel then
shrinks your data with those faults. [`tests/store.rs`](tests/store.rs) has a server that forgets to
sync writes of 100 and more. The report is one write and one crash:

```text
let draw_1 = [100];
100 was accepted and then lost

  2537ms  db crashes
  2538ms  db restarts
  6304ms  fails

Plan { seed: 0, latency_ms: 1, faults: vec![
    Fault { at_ms: 2537, for_ms: 1, kind: Kind::Crash(0) },
] }
```

With 10 different Hegel seeds it always ended at that one write and one crash, in 8 to 19 seconds.
