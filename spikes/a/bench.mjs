// Spike A measurement, run inside a worker (Node worker_threads or a Chrome
// dedicated worker). Every timed guest run is verified against the reference.
import { createMachine, stats, S } from './machine.mjs';

const WARMUP_RUNS = 3, TIMED_RUNS = 9;

/** Mechanisms yield to the host event loop, then call `fn` in a new task. */
export function mechanisms() {
  const list = [];
  const ch = new MessageChannel();
  let pending;
  ch.port1.onmessage = () => pending();
  list.push({ name: 'MessageChannel', steps: 2000, schedule: (fn) => { pending = fn; ch.port2.postMessage(0); }, close: () => ch.port1.close() });
  if (globalThis.scheduler?.postTask) list.push({ name: 'scheduler.postTask', steps: 2000, schedule: (fn) => scheduler.postTask(fn) });
  else list.push({ name: 'scheduler.postTask', unavailable: true });
  if (globalThis.setImmediate) list.push({ name: 'setImmediate', steps: 2000, schedule: (fn) => setImmediate(fn) });
  list.push({ name: 'setTimeout(0)', steps: 200, schedule: (fn) => setTimeout(fn, 0) });
  return list;
}

function chain(mech, steps, work) {
  return new Promise((resolve, reject) => {
    let i = 0;
    const t0 = performance.now();
    const step = () => {
      try {
        work?.();
        if (++i < steps) mech.schedule(step);
        else resolve(performance.now() - t0);
      } catch (e) { reject(e); }
    };
    mech.schedule(step);
  });
}

export async function runSpikeA({ wasm, guest, ref, sha256 }) {
  const m = await createMachine(wasm, guest);
  const out = { verification: {}, runs: [] };

  // 1. Exact-count differential check against Unicorn (hooked reference).
  m.reset(ref.count.iters); m.runToHalt(200_000);
  out.verification.count = await m.verify(ref.count, sha256);

  // 2. Cold first run of the benchmark workload (includes V8 tier-up).
  const slice1 = 100_000;
  m.reset(ref.bench.iters);
  let t = performance.now(); m.runToHalt(slice1); let ms = performance.now() - t;
  out.cold_mips = m.retired() / (ms * 1000);
  for (let i = 1; i < WARMUP_RUNS; i++) { m.reset(ref.bench.iters); m.runToHalt(slice1); }

  // 3. Calibrate the ~1 ms slice budget.
  m.reset(ref.bench.iters);
  t = performance.now(); m.runToHalt(slice1); ms = performance.now() - t;
  const budget = Math.max(10_000, Math.round(m.retired() / ms / 1000) * 1000);
  out.slice_budget_instructions = budget;

  // 4. Timed runs in 1 ms slices without yielding, then yielding via MessageChannel
  //    (the scheduling contract, and the number the gate is judged on).
  const mechs = mechanisms();
  for (let r = 0; r < TIMED_RUNS; r++) {
    m.reset(ref.bench.iters);
    t = performance.now(); m.runToHalt(budget); ms = performance.now() - t;
    const sync = m.retired() / (ms * 1000);
    const v = await m.verify(ref.bench, sha256);

    m.reset(ref.bench.iters);
    const slices = [];
    const yieldMs = await new Promise((resolve) => {
      const t0 = performance.now();
      const step = () => {
        const a = performance.now();
        m.ex.run_slice(budget);
        slices.push(performance.now() - a);
        if (m.word(S.HALTED) || m.word(S.FAULT)) resolve(performance.now() - t0);
        else mechs[0].schedule(step);
      };
      mechs[0].schedule(step);
    });
    const vy = await m.verify(ref.bench, sha256);
    out.runs.push({
      run: r + 1, instructions: v.retired, sync_mips: sync, yielding_mips: vy.retired / (yieldMs * 1000),
      slice_ms: stats(slices), verified: v.pass && vy.pass && v.retired === vy.retired,
    });
  }
  out.rep_iterations = m.word(S.REPITERS);
  out.tlb_misses = m.word(S.TLBMISS);
  out.sync_mips = stats(out.runs.map((r) => r.sync_mips));
  out.yielding_mips = stats(out.runs.map((r) => r.yielding_mips));

  // 5. Per-slice return/yield overhead by mechanism.
  m.reset(0x7fffffff); // never halts during this section
  const work = () => m.ex.run_slice(budget);
  const N = 300;
  const pure = [];
  for (let b = 0; b < 5; b++) { t = performance.now(); for (let i = 0; i < N; i++) work(); pure.push((performance.now() - t) / N); }
  const pureMs = stats(pure).p50;
  out.slice_work_ms = pureMs;
  out.yield = [];
  for (const mech of mechs) {
    if (mech.unavailable) { out.yield.push({ name: mech.name, available: false }); continue; }
    const raw = [], withSlice = [];
    for (let b = 0; b < 5; b++) raw.push((await chain(mech, mech.steps)) / mech.steps * 1000);
    const n = Math.min(N, mech.steps);
    for (let b = 0; b < 5; b++) withSlice.push((await chain(mech, n, work)) / n);
    out.yield.push({
      name: mech.name, available: true, raw_yield_us: stats(raw),
      slice_plus_yield_ms: stats(withSlice),
      overhead_us_per_slice: (stats(withSlice).p50 - pureMs) * 1000,
    });
    mech.close?.();
  }

  // 6. Bare JS -> WASM -> JS boundary (run_slice with a zero budget).
  const calls = 1_000_000;
  t = performance.now(); for (let i = 0; i < calls; i++) m.ex.run_slice(0);
  out.empty_run_slice_ns = (performance.now() - t) * 1e6 / calls;
  return out;
}
