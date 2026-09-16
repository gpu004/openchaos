/**
 * Minimal deterministic simulation example.
 *
 * Run: npm run example
 */
import { Simulator } from "../src/simulator.js";
import { Instrument } from "../src/instrument.js";
import { SeededRng } from "../src/seed.js";

type Ctx = {
  inbox: string[];
  rng: SeededRng;
  instrument: Instrument;
};

const seed = Number(process.env.SEED ?? 42);

const sim = new Simulator<Ctx>({ inbox: [] }, { seed });

// Two messages with drawn-like delays from the seeded RNG.
const delayA = sim.rng.nextInt(0, 10);
const delayB = sim.rng.nextInt(0, 10);

sim.schedule(delayA, "msg:hello", (ctx) => {
  ctx.instrument.region("deliver", () => {
    ctx.instrument.step(1);
    ctx.inbox.push("hello");
  });
});
sim.schedule(delayB, "msg:world", (ctx) => {
  ctx.instrument.region("deliver", () => {
    ctx.instrument.step(1);
    ctx.inbox.push("world");
  });
});

const result = sim.runUntilIdle();

console.log(`seed=${seed}`);
console.log(`delays: hello@${delayA} world@${delayB}`);
console.log(`order: ${result.state.inbox.join(" ")}`);
console.log(`trace: ${result.trace.map((e) => `${e.at}:${e.label}`).join(", ")}`);
console.log(`steps=${result.metrics.totalSteps}`);
