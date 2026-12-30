// OPFS / File System Access / AudioWorklet / Gamepad / shared-view probes.
// Synthetic data only; uses throwaway Chrome profiles under os.tmpdir() (removed after).
import puppeteer from 'puppeteer';
import { mkdtemp, rm, writeFile, mkdir } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { tmpdir, loadavg } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { startServer } from '../lib/server.mjs';

const CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const out = fileURLToPath(new URL('../results/', import.meta.url));
await mkdir(out, { recursive: true });
const server = await startServer();
const modes = process.env.HEADED === '0' ? ['headless'] : ['headless', 'headed'];

try {
  for (const mode of modes) {
    const profile = await mkdtemp(join(tmpdir(), 'xemu-probe-'));
    const launch = () => puppeteer.launch({
      executablePath: CHROME, headless: mode === 'headless', userDataDir: profile, protocolTimeout: 900_000,
      args: ['--no-first-run', '--no-default-browser-check', '--autoplay-policy=no-user-gesture-required'],
    });
    const res = { mode, loadavg: loadavg() };
    try {
      let browser = await launch();
      res.browser = await browser.version();
      let page = await browser.newPage();
      await page.goto(`${server.base}/iso/platform.html`);
      await page.waitForFunction('window.ready === true');
      console.log(mode, 'platform probes…');
      res.platform = await page.evaluate(() => window.run());
      console.log(mode, 'persist…');
      res.persist = await page.evaluate(() => Promise.race([window.persist(), new Promise((r) => setTimeout(() => r('no answer in 10s (permission prompt?)'), 10000))]));
      console.log(mode, 'OPFS…');
      res.opfs = await page.evaluate(() => window.opfs('run'));
      await browser.close();
      // persistence across a browser restart with the same profile
      browser = await launch();
      page = await browser.newPage();
      await page.goto(`${server.base}/iso/platform.html`);
      await page.waitForFunction('window.ready === true');
      res.markerAfterRestart = await page.evaluate(() => window.opfs('marker'));
      await browser.close();
      res.profileDiskKiB = Number(execFileSync('du', ['-sk', profile]).toString().split('\t')[0]);
    } finally {
      await rm(profile, { recursive: true, force: true });
    }
    await writeFile(join(out, `platform-${mode}.json`), JSON.stringify(res, null, 1));
  }
} finally {
  await server.close();
}
