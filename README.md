# openchaos

[![CodSpeed](https://img.shields.io/endpoint?url=https://codspeed.io/badge.json)](https://app.codspeed.io/gpu004/openchaos?utm_source=badge)

Finds the shortest sequence of crashes and network cuts that breaks your tokio code.

You write one test that starts your servers and a client. openchaos runs it many times on a
simulated network and disk, with different faults each time. When a run fails, it removes faults
for as long as the run still fails.

For example, [`tests/openraft`](crates/openchaos/tests/openraft/main.rs) runs three nodes of
[openraft](https://github.com/databendlabs/openraft) 0.10.0-alpha.37. openchaos finds
[a real bug](https://github.com/databendlabs/openraft/issues/2167) in it and prints this:

```text
n0 and n1 disagree: write 80 or write 79 at 58

   ...
  2179ms  n0 accepts write 77
  2208ms  n0 accepts write 78
  2235ms  n0 crashes
  2236ms  n0 restarts
  2263ms  n0 accepts write 80
  2292ms  n0 accepts write 81
   ...
  8017ms  fails

Plan { seed: 13, latency_ms: 1, faults: vec![
    Fault { at_ms: 2235, for_ms: 1, kind: Kind::Crash(0) },
] }
```

The plan is Rust. To keep it as a test, import `openchaos::{Fault, Kind, Plan}`, paste it and call
`.check(&hosts, build)` on it, with the same hosts and the same closure as in the search.

## Use it

```toml
[dev-dependencies]
openchaos = { git = "https://github.com/gpu004/openchaos" }

[profile.dev]
opt-level = 1
```

Without `opt-level = 1`, 200 runs of a small service took 50 seconds instead of 4.

Tokio only allows a fixed task order behind a flag. Put it in `.cargo/config.toml`:

```toml
[build]
rustflags = ["--cfg", "tokio_unstable"]
```

Then write the test. [turmoil](https://docs.rs/turmoil) simulates the network and disk, and
`openchaos::turmoil` is the version to use:

```rust
use openchaos::CALM;
use std::time::Duration;
use tokio::time::{sleep, timeout};

#[test]
fn no_accepted_write_is_lost() {
    openchaos::check(200, &["n0", "n1", "n2"], |sim| {
        for name in ["n0", "n1", "n2"] {
            sim.host(name, move || my_server(name));
        }
        sim.client("client", async {
            let busy = async {
                loop {
                    // Send a request. Remember it if a server accepted it.
                    openchaos::note("this line shows up in the timeline of a failure");
                    sleep(Duration::from_millis(20)).await;
                }
            };
            let _ = timeout(CALM, busy).await;
            // Every fault is over. Return Err if a server lost an accepted request.
            Ok(())
        });
    });
}

async fn my_server(_name: &str) -> openchaos::turmoil::Result {
    Ok(())
}
```

Your servers need four things:

1. In tests, `openchaos::turmoil::net` instead of `tokio::net`, and
   `openchaos::turmoil::fs::shim::std::fs` instead of `std::fs`. Swap the import with
   `#[cfg(test)]`.
2. Tokio's tasks and timers. openchaos can't control real threads or `std::thread::sleep`.
3. A timeout on every request. During a cut, an open connection goes silent and a new one is refused.
   While a server is muted, a request can arrive although its answer never does.
4. A synced folder. A new file is lost in a crash until its folder is synced too, as on a real disk.
   In tests, call `openchaos::turmoil::fs::shim::std::fs::sync_dir`.

`rand`, `HashMap`, `std::time::Instant` and `SystemTime` need no change. openchaos answers the system
calls they use. Every run starts on 1 January 2026, and its clock moves in steps of 1 ms.

## What it does

- **Crash.** The server stops and later starts again. It loses its memory and every write it did
  not sync to disk.
- **Cut.** Some servers can't reach the others for a while. Clients still reach all of them.
- **Mute.** Some servers still receive messages from the others, but nothing they send arrives.
  Clients still reach all of them and get their answers.
- **Delay.** Messages take 1 to 100 ms, so messages on different connections can overtake each
  other.

A run has up to 6 faults and they are over after 6 simulated seconds. A failing run is repeated,
and openchaos tells you if it did not fail the same way twice.

It does not simulate clocks that disagree, duplicated messages, or disk errors. It runs on Linux and
macOS.

The first argument of `check` is the number of runs. Run 1 always has the same faults, and so does
run 2, so a test never passes or fails by luck. A passing test is not proof. In 40 searches with
different faults, 100 runs found the openraft bug 36 times and 186 runs found it every time. The
search used a median of 27 runs, and shrinking took 93 more.

## Use it with a property-testing library

openchaos picks the faults. To also vary what your clients send, let Hegel or Ephyra pick that:

- [`openchaos-hegel`](crates/openchaos-hegel/README.md): call `openchaos_hegel::check(&tc, ...)` in a
  Hegel test.
- [`openchaos-ephyra`](crates/openchaos-ephyra/README.md): add `plans(hosts)` to an Ephyra property.

For another library, use `Plan::random`, `Plan::fails`, `Plan::shrink` and `Plan::check`. The Hegel
plug-in is 15 lines on top of them.

## Bugs reported to other projects

I reported 130 bugs in 31 open-source projects between April and December 2026, from
[gpu004](https://github.com/gpu004), and 66 of them are fixed. I didn't find them with openchaos.
Many came from property tests written with [Hegel](https://hegel.dev).

These are some of them. [TROPHIES.md](TROPHIES.md) has every report and its status.

- [gVisor](https://github.com/gvisor/gvisor): if a TCP segment is lost and the peer's window then
  shrinks below its size, the sender never sends again
  ([#18616](https://github.com/gvisor/gvisor/issues/18616), open). A blocking `sendmsg()` on a Unix
  socket can deliver the data and drop the file descriptor sent with it
  ([#18619](https://github.com/gvisor/gvisor/issues/18619), open).
- [Pingora](https://github.com/cloudflare/pingora): with a limit of one range per request, it ignores
  every `Range` header ([#1063](https://github.com/cloudflare/pingora/issues/1063), fix in review).
- [vLLM router](https://github.com/vllm-project/router): a stop sequence that starts with a non-ASCII
  letter can panic the decoder ([#259](https://github.com/vllm-project/router/issues/259), fixed).
  Repeated `Set-Cookie` headers collapse into one
  ([#262](https://github.com/vllm-project/router/issues/262), fixed).
- [Crane](https://github.com/bloomberg/crane): in its C++ transactional memory, a blocked transaction
  may never wake up ([#134](https://github.com/bloomberg/crane/issues/134), fix in review), and two
  transactions can commit a result that no serial order allows
  ([#135](https://github.com/bloomberg/crane/issues/135), fix in review). Both also showed up in
  [Antithesis](https://antithesis.com) runs.
- [tar-rs](https://github.com/composefs/tar-rs): reading an entry of a truncated archive returns `Ok`
  with only part of the data ([#484](https://github.com/composefs/tar-rs/issues/484), fix in review).
- [simd-json](https://github.com/simd-lite/simd-json): it writes NaN and infinity as finite numbers
  that can't be parsed back ([#489](https://github.com/simd-lite/simd-json/issues/489), fixed).
- [Alchemy](https://github.com/alchemy-run/alchemy): the end of a secret leaks into redacted output
  when a shorter secret is its prefix and a chunk ends between them
  ([#2399](https://github.com/alchemy-run/alchemy/issues/2399), fixed).
- [rift](https://github.com/anomalyco/rift): two creates with the same name at the same time can both
  fail and remove the destination ([#30](https://github.com/anomalyco/rift/issues/30), fixed).
- [T3 Code](https://github.com/pingdotgg/t3code): a message sent to a deleted thread starts a live
  provider turn on the hidden thread
  ([#41220](https://github.com/pingdotgg/t3code/issues/41220), fixed).
- [dial9](https://github.com/dial9-rs/dial9): an 18-byte trace makes the decoder allocate 32 GiB and
  abort ([#1063](https://github.com/dial9-rs/dial9/issues/1063), fixed).

## What is in this repository

| Folder | Contents |
| --- | --- |
| `crates/openchaos` | The library. `plan.rs` draws and shrinks the faults, `run.rs` runs them on turmoil, `os.rs` replaces the operating system's randomness and clocks. |
| `crates/openchaos-hegel` | A plug-in for [Hegel](crates/openchaos-hegel/README.md) tests. |
| `crates/openchaos-ephyra` | A plug-in for [Ephyra](crates/openchaos-ephyra/README.md) properties. |
| `crates/openchaos-bench` | Benchmarks. The `codspeed` workflow runs `benches/sim.rs` on every pull request. A small tool counts instructions under callgrind. |

openchaos uses turmoil's main branch, pinned to one commit. In the 0.7.2 release a renamed file can
lose its data, so correct code would fail. [`tests/disk.rs`](crates/openchaos/tests/disk.rs) has the
three cases.

## License

MIT or Apache-2.0
