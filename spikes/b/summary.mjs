import { readFileSync, writeFileSync } from 'node:fs';

const MIPS_GATE = 250, LAT_GATE = 50;
const read = (n) => JSON.parse(readFileSync(new URL(`./results/${n}.json`, import.meta.url)));
const f = (x, d = 2) => x.toFixed(d);
const st = (s, d = 2) => `p50 ${f(s.p50, d)}  p95 ${f(s.p95, d)}  max ${f(s.max, d)}`;
let pass = true;
const lines = ['Spike B: x86 -> WASM translation (gate: dispatcher-mode >= 250 MIPS AND every representative 4 KB-page module <= 50 ms)'];
for (const env of ['node', 'chrome']) {
  const r = read(env);
  lines.push('', `== ${r.env}; ${r.instructions_per_run} guest instructions per run`);
  for (const t of r.throughput) {
    lines.push(`MIPS ${t.mode.padEnd(8)} verified=${t.verified} | 1 ms slices: p50 ${f(t.sync_mips.p50, 1)} p95 ${f(t.sync_mips.p95, 1)} max ${f(t.sync_mips.max, 1)} min ${f(t.sync_mips.min, 1)}` +
      ` | +MessageChannel yield: p50 ${f(t.yielding_mips.p50, 1)} p95 ${f(t.yielding_mips.p95, 1)} max ${f(t.yielding_mips.max, 1)} min ${f(t.yielding_mips.min, 1)} | cold ${f(t.cold_mips, 1)}`,
      `     modules ${t.modules}, blocks ${t.blocks}, wasm ${t.wasm_bytes} B, helper calls/run ${JSON.stringify(t.helper_calls_per_run)}`);
  }
  for (const l of r.latency) {
    lines.push(`Module pipeline (${l.mode} code), ms:`);
    for (const set of ['representative', 'worst_push', 'worst_adc-mem', 'worst_branch']) {
      const s = l[set];
      lines.push(`  ${set} (n=${s.modules}; blocks p50 ${s.blocks.p50}, wasm p50 ${s.wasm_bytes.p50} B)`);
      for (const k of ['translate_ms', 'compile_ms', 'compile_instantiate_insert_ms', 'first_call_all_ms', 'end_to_end_ms', 'roundtrip_empty_ms', 'roundtrip_module_ms']) lines.push(`    ${k.padEnd(30)} ${st(s[k])}`);
    }
  }
  const d = r.throughput.find((t) => t.mode === 'dispatch');
  const mips = Math.min(d.sync_mips.p50, d.yielding_mips.p50);
  const verified = r.throughput.every((t) => t.verified);
  const repMax = Math.max(...r.latency.map((l) => l.representative.end_to_end_ms.max));
  const worstMax = Math.max(...r.latency.flatMap((l) => ['push', 'adc-mem', 'branch'].map((k) => l['worst_' + k].end_to_end_ms.max)));
  const okM = verified && mips >= MIPS_GATE, okL = repMax <= LAT_GATE;
  pass &&= okM && okL;
  lines.push(`gate MIPS (dispatcher, median, with yields) ${f(mips, 1)} >= ${MIPS_GATE}: ${okM ? 'PASS' : 'FAIL'}`,
    `gate latency (representative, end-to-end max) ${f(repMax)} ms <= ${LAT_GATE}: ${okL ? 'PASS' : 'FAIL'}`,
    `info: pathological-page end-to-end max ${f(worstMax)} ms (${worstMax <= LAT_GATE ? 'also within' : 'EXCEEDS'} ${LAT_GATE} ms)`);
}
lines.push('', `SPIKE B OVERALL: ${pass ? 'PASS' : 'FAIL'}`);
const text = lines.join('\n') + '\n';
writeFileSync(new URL('./results/summary.txt', import.meta.url), text);
process.stdout.write(text);
process.exitCode = pass ? 0 : 1;
