// Runs the WebGPU capability page in headless Chrome under several flag sets.
// Usage: node spikes/research-browser/scripts/probe-webgpu-capability.mjs
import puppeteer from 'puppeteer';
import { mkdir, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { startServer } from '../lib/server.mjs';

const CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const resultsDir = fileURLToPath(new URL('../results/', import.meta.url));
await mkdir(resultsDir, { recursive: true });

const flagSets = {
  'default': [],
  'unsafe-webgpu': ['--enable-unsafe-webgpu'],
  'unsafe-webgpu+angle-metal': ['--enable-unsafe-webgpu', '--use-angle=metal'],
  'unsafe-webgpu+angle-metal+ignore-blocklist': ['--enable-unsafe-webgpu', '--use-angle=metal', '--ignore-gpu-blocklist'],
};

const server = await startServer();
const all = { chrome: null, node: process.version, server: server.base, runs: {} };
try {
  const versionBrowser = await puppeteer.launch({
    executablePath: CHROME, headless: true, args: ['--no-first-run', '--no-default-browser-check'],
  });
  all.chrome = await versionBrowser.version();
  await versionBrowser.close();

  for (const [name, flags] of Object.entries(flagSets)) {
    const browser = await puppeteer.launch({
      executablePath: CHROME,
      headless: true,
      args: ['--no-first-run', '--no-default-browser-check', ...flags],
    });
    const page = await browser.newPage();
    const pageErrors = [];
    page.on('pageerror', (e) => pageErrors.push(String(e)));
    page.on('console', (m) => { if (m.type() === 'error') pageErrors.push(`console: ${m.text()}`); });
    await page.goto(`${server.base}/iso/webgpu.html`, { waitUntil: 'load', timeout: 30_000 });
    try {
      await page.waitForFunction('window.__done === true', { timeout: 30_000 });
    } catch (e) {
      pageErrors.push(`waitForFunction timeout: ${e.message}`);
    }
    const result = await page.evaluate(() => window.__result ?? null);
    const run = { flags, headless: 'new (puppeteer headless:true)', pageErrors, result, browserVersion: await browser.version() };
    all.runs[name] = run;
    await writeFile(`${resultsDir}webgpu-capability-${name}.json`, JSON.stringify(run, null, 2));
    const hp = result?.['adapter_high-performance'];
    console.log(`\n[${name}] flags=${JSON.stringify(flags)}`);
    if (result) {
      console.log(`  hasNavigatorGpu=${result.hasNavigatorGpu} errors=${JSON.stringify(result.webgpuErrors)}`);
      if (hp) {
        console.log(`  adapter.info=${JSON.stringify(hp.info)}`);
        console.log(`  features=${JSON.stringify(hp.features)}`);
        console.log(`  preferredFormat=${result.preferredCanvasFormat}`);
      }
    }
    if (pageErrors.length) console.log(`  pageErrors=${JSON.stringify(pageErrors.slice(0, 5))}`);
    await browser.close();
  }
  await writeFile(`${resultsDir}webgpu-capability-all.json`, JSON.stringify(all, null, 2));
} finally {
  await server.close();
}
