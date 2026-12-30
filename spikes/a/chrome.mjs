// Serves spikes/ with COOP/COEP and runs a module worker in headless system Chrome.
// Usage (also from spike B): runInChrome('/a/worker.mjs') -> worker's result.
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { extname, join, normalize } from 'node:path';
import puppeteer from 'puppeteer';

const ROOT = fileURLToPath(new URL('..', import.meta.url));
const TYPES = { '.mjs': 'text/javascript', '.json': 'application/json', '.wasm': 'application/wasm', '.html': 'text/html' };
const CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

export async function runInChrome(workerPath) {
  const server = createServer(async (req, res) => {
    const headers = { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp', 'Cache-Control': 'no-store' };
    const path = normalize(new URL(req.url, 'http://x').pathname);
    if (path === '/') { res.writeHead(200, { ...headers, 'Content-Type': 'text/html' }); return res.end('<!doctype html><title>spike</title>'); }
    try {
      const body = await readFile(join(ROOT, path));
      res.writeHead(200, { ...headers, 'Content-Type': TYPES[extname(path)] ?? 'application/octet-stream' });
      res.end(body);
    } catch { res.writeHead(404, headers); res.end(); }
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, protocolTimeout: 1_800_000 });
  try {
    const page = await browser.newPage();
    page.on('console', (m) => console.log('[chrome]', m.text()));
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    const result = await page.evaluate((p) => new Promise((resolve, reject) => {
      const w = new Worker(p, { type: 'module' });
      w.onmessage = (e) => (e.data.error ? reject(new Error(e.data.error)) : resolve(e.data.result));
      w.onerror = (e) => reject(new Error(e.message || 'worker load error'));
    }), workerPath);
    return { env: `${await browser.version()} (headless)`, ...result };
  } finally {
    await browser.close();
    server.close();
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const result = await runInChrome('/a/worker.mjs');
  writeFileSync(new URL('./results/chrome.json', import.meta.url), JSON.stringify(result, null, 1));
}
