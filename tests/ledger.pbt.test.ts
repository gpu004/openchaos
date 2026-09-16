import { describe, expect, it } from "vitest";
import * as hegel from "@hegeldev/hegel";
import * as gs from "@hegeldev/hegel/generators";
import {
  runLedgerWorld,
  totalBalance,
  type TransferOp,
} from "../src/demo/ledger.js";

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
    const op = transfers[i]!;
    balances[op.from] = (balances[op.from] ?? 0) - op.amount;
    balances[op.to] = (balances[op.to] ?? 0) + op.amount;
  }
  return balances;
}

describe("ledger + Hegel PBT", () => {
  it("atomic mode conserves balance and matches log accounting", () =>
    hegel.test((tc) => {
      const seed = tc.draw(gs.integers({ minValue: 1, maxValue: 1_000_000 }));
      const n = tc.draw(gs.integers({ minValue: 1, maxValue: 8 }));
      const transfers: TransferOp[] = [];
      for (let i = 0; i < n; i++) {
        const at = tc.draw(gs.integers({ minValue: 0, maxValue: 40 }));
        const amount = tc.draw(gs.integers({ minValue: 1, maxValue: 60 }));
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
      expect(totalBalance(result.state.balances)).toBe(totalBalance(initial));
      expect(result.state.balances).toEqual(
        expectedFromLog(initial, transfers, result.state.log),
      );
    }));

  it("split-rmw overlapping schedule causes lost update vs log accounting", () => {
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
    // Both reads see alice=100; both commit alice=70 → one debit lost.
    expect(result.state.balances.alice).toBe(70);
    expect(result.state.log.filter((l) => l.startsWith("ok:"))).toHaveLength(2);
    expect(result.state.balances).not.toEqual(
      expectedFromLog(initial, transfers, result.state.log),
    );
  });

  it("Hegel finds a seed/schedule where split-rmw diverges from log accounting", () => {
    let found = false;
    try {
      hegel.test((tc) => {
        const seed = tc.draw(gs.integers({ minValue: 1, maxValue: 10_000 }));
        const amount = tc.draw(gs.integers({ minValue: 1, maxValue: 40 }));
        const gap = tc.draw(gs.integers({ minValue: 1, maxValue: 20 }));
        const transfers: TransferOp[] = [
          {
            from: "alice",
            to: "bob",
            amount,
            at: 0,
            commitAt: gap + 5,
          },
          {
            from: "alice",
            to: "bob",
            amount,
            at: 1,
            commitAt: gap + 6,
          },
        ];
        const initial = { alice: 100, bob: 100 };
        const result = runLedgerWorld({
          seed,
          initial,
          transfers,
          mode: "split-rmw",
        });
        const expected = expectedFromLog(initial, transfers, result.state.log);
        // Property under test: split-rmw should still match sequential log accounting.
        // It does not — Hegel will shrink toward a minimal counterexample.
        if (
          JSON.stringify(result.state.balances) !== JSON.stringify(expected)
        ) {
          found = true;
        }
        expect(result.state.balances).toEqual(expected);
      });
    } catch {
      // Expected: Hegel reports a minimal failing example.
    }
    expect(found).toBe(true);
  });
});
