import { Instrument } from "../instrument.js";
import { SeededRng, type Seed } from "../seed.js";
import { Simulator, type SimResult } from "../simulator.js";

export type AccountId = string;

export interface TransferOp {
  from: AccountId;
  to: AccountId;
  amount: number;
  /** Absolute logical time of the read (split mode) or transfer (atomic). */
  at: number;
  /**
   * Absolute logical time of the write half in split-rmw mode.
   * Must be >= `at`. Ignored for atomic mode.
   */
  commitAt: number;
}

export interface LedgerState {
  balances: Record<AccountId, number>;
  mode: "atomic" | "split-rmw";
  log: string[];
}

export type LedgerCtx = LedgerState & {
  rng: SeededRng;
  instrument: Instrument;
};

export interface LedgerWorldOptions {
  seed: Seed;
  initial: Record<AccountId, number>;
  transfers: TransferOp[];
  /**
   * `atomic` — each transfer is one event (safe).
   * `split-rmw` — read then later write; concurrent transfers can lose updates.
   */
  mode: "atomic" | "split-rmw";
}

/**
 * Tiny concurrent ledger used as the openchaos demo world.
 * Total balances are conserved under atomic transfers; split-RMW can break that.
 */
export function runLedgerWorld(
  options: LedgerWorldOptions,
): SimResult<LedgerState> {
  const balances = { ...options.initial };
  const sim = new Simulator<LedgerCtx>(
    {
      balances,
      mode: options.mode,
      log: [] as string[],
    },
    { seed: options.seed },
  );

  for (const [i, op] of options.transfers.entries()) {
    if (options.mode === "atomic") {
      sim.schedule(op.at, `transfer:${i}`, (ctx) => {
        ctx.instrument.region("transfer.atomic", () => {
          ctx.instrument.step(3);
          const fromBal = ctx.balances[op.from] ?? 0;
          if (fromBal < op.amount) {
            ctx.log.push(`reject:${i}`);
            return;
          }
          ctx.balances[op.from] = fromBal - op.amount;
          ctx.balances[op.to] = (ctx.balances[op.to] ?? 0) + op.amount;
          ctx.log.push(`ok:${i}`);
        });
      });
    } else {
      // Classic lost-update: read balances, then write later without re-reading.
      const commitAt = Math.max(op.at, op.commitAt);
      sim.schedule(op.at, `read:${i}`, (ctx) => {
        ctx.instrument.region("transfer.read", () => {
          ctx.instrument.step(1);
          const fromBal = ctx.balances[op.from] ?? 0;
          const toBal = ctx.balances[op.to] ?? 0;
          sim.schedule(commitAt, `write:${i}`, (ctx2) => {
            ctx2.instrument.region("transfer.write", () => {
              ctx2.instrument.step(2);
              if (fromBal < op.amount) {
                ctx2.log.push(`reject:${i}`);
                return;
              }
              ctx2.balances[op.from] = fromBal - op.amount;
              ctx2.balances[op.to] = toBal + op.amount;
              ctx2.log.push(`ok:${i}`);
            });
          });
        });
      });
    }
  }

  return sim.runUntilIdle();
}

export function totalBalance(balances: Record<AccountId, number>): number {
  return Object.values(balances).reduce((a, b) => a + b, 0);
}
