import * as hegel from "@hegeldev/hegel";
import * as gs from "@hegeldev/hegel/generators";
import type { Seed } from "./seed.js";

export { hegel, gs };

/** Re-export Hegel’s test entrypoints for openchaos callers. */
export const check = hegel.test;
export const checkAsync = hegel.testAsync;

/** Generator for simulation seeds (non-zero preferred). */
export function seeds(opts?: { minValue?: number; maxValue?: number }) {
  return gs.integers({
    minValue: opts?.minValue ?? 1,
    maxValue: opts?.maxValue ?? 2_147_483_647,
  });
}

/** Generator for non-negative delays (logical ms). */
export function delays(opts?: { maxValue?: number }) {
  return gs.integers({
    minValue: 0,
    maxValue: opts?.maxValue ?? 100,
  });
}

/** Draw a seed from a Hegel TestCase. */
export function drawSeed(
  tc: { draw: <T>(g: unknown) => T },
  opts?: { minValue?: number; maxValue?: number },
): Seed {
  return tc.draw(seeds(opts)) as Seed;
}

/** Draw an array of delays for scheduling concurrent work. */
export function drawDelays(
  tc: { draw: <T>(g: unknown) => T },
  count: number,
  opts?: { maxValue?: number },
): number[] {
  const out: number[] = [];
  for (let i = 0; i < count; i++) {
    out.push(tc.draw(delays(opts)) as number);
  }
  return out;
}
