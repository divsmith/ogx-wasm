import { readFileSync, writeFileSync } from 'node:fs';

const GATE = 60;
const read = (n) => JSON.parse(readFileSync(new URL(`./results/${n}.json`, import.meta.url)));
const f = (x, d = 1) => x.toFixed(d);
const st = (s, d = 1) => `p50 ${f(s.p50, d)}  p95 ${f(s.p95, d)}  max ${f(s.max, d)}  min ${f(s.min, d)}`;
let pass = true;
const lines = ['Spike A: interpreter speed (guest x86 instructions retired; REP = 1 instruction)'];
for (const env of ['node', 'chrome']) {
  const r = read(env);
  const verified = r.verification.count.pass && r.runs.every((x) => x.verified);
  const ok = verified && r.yielding_mips.p50 >= GATE && r.sync_mips.p50 >= GATE;
  pass &&= ok;
  lines.push('', `== ${r.env}`,
    `verification vs Unicorn (regs, memory, exact count): ${verified ? 'PASS' : 'FAIL'}; instructions/run ${r.runs[0].instructions}; REP iterations/run ${r.rep_iterations}`,
    `MIPS, 1 ms slices, no yield      : ${st(r.sync_mips)}`,
    `MIPS, yielding via MessageChannel: ${st(r.yielding_mips)}`,
    `cold first run MIPS ${f(r.cold_mips)}; slice budget ${r.slice_budget_instructions} instr = ${f(r.slice_work_ms, 3)} ms; empty run_slice call ${f(r.empty_run_slice_ns)} ns`);
  for (const y of r.yield) {
    lines.push(y.available
      ? `  yield ${y.name.padEnd(20)} raw us: ${st(y.raw_yield_us)} | overhead ${f(y.overhead_us_per_slice)} us/slice`
      : `  yield ${y.name.padEnd(20)} not available`);
  }
  lines.push(`gate >= ${GATE} MIPS (median, both readings): ${ok ? 'PASS' : 'FAIL'}`);
}
lines.push('', `SPIKE A OVERALL: ${pass ? 'PASS' : 'FAIL'}`);
const text = lines.join('\n') + '\n';
writeFileSync(new URL('./results/summary.txt', import.meta.url), text);
process.stdout.write(text);
process.exitCode = pass ? 0 : 1;
