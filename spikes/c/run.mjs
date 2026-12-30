// Drives the measurement in headless Chrome and writes results/.
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { RULES } from './web/rewrite.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const require = createRequire(path.join(here, '../../package.json'));
const puppeteer = (await import(require.resolve('puppeteer'))).default;
const CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const GATE_MS = 50;
const ITER = Number(process.env.ITER || 7);

const manifest = JSON.parse(fs.readFileSync(path.join(here, 'testdata/manifest.json')));
const source = (s) => fs.readFileSync(path.join(here, 'testdata', s.file), 'utf8');
const byName = Object.fromEntries(manifest.map((s) => [s.name, s]));
const results = path.join(here, 'results');
const dump = path.join(here, 'target/dump');
fs.rmSync(dump, { recursive: true, force: true });

const TYPES = { '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.html': 'text/html' };
const server = http.createServer((req, res) => {
  const file = path.join(here, decodeURIComponent(new URL(req.url, 'http://x').pathname));
  if (!file.startsWith(here + path.sep) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
    res.writeHead(404).end();
    return;
  }
  res.writeHead(200, { 'content-type': TYPES[path.extname(file)] || 'text/plain', 'cache-control': 'max-age=3600' });
  fs.createReadStream(file).pipe(res);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const url = `http://127.0.0.1:${server.address().port}/web/index.html`;

const browser = await puppeteer.launch({
  executablePath: CHROME, headless: true, protocolTimeout: 600000,
  args: ['--enable-unsafe-webgpu', '--enable-gpu', '--use-angle=metal'],
});

const stats = (a) => {
  const s = [...a].sort((x, y) => x - y);
  const q = (p) => s[Math.min(s.length - 1, Math.ceil(p * s.length) - 1)];
  return s.length ? { n: s.length, p50: +q(0.5).toFixed(2), p95: +q(0.95).toFixed(2), max: +s.at(-1).toFixed(2) } : { n: 0 };
};
const save = (dir, name, ext, data) => {
  fs.mkdirSync(path.join(dump, dir), { recursive: true });
  fs.writeFileSync(path.join(dump, dir, `${name}.${ext}`), data);
};

try {
  const page = await browser.newPage();
  page.on('pageerror', (e) => console.error('pageerror', e.message));
  page.on('console', (m) => m.type() === 'error' && console.error('console', m.text()));
  await page.goto(url);
  await page.waitForFunction('window.spikeReady');
  const gpu = await page.evaluate(() => window.initGpu());
  if (!gpu) throw new Error('no WebGPU adapter in headless Chrome: cannot validate');

  // Truly cold: first worker of the session, empty HTTP and code caches.
  const firstEver = await page.evaluate((m) => window.translateCold(m),
    { source: source(byName.ps_max0), stage: 'frag', vk: 1, mode: 'rw' });

  // --- translation + validation, three source modes ------------------------
  const MODES = {
    raw: { mode: 'raw' },
    rw_without_std140: { mode: 'rw', skip: ['std140-arrays'] },
    rw: { mode: 'rw' },
  };
  const rows = [];
  const wgsl = {};
  for (const [label, m] of Object.entries(MODES)) {
    // vk=1: SPIR-V 1.3 (xemu's Vulkan 1.1 branch).
    await page.evaluate((msg) => window.translateWarm(msg, 3),
      { source: source(byName.ps_max0), stage: 'frag', vk: 1, ...m });
    for (const s of manifest) {
      const iter = label === 'rw' ? ITER : 1;
      const r = await page.evaluate((msg, n) => window.translateWarm(msg, n),
        { source: source(s), stage: s.stage, vk: 1, ...m }, iter);
      const row = {
        set: label, name: s.name, stage: s.stage, category: s.category, glslBytes: s.bytes,
        rewrites: r.applied, translated: r.ok, error: r.error?.slice(0, 600) ?? null,
        ms: r.totals, glslangMs: r.glslang, nagaMs: r.naga,
      };
      if (r.ok) {
        row.wgslBytes = r.wgsl.length;
        row.spvBytes = Buffer.from(r.spvB64, 'base64').length;
        save(label, s.name, 'wgsl', r.wgsl);
        save(label, s.name, 'spv', Buffer.from(r.spvB64, 'base64'));
        if (label === 'rw') wgsl[s.name] = r.wgsl;
        const v = await page.evaluate((c) => window.validate(c), r.wgsl);
        row.chromeAccepted = v.errors.length === 0;
        row.moduleMs = +v.ms.toFixed(2);
        if (v.errors.length) row.chromeErrors = v.errors.slice(0, 3);
      }
      rows.push(row);
    }
  }

  // --- SPIR-V 1.6 (xemu's Vulkan 1.3/1.4 branch): success only -------------
  const spv16 = [];
  for (const s of manifest.filter((x) => x.stage !== 'geom')) {
    const r = await page.evaluate((msg) => window.translateWarm(msg, 1),
      { source: source(s), stage: s.stage, vk: 3, mode: 'rw' });
    const v = r.ok ? await page.evaluate((c) => window.validate(c), r.wgsl) : null;
    spv16.push({ name: s.name, ok: r.ok && v.errors.length === 0, error: r.error?.slice(0, 300) ?? v?.errors[0] ?? null });
  }

  // --- pipelines (rewritten set) -------------------------------------------
  const pipes = [];
  const pointVs = await page.evaluate((msg) => window.translateWarm(msg, 1), {
    source: source(byName.ff_basic)
      .replace(/^(#version \d+\n)/, '$1layout(location = 13) out vec2 xePointCoord;\n')
      .replace(/\n}\n$/, '\n  xePointCoord = vec2(0.0);\n}\n'),
    stage: 'vert', vk: 1, mode: 'rw',
  });
  const pipe = async (name, vsName, fsName, vsCode, fsCode) => {
    if (!vsCode || !fsCode) {
      pipes.push({ name, vs: vsName, fs: fsName, ok: false, errors: ['a stage did not translate'] });
      return;
    }
    const r = await page.evaluate((a, b) => window.pipeline(a, b), vsCode, fsCode);
    pipes.push({ name, vs: vsName, fs: fsName, ok: r.ok, ms: r.ms && +r.ms.toFixed(2), errors: r.errors.slice(0, 3) });
  };
  for (const s of manifest) {
    const tail = s.smooth ? '' : '_flat';
    if (s.stage === 'vert') {
      await pipe(s.name, s.name, `ps_basic${tail}`, wgsl[s.name], wgsl[`ps_basic${tail}`]);
    } else if (s.stage === 'frag') {
      const point = wgsl[s.name]?.includes('@location(13)');
      await pipe(s.name, point ? 'ff_basic+pointcoord' : `ff_basic${tail}`, s.name,
        point ? pointVs.wgsl : wgsl[`ff_basic${tail}`], wgsl[s.name]);
    }
  }
  for (const vs of ['ff_max', 'vp_max_paired', 'vp_naninf']) {
    for (const fsn of ['ps_max0', 'ps_max1', 'ps_max2', 'ps_max3']) {
      await pipe(`${vs}+${fsn}`, vs, fsn, wgsl[vs], wgsl[fsn]);
    }
  }

  // --- cold: a fresh worker for every sample -------------------------------
  const cold = [];
  for (const s of manifest.filter((x) => x.stage !== 'geom')) {
    const r = await page.evaluate((msg) => window.translateCold(msg),
      { source: source(s), stage: s.stage, vk: 1, mode: 'rw' });
    cold.push({ name: s.name, ...r });
  }
  // Informational, not the gate: fresh worker that pre-warms itself first.
  const prewarmed = [];
  for (const s of manifest.filter((x) => x.stage !== 'geom')) {
    const r = await page.evaluate((msg) => window.translatePrewarmed(msg),
      { source: source(s), stage: s.stage, vk: 1, mode: 'rw' });
    prewarmed.push({ name: s.name, ...r });
  }

  // --- uniform layout check (native) ---------------------------------------
  const checker = path.join(here, 'target/check/release/uniform-layout-check');
  const layout = {};
  for (const label of ['rw_without_std140', 'rw']) {
    layout[label] = JSON.parse(execFileSync(checker, [path.join(dump, label)], { maxBuffer: 1 << 26 }));
  }

  // --- summary -------------------------------------------------------------
  const size = (f) => fs.statSync(path.join(here, 'target', f)).size;
  const gz = (f) => execFileSync('gzip', ['-9', '-c', path.join(here, 'target', f)], { maxBuffer: 1 << 26 }).length;
  const summary = {
    date: new Date().toISOString(),
    machine: `${os.cpus()[0].model}, ${os.cpus().length} cores, loadavg ${os.loadavg().map((x) => x.toFixed(1))}`,
    chrome: await browser.version(),
    gpu,
    gateMs: GATE_MS,
    warmIterations: ITER,
    rewrites: RULES.map(({ id, why, semantic }) => ({ id, why, semantic })),
    wasm: Object.fromEntries(['glslang.wasm', 'glslang.mjs', 'naga.wasm'].map((f) => [f, { bytes: size(f), gzip9: gz(f) }])),
    firstEverColdCall: firstEver,
    corpus: {},
    sets: {},
  };
  for (const s of manifest) summary.corpus[s.stage] = (summary.corpus[s.stage] || 0) + 1;
  for (const label of Object.keys(MODES)) {
    const set = rows.filter((r) => r.set === label && r.stage !== 'geom');
    summary.sets[label] = {
      vsAndPs: set.length,
      translated: set.filter((r) => r.translated).length,
      chromeAccepted: set.filter((r) => r.chromeAccepted).length,
      failures: countBy(set.filter((r) => !r.translated || !r.chromeAccepted),
        (r) => (r.error ?? r.chromeErrors?.[0] ?? '').replace(/\d+/g, 'N').replace(/Span \{[^}]*\}/g, '').slice(0, 110)),
    };
  }
  const rwRows = rows.filter((r) => r.set === 'rw' && r.stage !== 'geom');
  summary.geometry = {
    total: rows.filter((r) => r.set === 'rw' && r.stage === 'geom').length,
    translated: rows.filter((r) => r.set === 'rw' && r.stage === 'geom' && r.translated).length,
    error: rows.find((r) => r.set === 'rw' && r.stage === 'geom')?.error,
  };
  summary.spirv16 = { total: spv16.length, ok: spv16.filter((r) => r.ok).length, failed: spv16.filter((r) => !r.ok) };
  summary.pipelines = {
    total: pipes.length, ok: pipes.filter((p) => p.ok).length,
    failed: pipes.filter((p) => !p.ok).slice(0, 20), ms: stats(pipes.filter((p) => p.ok).map((p) => p.ms)),
  };
  summary.uniformLayout = layout;
  summary.timingMs = {
    warmAllIterations: stats(rwRows.flatMap((r) => r.ms)),
    warmWorstPerSample: stats(rwRows.map((r) => Math.max(...r.ms))),
    warmGlslang: stats(rwRows.flatMap((r) => r.glslangMs)),
    warmNaga: stats(rwRows.flatMap((r) => r.nagaMs)),
    createShaderModule: stats(rwRows.filter((r) => r.moduleMs !== undefined).map((r) => r.moduleMs)),
    coldWallSpawnInitTranslate: stats(cold.map((c) => c.wallMs)),
    coldModuleInit: stats(cold.map((c) => c.initMs)),
    coldFirstTranslate: stats(cold.map((c) => c.translateMs)),
    prewarmedInit: stats(prewarmed.map((c) => c.initMs)),
    prewarmedFirstTranslate: stats(prewarmed.map((c) => c.translateMs)),
  };
  const slowWarm = rwRows.filter((r) => Math.max(...r.ms) > GATE_MS).map((r) => r.name);
  const slowCold = cold.filter((c) => !(c.wallMs <= GATE_MS)).map((c) => c.name);
  const allOk = rwRows.every((r) => r.translated && r.chromeAccepted);
  const rawSet = summary.sets.raw;
  summary.slowest = [...rwRows].sort((a, b) => Math.max(...b.ms) - Math.max(...a.ms)).slice(0, 5)
    .map((r) => ({ name: r.name, maxMs: +Math.max(...r.ms).toFixed(2), glslBytes: r.glslBytes }));
  summary.gates = {
    unmodifiedXemuText: rawSet.chromeAccepted === rawSet.vsAndPs ? 'PASS' : 'FAIL',
    rewrittenWarm: allOk && slowWarm.length === 0 ? 'PASS' : 'FAIL',
    rewrittenColdFirstCall: allOk && slowCold.length === 0 && cold.every((c) => c.ok) ? 'PASS' : 'FAIL',
    geometryShaders: summary.geometry.translated === summary.geometry.total ? 'PASS' : 'FAIL (known gap: no WebGPU geometry stage)',
    warmOverGate: slowWarm,
    coldOverGate: slowCold.length,
    coldTranslateOnlyOverGate: cold.filter((c) => !(c.translateMs <= GATE_MS)).length,
    prewarmedFirstTranslateOverGate: prewarmed.filter((c) => !(c.translateMs <= GATE_MS)).length,
  };

  fs.writeFileSync(path.join(results, 'summary.json'), JSON.stringify(summary, null, 2) + '\n');
  fs.writeFileSync(path.join(results, 'samples.json'), '[\n' + rows.map((r) => JSON.stringify(r)).join(',\n') + '\n]\n');
  fs.writeFileSync(path.join(results, 'pipelines.json'), '[\n' + pipes.map((r) => JSON.stringify(r)).join(',\n') + '\n]\n');
  fs.writeFileSync(path.join(results, 'cold.json'), '[\n' + cold.map((r) => JSON.stringify(r)).join(',\n') + '\n]\n');
  fs.writeFileSync(path.join(results, 'prewarmed.json'), '[\n' + prewarmed.map((r) => JSON.stringify(r)).join(',\n') + '\n]\n');

  const { rewrites, uniformLayout, spirv16, ...print } = summary;
  print.spirv16 = { total: spirv16.total, ok: spirv16.ok, errors: countBy(spirv16.failed, (f) => f.error) };
  print.uniformLayout = Object.fromEntries(Object.entries(uniformLayout)
    .map(([k, v]) => [k, { checked: v.checked, mismatched: v.mismatched.length }]));
  console.log(JSON.stringify(print, null, 1));
  console.log('\nSpike C gate (<= 50 ms per sample in a worker):');
  for (const k of ['unmodifiedXemuText', 'rewrittenWarm', 'rewrittenColdFirstCall', 'geometryShaders']) {
    console.log(`  ${k}: ${summary.gates[k]}`);
  }
  console.log(`  OVERALL (xemu's text as generated, plus geometry shaders): FAIL`
    .replace('FAIL', summary.gates.unmodifiedXemuText === 'PASS' && summary.gates.geometryShaders === 'PASS'
      && summary.gates.rewrittenColdFirstCall === 'PASS' ? 'PASS' : 'FAIL'));
  for (const [k, label] of [['warmWorstPerSample', 'warm (worst of runs, per sample)'],
    ['coldWallSpawnInitTranslate', 'cold first call (spawn+init+translate)'],
    ['prewarmedFirstTranslate', 'first call in pre-warmed worker (info)']]) {
    const t = summary.timingMs[k];
    console.log(`  ${label}: n=${t.n} p50=${t.p50} p95=${t.p95} max=${t.max} ms`);
  }
} finally {
  await browser.close();
  server.close();
}

function countBy(a, key) {
  const o = {};
  for (const x of a) o[key(x)] = (o[key(x)] || 0) + 1;
  return o;
}
