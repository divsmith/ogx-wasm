// Spike D runner: COOP/COEP static server + system Chrome via Puppeteer.
import puppeteer from 'puppeteer';
import { createServer } from 'node:http';
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { loadavg, cpus, release } from 'node:os';
import { fileURLToPath } from 'node:url';
import { extname, basename } from 'node:path';

const CHROME = process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const pub = fileURLToPath(new URL('./public/', import.meta.url));
const results = fileURLToPath(new URL('./results/', import.meta.url));
await mkdir(results, { recursive: true });

const server = createServer(async (req, res) => {
  const name = basename(new URL(req.url, 'http://x').pathname) || 'index.html';
  try {
    const body = await readFile(pub + name);
    res.writeHead(200, {
      'Content-Type': extname(name) === '.js' ? 'text/javascript' : 'text/html',
      'Cross-Origin-Opener-Policy': 'same-origin',
      'Cross-Origin-Embedder-Policy': 'require-corp',
      'Cache-Control': 'no-store',
    });
    res.end(body);
  } catch { res.writeHead(404); res.end(); }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const url = `http://127.0.0.1:${server.address().port}/index.html`;

const METAL = ['--enable-unsafe-webgpu', '--use-angle=metal'];
const configs = [
  { name: 'headless-metal', headless: true, flags: METAL, primary: true },
  { name: 'headless-default', headless: true, flags: [] },
  // Experimental synchronous mapping: informational only, never used for the gate.
  { name: 'headless-metal-mapsync', headless: true, flags: [...METAL, '--enable-features=WebGPUMapSyncOnWorkers'] },
];
if (process.env.HEADED !== '0') configs.push({ name: 'headed-metal', headless: false, flags: METAL });

const only = process.env.ONLY;
const cfg = {
  chunks: [4096, 65536, 262144, 1048576, 4194304, 16777216],
  bcSizes: [64, 256, 1024],
  uploadSamples: 100, uploadWarmup: 5, singleSamples: 200,
  readbackSamples: 1000,
};

const pct = (a, p) => { const s = [...a].sort((x, y) => x - y); return s[Math.min(s.length - 1, Math.ceil((p / 100) * s.length) - 1)]; };
const stats = (a) => ({ n: a.length, p50: pct(a, 50), p95: pct(a, 95), p99: pct(a, 99), max: Math.max(...a) });
const f = (v, d = 2) => v.toFixed(d).padStart(8);
const mbs = (bytes, ms) => bytes / 1e6 / (ms / 1e3); // decimal MB/s (the stricter unit is MiB/s; margin reported)

const lines = [];
const say = (s = '') => { console.log(s); lines.push(s); };
let primaryGates = null;

say(`Spike D — ${new Date().toISOString()}  node ${process.version}  darwin ${release()}  ${cpus()[0].model}`);
say(`load average at start: ${loadavg().map((v) => v.toFixed(2)).join(' ')}`);

try {
  for (const c of configs.filter((k) => !only || k.name === only)) {
    say(`\n=== ${c.name}  headless=${c.headless}  flags=${JSON.stringify(c.flags)}`);
    let browser;
    try {
      browser = await puppeteer.launch({
        executablePath: CHROME, headless: c.headless, protocolTimeout: 900_000,
        args: ['--no-first-run', '--no-default-browser-check', ...c.flags],
      });
      const page = await browser.newPage();
      const pageErrors = [];
      page.on('pageerror', (e) => pageErrors.push(String(e)));
      await page.goto(url);
      await page.waitForFunction('window.ready === true');
      const r = await page.evaluate((k) => window.runSpike(k), cfg);
      const version = await browser.version();
      say(`browser ${version}  crossOriginIsolated=${r.crossOriginIsolated}`);
      say(`adapter vendor=${r.adapter.vendor} architecture=${r.adapter.architecture} device="${r.adapter.device}" description="${r.adapter.description}" isFallbackAdapter=${r.adapter.isFallbackAdapter} mapSync=${r.adapter.hasMapSync}`);

      say('\nUploads: 16 MiB per batch, timed to onSubmittedWorkDone. MB = 10^6 bytes.');
      say('kind            source      chunk B  |  batch ms p50      p95      p99      max | MB/s@p50 @p95   @max | 1-write ms p50      p95      p99      max | bad');
      for (const u of r.uploads) {
        u.batch = stats(u.batchMs); u.single = stats(u.singleMs);
        u.mbs = { p50: mbs(u.bytesPerBatch, u.batch.p50), p95: mbs(u.bytesPerBatch, u.batch.p95), max: mbs(u.bytesPerBatch, u.batch.max) };
        say(`${u.kind.padEnd(15)} ${u.source.padEnd(10)} ${String(u.chunk).padStart(9)} |          ${f(u.batch.p50)} ${f(u.batch.p95)} ${f(u.batch.p99)} ${f(u.batch.max)} | ${f(u.mbs.p50, 0)} ${f(u.mbs.p95, 0)} ${f(u.mbs.max, 0)} |       ${f(u.single.p50)} ${f(u.single.p95)} ${f(u.single.p99)} ${f(u.single.max)} | ${u.mismatches}`);
      }

      say('\nReadback 640x480 RGBA8 (1,228,800 B): machine-worker wall time from request to Atomics.wait return.');
      say('series                                                        n  |   p50 ms   p95 ms   p99 ms   max ms | >4ms | bad frames');
      for (const s of r.readback.series) {
        s.stats = stats(s.ms);
        s.over4 = s.ms.filter((v) => v > 4).length;
        say(`${s.name.padEnd(60)} ${String(s.stats.n).padStart(4)} | ${f(s.stats.p50)} ${f(s.stats.p95)} ${f(s.stats.p99)} ${f(s.stats.max)} | ${String(s.over4).padStart(4)} | ${s.badFrames}`);
      }
      say('\nBreakdown p50/p95 ms: request->renderer awake | encode+submit | submit->mapAsync resolved | copy to SAB | notify->machine awake');
      for (const s of r.readback.series) {
        s.parts = [0, 1, 2, 3, 4].map((i) => stats(s.breakdown.map((b) => b[i])));
        say(`${s.name.padEnd(60)} ${s.parts.map((p) => `${p.p50.toFixed(2)}/${p.p95.toFixed(2)}`.padStart(11)).join(' | ')}`);
      }
      say(`verifier rejects stale frame: ${r.readback.verifierRejectsStale}`);
      say(`renderer errors: ${r.rendererErrors.length}  page errors: ${pageErrors.length}`);

      const gated = r.uploads.filter((u) => u.source === 'shared');
      const rb = r.readback.series.filter((s) => /^render\+readback (back-to-back|paced 16ms)$/.test(s.name));
      const clean = r.uploads.every((u) => u.mismatches === 0) && r.readback.series.every((s) => s.badFrames === 0)
        && r.readback.verifierRejectsStale && r.rendererErrors.length === 0 && pageErrors.length === 0
        && r.adapter.isFallbackAdapter !== true;
      const g = {
        content: clean,
        uploadP95: Math.min(...gated.map((u) => u.mbs.p95)),
        uploadWorst: Math.min(...gated.map((u) => u.mbs.max)),
        readbackP95: Math.max(...rb.map((s) => s.stats.p95)),
        readbackP99: Math.max(...rb.map((s) => s.stats.p99)),
        readbackMax: Math.max(...rb.map((s) => s.stats.max)),
      };
      const pf = (b) => (b ? 'PASS' : 'FAIL');
      say(`\n[${c.name}] content/adapter checks: ${pf(clean)}`);
      say(`[${c.name}] GATE upload >= 300 MB/s (slowest case, p95 batch time): ${g.uploadP95.toFixed(0)} MB/s  ${pf(clean && g.uploadP95 >= 300)}   [stricter, worst single batch: ${g.uploadWorst.toFixed(0)} MB/s ${pf(g.uploadWorst >= 300)}]`);
      say(`[${c.name}] GATE readback <= 4 ms (render+readback, p95, back-to-back and paced): ${g.readbackP95.toFixed(2)} ms  ${pf(clean && g.readbackP95 <= 4)}   [stricter p99: ${g.readbackP99.toFixed(2)} ${pf(g.readbackP99 <= 4)}; max: ${g.readbackMax.toFixed(2)} ${pf(g.readbackMax <= 4)}]`);
      if (c.primary) primaryGates = { upload: clean && g.uploadP95 >= 300, readback: clean && g.readbackP95 <= 4, ...g };
      await writeFile(`${results}${c.name}.json`, JSON.stringify({ config: c, cfg, browser: version, loadavg: loadavg(), gates: g, pageErrors, ...r }));
    } catch (e) {
      say(`[${c.name}] ERROR: ${e.message}`);
    } finally {
      await browser?.close();
    }
  }
} finally {
  server.close();
}
const ok = primaryGates?.upload && primaryGates?.readback;
say(`\nload average at end: ${loadavg().map((v) => v.toFixed(2)).join(' ')}`);
say(`SPIKE D (primary config headless-metal): upload ${primaryGates?.upload ? 'PASS' : 'FAIL'}, readback ${primaryGates?.readback ? 'PASS' : 'FAIL'} => ${ok ? 'PASS' : 'FAIL'}`);
await writeFile(`${results}summary.txt`, lines.join('\n') + '\n');
process.exit(ok ? 0 : 1);
