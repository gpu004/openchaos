/**
 * CodSpeed-inspired measurement: single-run, deterministic logical costs.
 * Counts only instrumented work (user-space analogue) — not wall time.
 */

export interface RegionStat {
  name: string;
  calls: number;
  steps: number;
}

export interface MetricsSnapshot {
  /** Total logical steps inside instrumented regions. */
  totalSteps: number;
  regions: RegionStat[];
}

export class Instrument {
  private totalSteps = 0;
  private readonly regionSteps = new Map<string, { calls: number; steps: number }>();
  private active: string | null = null;

  /** Run `fn` inside a named region; costs accrue only while active. */
  region<T>(name: string, fn: () => T): T {
    const prev = this.active;
    this.active = name;
    const entry = this.regionSteps.get(name) ?? { calls: 0, steps: 0 };
    entry.calls += 1;
    this.regionSteps.set(name, entry);
    try {
      return fn();
    } finally {
      this.active = prev;
    }
  }

  /** Charge `n` logical steps to the current region (or "untagged"). */
  step(n = 1): void {
    const name = this.active ?? "untagged";
    this.totalSteps += n;
    const entry = this.regionSteps.get(name) ?? { calls: 0, steps: 0 };
    if (!this.regionSteps.has(name)) {
      entry.calls = 0;
    }
    entry.steps += n;
    this.regionSteps.set(name, entry);
  }

  snapshot(): MetricsSnapshot {
    const regions: RegionStat[] = [...this.regionSteps.entries()]
      .map(([name, v]) => ({ name, calls: v.calls, steps: v.steps }))
      .sort((a, b) => a.name.localeCompare(b.name));
    return { totalSteps: this.totalSteps, regions };
  }

  reset(): void {
    this.totalSteps = 0;
    this.regionSteps.clear();
    this.active = null;
  }
}
