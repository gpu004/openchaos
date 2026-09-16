import { describe, expect, it } from "vitest";
import { Simulator } from "../src/simulator.js";
import { Instrument } from "../src/instrument.js";
import { SeededRng } from "../src/seed.js";

type Ctx = {
  hits: string[];
  rng: SeededRng;
  instrument: Instrument;
};

describe("Simulator", () => {
  it("processes events in time then id order", () => {
    const sim = new Simulator<Ctx>({ hits: [] }, { seed: 7 });
    sim.schedule(10, "b", (ctx) => ctx.hits.push("b"));
    sim.schedule(5, "a", (ctx) => ctx.hits.push("a"));
    sim.schedule(10, "c", (ctx) => ctx.hits.push("c"));
    const result = sim.runUntilIdle();
    expect(result.state.hits).toEqual(["a", "b", "c"]);
    expect(result.trace.map((e) => e.label)).toEqual(["a", "b", "c"]);
    expect(result.finalTime).toBe(10);
  });

  it("is deterministic for identical schedules and seeds", () => {
    const run = () => {
      const sim = new Simulator<Ctx>({ hits: [] }, { seed: 99 });
      sim.schedule(1, "x", (ctx) => {
        ctx.instrument.region("work", () => {
          ctx.instrument.step(ctx.rng.nextInt(1, 3));
          ctx.hits.push(`n=${ctx.rng.nextInt(0, 9)}`);
        });
      });
      return sim.runUntilIdle();
    };
    const a = run();
    const b = run();
    expect(a.trace).toEqual(b.trace);
    expect(a.state.hits).toEqual(b.state.hits);
    expect(a.metrics).toEqual(b.metrics);
  });
});
