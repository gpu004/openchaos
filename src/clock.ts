/** Logical (virtual) clock — never reads wall time. */
export class Clock {
  private nowMs = 0;

  get now(): number {
    return this.nowMs;
  }

  advanceTo(timeMs: number): void {
    if (timeMs < this.nowMs) {
      throw new Error(
        `Clock cannot go backwards: now=${this.nowMs}, target=${timeMs}`,
      );
    }
    this.nowMs = timeMs;
  }
}
