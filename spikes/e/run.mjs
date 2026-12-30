// Spike E orchestrator. See README.md. Writes only timings, sizes and counts.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import http from 'node:http';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer';
import { shuffled, summarize } from './lib.mjs';
import { nodePass, fnvAt } from './node-reference.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const ISO = process.env.XISO ??
  '/Users/parker/code/forza-explorer/Forza Motorsport & Xbox Live Arcade (USA) (En,Ja,Fr,De,Es,It,Zh,Ko).xiso.iso';
const CHROME = process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const TRIALS = Number(process.env.TRIALS ?? 3);
const MiB = 1024 * 1024;
const SIZE = 2 * MiB;
const RANDOM_COUNT = 256;
const PACED_COUNT = 64;
const PACED_GAP_MS = 100;
const GATE_MBPS = 50; // decimal MB/s
const GATE_MS = 5;
const HOW = ['arrayBuffer', 'fileReaderSync', 'parallel256K', 'stream'];

const tmp = process.argv[2];
if (!tmp) throw new Error('usage: node run.mjs <empty temp dir outside the repo>');
const size = fs.statSync(ISO).size;

const req = (off, len = SIZE) => ({ off, len, expect: Math.min(len, size - off) });
// Only every other 2 MiB slot is eligible, so no sampled read is adjacent to
// another and readahead from one sample cannot pre-load the next.
const slots = [...Array(Math.floor(size / SIZE / 2)).keys()].map((i) => i * 2);
const randomReqs = (seed, n) => shuffled(slots, seed).slice(0, n).map((s) => req(s * SIZE));
const seqReqs = (span, chunk) =>
  [...Array(Math.ceil(span / chunk)).keys()].map((i) => req(i * chunk, chunk));

const residency = (p) => Number(execFileSync('python3', ['-I', path.join(here, 'residency.py'), p]));
let clones = 0;
/** A clonefile copy has its own vnode, hence an empty page cache, at no disk cost. */
function freshClone() {
  const p = path.join(tmp, `clone-${clones++}.bin`);
  execFileSync('cp', ['-c', ISO, p]);
  return p;
}

const server = http.createServer((q, r) => {
  const name = q.url === '/' ? 'index.html' : path.basename(q.url);
  const file = path.join(here, 'public', name);
  if (name === 'favicon.ico') return r.writeHead(204).end();
  if (!fs.existsSync(file)) return r.writeHead(404).end();
  r.writeHead(200, {
    'Content-Type': name.endsWith('.js') ? 'text/javascript' : 'text/html',
    'Cross-Origin-Opener-Policy': 'same-origin',
    'Cross-Origin-Embedder-Policy': 'require-corp',
  });
  r.end(fs.readFileSync(file));
});
await new Promise((ok) => server.listen(0, '127.0.0.1', ok));

const browser = await puppeteer.launch({
  executablePath: CHROME,
  headless: true,
  userDataDir: path.join(tmp, 'profile'),
  protocolTimeout: 600_000,
});

const checks = [];
let version;
const phases = [];

/** Run one request list in a new page against `file`; returns the raw pass. */
async function pass(name, trial, file, opts) {
  const before = residency(file);
  const page = await browser.newPage();
  page.on('console', (m) => console.error('page:', m.text()));
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await (await page.$('#disc')).uploadFile(file);
  const res = await page.evaluate((o) => window.spikeE(o), { checkFirst: 4, ...opts });
  await page.close();
  if (res.fileSize !== size) throw new Error('browser File size differs from disk');
  checks.push(...res.checks);
  delete res.checks;
  if (opts.requests[0].how) res.how = opts.requests.map((r) => r.how);
  return record(name, trial, before, residency(file), res);
}

function record(name, trial, residentBefore, residentAfter, res) {
  const p = { name, trial, residentBefore, residentAfter, load1: os.loadavg()[0], ...res };
  p.MBps = res.bytes / 1e6 / (res.wallMs / 1000);
  p.total = summarize(res.totalMs);
  if (res.readMs) {
    p.read = summarize(res.readMs);
    p.copy = summarize(res.copyMs);
  }
  phases.push(p);
  console.log(
    `${name.padEnd(22)} t${trial} resident ${(residentBefore * 100).toFixed(1).padStart(5)}%->${(residentAfter * 100).toFixed(1).padStart(5)}%  ` +
      `n=${String(p.total.n).padStart(5)} p50=${p.total.p50.toFixed(3)} p95=${p.total.p95.toFixed(3)} ` +
      `p99=${p.total.p99.toFixed(3)} max=${p.total.max.toFixed(3)} ms  ${p.MBps.toFixed(0)} MB/s  load=${p.load1.toFixed(1)}`,
  );
  return p;
}

try {
  version = await browser.version();
  console.log(`${version}; file ${size} bytes; ${TRIALS} trials`);
  console.log(`original file resident before run: ${(residency(ISO) * 100).toFixed(1)}%`);

  for (let t = 1; t <= TRIALS; t++) {
    const random = randomReqs(1000 + t, RANDOM_COUNT);
    let f = freshClone();
    await pass('random-2M-cold', t, f, { requests: random });
    await pass('random-2M-warm', t, f, { requests: shuffled(random, 7) });
    fs.rmSync(f);

    f = freshClone();
    await pass('paced-2M-cold', t, f, { requests: randomReqs(2000 + t, PACED_COUNT), gapMs: PACED_GAP_MS });
    fs.rmSync(f);

    f = freshClone();
    await pass('seq-2M-cold', t, f, { requests: seqReqs(size, SIZE) });
    await pass('seq-2M-rerun', t, f, { requests: seqReqs(size, SIZE) });
    fs.rmSync(f);

    f = freshClone();
    await pass('seq-64K-cold', t, f, { requests: seqReqs(512 * MiB, 64 * 1024) });
    fs.rmSync(f);

    // Read-API comparison: strategies interleaved request by request on cold
    // data, so that all of them see the same background load.
    f = freshClone();
    await pass('strategies-2M-cold', t, f, {
      requests: randomReqs(3000 + t, RANDOM_COUNT).map((r, i) => ({ ...r, how: HOW[i % HOW.length] })),
      checkFirst: HOW.length,
    });
    fs.rmSync(f);

    // Node reference, same offsets, its own fresh clones.
    for (const [kind, requests] of [['random-2M', random], ['seq-2M', seqReqs(size, SIZE)]]) {
      f = freshClone();
      for (const state of ['cold', 'warm']) {
        const before = residency(f);
        const res = nodePass(f, requests);
        record(`node-${kind}-${state}`, t, before, residency(f), res);
      }
      fs.rmSync(f);
    }
  }
} finally {
  await browser.close();
  server.close();
}

const mismatches = checks.filter((c) => fnvAt(ISO, c.off, c.len) !== c.fnv).length;
const of = (name) => phases.filter((p) => p.name === name);
const pooled = (name, key = 'totalMs') => summarize(of(name).flatMap((p) => p[key]));
const fmt = (s) =>
  `n=${s.n} p50=${s.p50.toFixed(3)} p95=${s.p95.toFixed(3)} p99=${s.p99.toFixed(3)} max=${s.max.toFixed(3)} ms`;

console.log('\n== Pooled over trials (browser; ms) ==');
for (const name of ['random-2M-cold', 'paced-2M-cold', 'random-2M-warm']) {
  console.log(`${name}: request->SAB  ${fmt(pooled(name))}`);
  console.log(`${name}:   slice read  ${fmt(pooled(name, 'readMs'))}`);
  console.log(`${name}:   SAB copy    ${fmt(pooled(name, 'copyMs'))}`);
}
console.log('\n== Read API comparison, cold random 2 MiB request->SAB (informational) ==');
const strategies = HOW.map((how) => ({
  how,
  ...summarize(of('strategies-2M-cold').flatMap((p) => p.totalMs.filter((_, i) => p.how[i] === how))),
}));
for (const s of strategies) console.log(`${s.how.padEnd(15)} ${fmt(s)}`);
console.log('\n== Sequential throughput, worst / best trial (decimal MB/s) ==');
for (const name of ['seq-2M-cold', 'seq-2M-rerun', 'seq-64K-cold', 'node-seq-2M-cold', 'node-seq-2M-warm']) {
  const v = of(name).map((p) => p.MBps);
  console.log(`${name}: ${Math.min(...v).toFixed(0)} / ${Math.max(...v).toFixed(0)}`);
}
console.log('\n== Node reference random 2 MiB (ms) ==');
for (const name of ['node-random-2M-cold', 'node-random-2M-warm']) console.log(`${name}: ${fmt(pooled(name))}`);

// Gate: cold data, request->bytes-visible-in-SAB at the blocked consumer, worst trial.
const worstMBps = Math.min(...of('seq-2M-cold').map((p) => p.MBps));
const worstP95 = Math.max(...of('random-2M-cold').map((p) => p.total.p95));
const pacedP95 = Math.max(...of('paced-2M-cold').map((p) => p.total.p95));
const coldMax = Math.max(...['random-2M-cold', 'paced-2M-cold'].map((n) => pooled(n).max));
const maxResident = Math.max(
  ...phases.filter((p) => p.name.includes('cold')).map((p) => p.residentBefore),
);
const gates = {
  throughput: { limitMBps: GATE_MBPS, value: worstMBps, pass: worstMBps >= GATE_MBPS },
  latencyP95: { limitMs: GATE_MS, value: worstP95, pass: worstP95 <= GATE_MS },
  latencyP95Paced: { limitMs: GATE_MS, value: pacedP95, pass: pacedP95 <= GATE_MS },
  coldMax: { limitMs: GATE_MS, value: coldMax, informationalOnly: true, pass: coldMax <= GATE_MS },
  integrity: { checked: checks.length, mismatches, pass: mismatches === 0 },
  coldness: { maxResidentBeforeColdPass: maxResident, pass: maxResident < 0.01 },
};
const word = (g) => (g.pass ? 'PASS' : 'FAIL');
console.log('\n== Gates ==');
console.log(`throughput >= ${GATE_MBPS} MB/s (worst cold trial): ${worstMBps.toFixed(0)} MB/s  ${word(gates.throughput)}`);
console.log(`2 MiB p95 <= ${GATE_MS} ms (worst cold trial, back-to-back): ${worstP95.toFixed(3)} ms  ${word(gates.latencyP95)}`);
console.log(`2 MiB p95 <= ${GATE_MS} ms (worst cold trial, ${PACED_GAP_MS} ms idle gaps): ${pacedP95.toFixed(3)} ms  ${word(gates.latencyP95Paced)}`);
console.log(`(informational) every cold 2 MiB read <= ${GATE_MS} ms, max: ${coldMax.toFixed(3)} ms  ${word(gates.coldMax)}`);
console.log(`integrity: ${checks.length} reads checked against disk, ${mismatches} mismatches  ${word(gates.integrity)}`);
console.log(`cold passes started <1% resident (max ${(maxResident * 100).toFixed(2)}%)  ${word(gates.coldness)}`);
const ok = ['throughput', 'latencyP95', 'latencyP95Paced', 'integrity', 'coldness'].every((k) => gates[k].pass);
console.log(`SPIKE E: ${ok ? 'PASS' : 'FAIL'}`);

fs.mkdirSync(path.join(here, 'results'), { recursive: true });
fs.writeFileSync(
  path.join(here, 'results', 'raw.json'),
  JSON.stringify({
    date: new Date().toISOString(),
    host: { cpu: os.cpus()[0].model, memBytes: os.totalmem(), release: os.release(), node: process.version },
    chrome: version,
    fileSize: size,
    config: { TRIALS, SIZE, RANDOM_COUNT, PACED_COUNT, PACED_GAP_MS },
    gates,
    strategies,
    pass: ok,
    phases,
  }),
);
process.exitCode = ok ? 0 : 1;
