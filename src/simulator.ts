import { Clock } from "./clock.js";
import { EventQueue, type EventHandler } from "./events.js";
import { Instrument, type MetricsSnapshot } from "./instrument.js";
import { SeededRng, type Seed } from "./seed.js";

export interface TraceEvent {
  id: number;
  at: number;
  label: string;
}

export interface SimResult<TState> {
  seed: Seed;
  finalTime: number;
  eventsProcessed: number;
  trace: TraceEvent[];
  metrics: MetricsSnapshot;
  state: TState;
}

export interface SimulatorOptions {
  seed: Seed;
  /** Soft cap on events processed (safety). Default 100_000. */
  maxEvents?: number;
}

/**
 * Deterministic discrete-event simulator.
 * Same seed + same schedule ⇒ same trace and metrics.
 */
export class Simulator<TCtx extends { rng: SeededRng; instrument: Instrument }> {
  readonly clock = new Clock();
  readonly queue = new EventQueue<TCtx>();
  readonly instrument = new Instrument();
  readonly rng: SeededRng;
  readonly seed: Seed;
  private readonly maxEvents: number;
  private readonly trace: TraceEvent[] = [];
  private eventsProcessed = 0;

  constructor(
    private readonly ctx: Omit<TCtx, "rng" | "instrument"> &
      Partial<Pick<TCtx, "rng" | "instrument">>,
    options: SimulatorOptions,
  ) {
    this.seed = options.seed;
    this.rng = new SeededRng(options.seed);
    this.maxEvents = options.maxEvents ?? 100_000;
  }

  /** Build the full context passed to event handlers. */
  private fullCtx(): TCtx {
    return {
      ...this.ctx,
      rng: this.rng,
      instrument: this.instrument,
    } as TCtx;
  }

  schedule(at: number, label: string, run: EventHandler<TCtx>): number {
    return this.queue.schedule(at, label, run);
  }

  /** Schedule relative to current virtual time. */
  scheduleIn(delayMs: number, label: string, run: EventHandler<TCtx>): number {
    return this.schedule(this.clock.now + delayMs, label, run);
  }

  runUntilIdle(): SimResult<Omit<TCtx, "rng" | "instrument">> {
    const ctx = this.fullCtx();
    while (this.queue.size > 0) {
      if (this.eventsProcessed >= this.maxEvents) {
        throw new Error(`Simulator exceeded maxEvents=${this.maxEvents}`);
      }
      const event = this.queue.pop()!;
      this.clock.advanceTo(event.at);
      this.trace.push({ id: event.id, at: event.at, label: event.label });
      this.instrument.region("event", () => {
        this.instrument.step(1);
        event.run(ctx);
      });
      this.eventsProcessed += 1;
    }

    const { rng: _r, instrument: _i, ...state } = ctx as TCtx & {
      rng: SeededRng;
      instrument: Instrument;
    };

    return {
      seed: this.seed,
      finalTime: this.clock.now,
      eventsProcessed: this.eventsProcessed,
      trace: [...this.trace],
      metrics: this.instrument.snapshot(),
      state: state as Omit<TCtx, "rng" | "instrument">,
    };
  }
}
