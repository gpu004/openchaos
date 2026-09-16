/**
 * Seeded PRNG for deterministic simulation.
 * xorshift32 — fast, reproducible, good enough for schedule generation.
 */
export class SeededRng {
  private state: number;

  constructor(seed: number) {
    // Avoid the all-zero fixed point of xorshift.
    this.state = seed === 0 ? 0x9e3779b9 : seed >>> 0;
  }

  /** Next uint32 in [0, 2^32). */
  nextU32(): number {
    let x = this.state >>> 0;
    x ^= x << 13;
    x ^= x >>> 17;
    x ^= x << 5;
    this.state = x >>> 0;
    return this.state;
  }

  /** Float in [0, 1). */
  nextFloat(): number {
    return this.nextU32() / 0x1_0000_0000;
  }

  /** Integer in [min, max] inclusive. */
  nextInt(min: number, max: number): number {
    if (max < min) {
      throw new Error(`nextInt: max (${max}) < min (${min})`);
    }
    const span = max - min + 1;
    return min + (this.nextU32() % span);
  }

  get seedState(): number {
    return this.state;
  }
}

export type Seed = number;
