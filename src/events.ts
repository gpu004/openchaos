export type EventHandler<TCtx> = (ctx: TCtx) => void;

export interface ScheduledEvent<TCtx> {
  readonly id: number;
  readonly at: number;
  readonly label: string;
  readonly run: EventHandler<TCtx>;
}

/**
 * Stable priority queue: earlier time first; ties broken by insertion id
 * so equal-time schedules stay deterministic.
 */
export class EventQueue<TCtx> {
  private heap: ScheduledEvent<TCtx>[] = [];
  private nextId = 0;

  get size(): number {
    return this.heap.length;
  }

  schedule(at: number, label: string, run: EventHandler<TCtx>): number {
    const id = this.nextId++;
    const event: ScheduledEvent<TCtx> = { id, at, label, run };
    this.heap.push(event);
    this.bubbleUp(this.heap.length - 1);
    return id;
  }

  peek(): ScheduledEvent<TCtx> | undefined {
    return this.heap[0];
  }

  pop(): ScheduledEvent<TCtx> | undefined {
    if (this.heap.length === 0) {
      return undefined;
    }
    const top = this.heap[0]!;
    const last = this.heap.pop()!;
    if (this.heap.length > 0) {
      this.heap[0] = last;
      this.bubbleDown(0);
    }
    return top;
  }

  private less(a: ScheduledEvent<TCtx>, b: ScheduledEvent<TCtx>): boolean {
    if (a.at !== b.at) {
      return a.at < b.at;
    }
    return a.id < b.id;
  }

  private bubbleUp(i: number): void {
    while (i > 0) {
      const parent = (i - 1) >> 1;
      if (!this.less(this.heap[i]!, this.heap[parent]!)) {
        break;
      }
      [this.heap[i], this.heap[parent]] = [this.heap[parent]!, this.heap[i]!];
      i = parent;
    }
  }

  private bubbleDown(i: number): void {
    const n = this.heap.length;
    for (;;) {
      const left = i * 2 + 1;
      const right = left + 1;
      let best = i;
      if (left < n && this.less(this.heap[left]!, this.heap[best]!)) {
        best = left;
      }
      if (right < n && this.less(this.heap[right]!, this.heap[best]!)) {
        best = right;
      }
      if (best === i) {
        break;
      }
      [this.heap[i], this.heap[best]] = [this.heap[best]!, this.heap[i]!];
      i = best;
    }
  }
}
