// Spike B measurement, run in the "machine" worker. It spawns the compile worker.
import { createMachine, stats, S, L } from '../a/machine.mjs';
import { createJit } from './runtime.mjs';
import { representativePage, worstPage } from './gen.mjs';
import { spawnWorker } from './port.mjs';

const TIMED_RUNS = 9, WARMUP_RUNS = 3, REP_MODULES = 100, WORST_MODULES = 10;

async function throughput(m, guest, ref, sha256, mode, expected) {
  const jit = createJit(m, mode, guest);
  const out = { mode };
  const run = async (budget) => {
    m.reset(ref.bench.iters); jit.reset();
    const t = performance.now(); jit.runToHalt(budget); const ms = performance.now() - t;
    const v = await m.verify(ref.bench, sha256);
    return { mips: v.retired / (ms * 1000), ok: v.pass && v.retired === expected };
  };
  // Exact-count check against Unicorn, then a cold run (translation + tier-up included).
  m.reset(ref.count.iters); jit.reset(); jit.runToHalt(100_000);
  out.countCheck = await m.verify(ref.count, sha256);
  const cold = await run(300_000);
  out.cold_mips = cold.mips;
  let ok = cold.ok && out.countCheck.pass;
  for (let i = 1; i < WARMUP_RUNS; i++) ok = (await run(300_000)).ok && ok;
  const warm = await run(300_000);
  const budget = Math.round(warm.mips * 1000); // ~1 ms of guest work
  out.slice_budget_instructions = budget;

  const ch = new MessageChannel();
  const sync = [], yielding = [];
  for (let r = 0; r < TIMED_RUNS; r++) {
    const a = await run(budget);
    sync.push(a.mips);
    m.reset(ref.bench.iters); jit.reset();
    const ms = await new Promise((resolve) => {
      const t0 = performance.now();
      ch.port1.onmessage = () => {
        jit.runSlice(budget);
        if (m.word(S.HALTED) || m.word(S.FAULT)) resolve(performance.now() - t0);
        else ch.port2.postMessage(0);
      };
      ch.port2.postMessage(0);
    });
    const v = await m.verify(ref.bench, sha256);
    yielding.push(v.retired / (ms * 1000));
    ok = ok && a.ok && v.pass && v.retired === expected;
  }
  ch.port1.close();
  Object.assign(out, { verified: ok, sync_mips: stats(sync), yielding_mips: stats(yielding), sync_runs: sync, yielding_runs: yielding, blocks: jit.blocks, modules: jit.modules, wasm_bytes: jit.wasmBytes });

  // How often the translated code leaves for interpreter helpers (one extra run).
  const calls = {};
  const ex = { ...m.ex };
  for (const n of ['h_load', 'h_store', 'h_cond', 'h_step']) ex[n] = (...a) => { calls[n] = (calls[n] || 0) + 1; return m.ex[n](...a); };
  const counted = createJit({ ...m, ex }, mode, guest);
  m.reset(ref.bench.iters); counted.reset(); counted.runToHalt(budget);
  out.helper_calls_per_run = calls;
  return out;
}

async function latency(m, mode) {
  const worker = await spawnWorker(new URL('./compile-worker.mjs', import.meta.url));
  let pending;
  worker.on((msg) => pending(msg));
  const request = (msg) => new Promise((resolve, reject) => {
    pending = (r) => (r.error ? reject(new Error(r.error)) : resolve(r));
    if (msg) worker.post(msg);
  });
  await request(null); // ready

  const jit = createJit(m, mode, new Uint8Array(0)); // for its table + imports
  m.u32[(L.STATE + S.IRQ) >>> 2] = 1; // every block exits from its prologue
  let slot = 0;
  async function one(page, base) {
    const t0 = performance.now();
    const r = await request({ cmd: 'compile', page, base, mode });
    const t1 = performance.now();
    const inst = await WebAssembly.instantiate(r.module, { env: jit.env });
    const t2 = performance.now();
    if (slot + r.names.length > jit.table.length) slot = 0;
    const first = slot;
    for (const n of r.names) jit.table.set(slot++, inst.exports[n]);
    const t3 = performance.now();
    for (let i = first; i < slot; i++) jit.table.get(i)(); // force V8's lazy compilation
    const t4 = performance.now();
    const e0 = performance.now(); await request({ cmd: 'echo' });
    const e1 = performance.now(); await request({ cmd: 'echo', withModule: true });
    const e2 = performance.now();
    return {
      translate_ms: r.translate_ms, compile_ms: r.compile_ms, request_to_module_ms: t1 - t0,
      instantiate_ms: t2 - t1, table_insert_ms: t3 - t2, first_call_all_ms: t4 - t3, end_to_end_ms: t4 - t0,
      compile_instantiate_insert_ms: r.compile_ms + (t3 - t1),
      roundtrip_empty_ms: e1 - e0, roundtrip_module_ms: e2 - e1,
      blocks: r.names.length, wasm_bytes: r.wasmBytes,
    };
  }
  const summarize = (rows) => Object.fromEntries(Object.keys(rows[0]).map((k) => [k, stats(rows.map((r) => r[k]))]));

  const out = { mode };
  const rep = [];
  for (let i = 0; i < REP_MODULES; i++) rep.push(await one(representativePage(i), 0x80800000));
  out.representative = { modules: rep.length, ...summarize(rep), rows: rep };
  for (const kind of ['push', 'adc-mem', 'branch']) {
    const rows = [];
    for (let i = 0; i < WORST_MODULES; i++) rows.push(await one(worstPage(kind, 1000 + i), 0x80800000));
    out['worst_' + kind] = { modules: rows.length, ...summarize(rows) };
  }
  m.u32[(L.STATE + S.IRQ) >>> 2] = 0;
  worker.terminate();
  return out;
}

export async function runSpikeB({ wasm, guest, ref, sha256 }) {
  const m = await createMachine(wasm, guest);
  // Instruction count of the full workload, from the interpreter.
  m.reset(ref.bench.iters); m.runToHalt(1_000_000);
  const interp = await m.verify(ref.bench, sha256);
  if (!interp.pass) throw new Error('interpreter failed verification');
  const out = { instructions_per_run: interp.retired, latency: [], throughput: [] };
  // Latency first, in a fresh worker pair (cold translator included).
  for (const mode of ['dispatch', 'linked']) out.latency.push(await latency(m, mode));
  for (const mode of ['dispatch', 'tail', 'linked']) out.throughput.push(await throughput(m, guest, ref, sha256, mode, interp.retired));
  return out;
}
