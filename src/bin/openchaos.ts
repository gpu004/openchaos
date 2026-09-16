#!/usr/bin/env node
import {
  runLedgerWorld,
  totalBalance,
  type TransferOp,
} from "../demo/ledger.js";
import { SeededRng } from "../seed.js";

function usage(): never {
  console.log(`openchaos — deterministic simulation + property-based testing

Usage:
  openchaos demo [--seed N] [--mode atomic|split-rmw]
  openchaos check
  openchaos help

Commands:
  demo   Run the ledger simulation once and print a deterministic trace
  check  Run built-in property checks (Hegel PBT + determinism)
`);
  process.exit(1);
}

function parseArgs(argv: string[]) {
  const args = {
    seed: 42,
    mode: "atomic" as "atomic" | "split-rmw",
    cmd: "",
  };
  const rest = [...argv];
  args.cmd = rest.shift() ?? "help";
  while (rest.length > 0) {
    const flag = rest.shift()!;
    switch (flag) {
      case "--seed": {
        const v = Number(rest.shift());
        if (!Number.isFinite(v)) {
          throw new Error("--seed requires a number");
        }
        args.seed = v >>> 0;
        break;
      }
      case "--mode": {
        const v = rest.shift();
        if (v !== "atomic" && v !== "split-rmw") {
          throw new Error("--mode must be atomic|split-rmw");
        }
        args.mode = v;
        break;
      }
      default:
        throw new Error(`Unknown flag: ${flag}`);
    }
  }
  return args;
}

function sampleTransfers(seed: number): TransferOp[] {
  const rng = new SeededRng(seed ^ 0xc0ffee);
  const ops: TransferOp[] = [];
  for (let i = 0; i < 4; i++) {
    const at = rng.nextInt(0, 20);
    const commitAt = at + rng.nextInt(0, 15);
    const amount = rng.nextInt(1, 40);
    const fromA = rng.nextFloat() < 0.5;
    ops.push({
      from: fromA ? "alice" : "bob",
      to: fromA ? "bob" : "alice",
      amount,
      at,
      commitAt,
    });
  }
  return ops;
}

/** Balances implied by the success log under sequential accounting. */
function expectedFromLog(
  initial: Record<string, number>,
  transfers: TransferOp[],
  log: string[],
): Record<string, number> {
  const balances = { ...initial };
  for (const entry of log) {
    if (!entry.startsWith("ok:")) {
      continue;
    }
    const i = Number(entry.slice(3));
    const op = transfers[i];
    if (!op) {
      continue;
    }
    balances[op.from] = (balances[op.from] ?? 0) - op.amount;
    balances[op.to] = (balances[op.to] ?? 0) + op.amount;
  }
  return balances;
}

function cmdDemo(seed: number, mode: "atomic" | "split-rmw"): void {
  const initial = { alice: 100, bob: 100 };
  const transfers = sampleTransfers(seed);
  const result = runLedgerWorld({ seed, initial, transfers, mode });
  const before = totalBalance(initial);
  const after = totalBalance(result.state.balances);
  const expected = expectedFromLog(initial, transfers, result.state.log);
  const accountsMatch =
    JSON.stringify(result.state.balances) === JSON.stringify(expected);

  console.log(`openchaos demo  seed=${seed}  mode=${mode}`);
  console.log(`initial: ${JSON.stringify(initial)}  total=${before}`);
  console.log(`transfers:`);
  for (const [i, t] of transfers.entries()) {
    console.log(
      `  [${i}] ${t.from}->${t.to} amount=${t.amount} at=${t.at} commitAt=${t.commitAt}`,
    );
  }
  console.log(`trace:`);
  for (const e of result.trace) {
    console.log(`  t=${e.at} id=${e.id} ${e.label}`);
  }
  console.log(`final:   ${JSON.stringify(result.state.balances)}  total=${after}`);
  console.log(`log: ${result.state.log.join(", ") || "(empty)"}`);
  console.log(
    `metrics: steps=${result.metrics.totalSteps} events=${result.eventsProcessed}`,
  );
  console.log(
    after === before
      ? "totals: conserved ✓"
      : `totals: NOT conserved ✗ (delta=${after - before})`,
  );
  console.log(
    accountsMatch
      ? "accounts match success-log accounting ✓"
      : `accounts diverge from success-log ✗ (expected ${JSON.stringify(expected)})`,
  );
}

async function cmdCheck(): Promise<void> {
  const hegel = await import("@hegeldev/hegel");
  const gs = await import("@hegeldev/hegel/generators");

  console.log("check: atomic transfers match success-log accounting…");
  hegel.test((tc) => {
    const seed = tc.draw(gs.integers({ minValue: 1, maxValue: 1_000_000 }));
    const n = tc.draw(gs.integers({ minValue: 1, maxValue: 6 }));
    const transfers: TransferOp[] = [];
    for (let i = 0; i < n; i++) {
      const at = tc.draw(gs.integers({ minValue: 0, maxValue: 30 }));
      const amount = tc.draw(gs.integers({ minValue: 1, maxValue: 50 }));
      const aliceToBob = tc.draw(gs.booleans());
      transfers.push({
        from: aliceToBob ? "alice" : "bob",
        to: aliceToBob ? "bob" : "alice",
        amount,
        at,
        commitAt: at,
      });
    }
    const initial = { alice: 100, bob: 100 };
    const result = runLedgerWorld({
      seed,
      initial,
      transfers,
      mode: "atomic",
    });
    if (totalBalance(result.state.balances) !== totalBalance(initial)) {
      throw new Error(`atomic mode broke conservation seed=${seed}`);
    }
    const expected = expectedFromLog(initial, transfers, result.state.log);
    if (JSON.stringify(result.state.balances) !== JSON.stringify(expected)) {
      throw new Error(
        `atomic accounting mismatch seed=${seed} got=${JSON.stringify(result.state.balances)} expected=${JSON.stringify(expected)}`,
      );
    }
  });
  console.log("  ok");

  console.log("check: determinism — same seed ⇒ same trace + metrics…");
  {
    const seed = 12345;
    const transfers = sampleTransfers(seed);
    const a = runLedgerWorld({
      seed,
      initial: { alice: 100, bob: 100 },
      transfers,
      mode: "split-rmw",
    });
    const b = runLedgerWorld({
      seed,
      initial: { alice: 100, bob: 100 },
      transfers,
      mode: "split-rmw",
    });
    if (JSON.stringify(a.trace) !== JSON.stringify(b.trace)) {
      throw new Error("trace mismatch across identical runs");
    }
    if (JSON.stringify(a.state.balances) !== JSON.stringify(b.state.balances)) {
      throw new Error("balance mismatch across identical runs");
    }
    if (a.metrics.totalSteps !== b.metrics.totalSteps) {
      throw new Error("metrics mismatch across identical runs");
    }
  }
  console.log("  ok");

  console.log("check: split-rmw lost-update schedule breaks log accounting…");
  {
    const transfers: TransferOp[] = [
      { from: "alice", to: "bob", amount: 30, at: 0, commitAt: 10 },
      { from: "alice", to: "bob", amount: 30, at: 1, commitAt: 11 },
    ];
    const initial = { alice: 100, bob: 100 };
    const result = runLedgerWorld({
      seed: 1,
      initial,
      transfers,
      mode: "split-rmw",
    });
    const expected = expectedFromLog(initial, transfers, result.state.log);
    const diverged =
      JSON.stringify(result.state.balances) !== JSON.stringify(expected);
    if (!diverged) {
      throw new Error(
        `expected lost update; balances=${JSON.stringify(result.state.balances)} log=${result.state.log.join(",")}`,
      );
    }
    console.log(
      `  reproduced: balances=${JSON.stringify(result.state.balances)} expectedFromLog=${JSON.stringify(expected)} log=${result.state.log.join(",")}`,
    );
  }
  console.log("all checks finished");
}

async function main(): Promise<void> {
  try {
    const args = parseArgs(process.argv.slice(2));
    switch (args.cmd) {
      case "demo":
        cmdDemo(args.seed, args.mode);
        break;
      case "check":
        await cmdCheck();
        break;
      case "help":
      case "--help":
      case "-h":
        usage();
        break;
      default:
        console.error(`Unknown command: ${args.cmd}`);
        usage();
    }
  } catch (err) {
    console.error((err as Error).message);
    process.exit(1);
  }
}

void main();
