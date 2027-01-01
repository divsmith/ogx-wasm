// Runs the G-GEOM comparison in headless Chrome and writes results/.
// usage: node run.mjs [--only <text in the scene name>] [--pictures <dir>] [--perf-only | --no-perf]
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.join(here, '..');
const require = createRequire(path.join(here, '../../package.json'));
const puppeteer = (await import(require.resolve('puppeteer'))).default;
const CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const arg = (n) => { const i = process.argv.indexOf(n); return i < 0 ? null : process.argv[i + 1] ?? ''; };
const only = arg('--only');
const pictures = arg('--pictures');

const TYPES = { '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.html': 'text/html' };
const server = http.createServer((req, res) => {
  const file = path.join(root, decodeURIComponent(new URL(req.url, 'http://x').pathname));
  if (!file.startsWith(root + path.sep) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) return void res.writeHead(404).end();
  res.writeHead(200, { 'content-type': TYPES[path.extname(file)] || 'application/octet-stream' });
  fs.createReadStream(file).pipe(res);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, protocolTimeout: 180000,
  args: ['--enable-unsafe-webgpu', '--enable-gpu', '--use-angle=metal', '--enable-webgpu-developer-features'] });

const write = (name, data) => fs.writeFileSync(path.join(here, 'results', name), `${JSON.stringify(data, null, 1)}\n`);
const sum = (rows, k) => rows.reduce((a, r) => a + r[k], 0);
const pct = (a, b) => `${((100 * a) / b).toFixed(4)} %`;
let failed = false;
try {
  const page = await browser.newPage();
  page.on('pageerror', (e) => { failed = true; console.error('pageerror', e.message); });
  page.on('console', (m) => m.type() === 'error' && console.error('page:', m.text()));
  await page.goto(`http://127.0.0.1:${server.address().port}/g-geom/web/index.html`);
  await page.waitForFunction('window.ready', { timeout: 8000 });
  const info = await page.evaluate(() => window.start());
  const env = { chrome: await browser.version(), gpu: info.gpu, reference: info.reference };
  console.log(JSON.stringify(env));
  fs.mkdirSync(path.join(here, 'results'), { recursive: true });

  if (!process.argv.includes('--perf-only')) {
    const rows = [];
    if (process.argv.includes('--plain')) await page.evaluate(() => window.setKeep(false));
    if (arg('--strict') !== null) await page.evaluate((on) => window.setStrict(on), arg('--strict') === 'on');
    if (process.argv.includes('--features')) console.log(info.features.join(' '));
    await page.evaluate((on) => window.useGlVertices(on), process.argv.includes('--gl-vertices'));
    for (const [i, name] of info.scenes.entries()) {
      if (only && !name.includes(only)) continue;
      try {
        rows.push(await page.evaluate((k) => window.scene(k), i));
      } catch (e) {
        failed = true;
        console.log(`ERROR ${name}: ${e.message.slice(0, 600)}`);
      }
      if (process.argv.includes('--vertices')) console.log(JSON.stringify(await page.evaluate((k) => window.vertices(k), i)));
      if (pictures) {
        fs.mkdirSync(pictures, { recursive: true });
        fs.writeFileSync(path.join(pictures, `${name}.png`), Buffer.from(await page.evaluate((k) => window.picture(k), i), 'base64'));
      }
    }
    if (process.argv.includes('--rows')) for (const r of rows) console.log(r.name.padEnd(52), 'same', pct(r.depthSame, r.both), 'one', r.depthOne, 'more', r.depthMore, 'max', r.depthMax, JSON.stringify(r.examples[0] ?? ''));
    if (!only) write('scenes.json', { env, rows });
    const kind = (r) => (['points', 'lines', 'line_loop', 'line_strip'].includes(r.prim) ? 'line/point' : r.poly === 'fill' ? 'fill' : 'line/point');
    for (const [label, pick] of [['fill', (r) => kind(r) === 'fill'], ['line/point', (r) => kind(r) !== 'fill']]) {
      for (const group of ['grid', 'clip', 'overlap', 'coincident', 'ALL']) {
        const g = rows.filter((r) => pick(r) && (group === 'ALL' || r.group === group));
        if (!g.length) continue;
        const both = sum(g, 'both');
        const flat = g.filter((r) => !r.smooth);
        const smooth = g.filter((r) => r.smooth);
        console.log(`${label} ${group}: ${g.length} scenes, ${sum(g, 'covered')} px
  coverage differs ${pct(sum(g, 'onlyWeb') + sum(g, 'onlyGl'), sum(g, 'covered'))} (worst scene ${Math.max(...g.map((r) => (100 * (r.onlyWeb + r.onlyGl)) / Math.max(1, r.covered))).toFixed(4)} %), over 1 px away: ${sum(g, 'farWeb')} web, ${sum(g, 'farGl')} gl
  depth same ${pct(sum(g, 'depthSame'), both)}, off by 1: ${sum(g, 'depthOne')}, more: ${sum(g, 'depthMore')} (max ${Math.max(...g.map((r) => r.depthMax))})
  flat colour differs ${sum(flat, 'colourOne') + sum(flat, 'colourMore')} of ${sum(flat, 'both')}; smooth off by 1: ${sum(smooth, 'colourOne')}, more: ${sum(smooth, 'colourMore')} of ${sum(smooth, 'both')}
  EQUAL pass misses ${sum(g, 'equalMissing')} (OpenGL: ${sum(g, 'equalMissingGl')})`);
      }
    }
  }
  if (!process.argv.includes('--no-perf') && !only) {
    const runs = [];
    for (let i = 0; i < Number(arg('--runs') || 1); i++) {
      const perf = await page.evaluate(() => window.perf());
      runs.push(perf);
      console.log(Object.entries(perf).filter(([, v]) => v.gpuMs).map(([k, v]) => `${k} p50 ${v.gpuMs.p50} p95 ${v.gpuMs.p95}`).join(' | '));
    }
    const pooled = {};
    for (const k of Object.keys(runs[0]).filter((n) => runs[0][n].gpuMs)) {
      const all = runs.flatMap((r) => r[k].series).sort((a, b) => a - b);
      const q = (p) => all[Math.ceil(p * all.length) - 1];
      pooled[k] = { frames: all.length, p50: q(0.5), p95: q(0.95), max: all.at(-1), runsOver4ms: runs.filter((r) => r[k].gpuMs.p95 > 4).length };
      for (const r of runs) delete r[k].series;
    }
    console.log('pooled', JSON.stringify(pooled, null, 1));
    write('perf.json', { env, pooled, runs });
  }
} finally {
  await browser.close();
  server.close();
}
process.exit(failed ? 1 : 0);
