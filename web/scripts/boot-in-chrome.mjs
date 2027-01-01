#!/usr/bin/env node
// Boot the built app (npm run build) in Chrome with your own files.
//
//   node web/scripts/boot-in-chrome.mjs --mcpx F --bios F [--hdd F] [--disc F]
//        [--eeprom F] [--query 'cpi=8&limit=1000000000'] [--serial OUT] [--headed]
//
// Prints the report when the machine stops; give a limit, or it never does.
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import puppeteer from 'puppeteer';

const file = { type: 'string' };
const { values: args } = parseArgs({
  options: {
    mcpx: file, bios: file, hdd: file, disc: file, eeprom: file,
    query: { type: 'string', default: '' },
    serial: { type: 'string' },
    headed: { type: 'boolean', default: false },
  },
});
const port = 44_000 + Math.floor(Math.random() * 2000);
const server = spawn(process.execPath, [fileURLToPath(new URL('serve-static.mjs', import.meta.url))], {
  env: { ...process.env, PORT: String(port), HOST: '127.0.0.1' },
  stdio: ['ignore', 'pipe', 'inherit'],
});
const exited = new Promise((_, reject) => {
  server.once('exit', (code) => reject(new Error(`server exited (${code})`)));
});
exited.catch(() => {});
let browser;
try {
  await Promise.race([new Promise((resolve) => server.stdout.once('data', resolve)), exited]);
  browser = await puppeteer.launch({
    executablePath: process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    headless: !args.headed,
    protocolTimeout: 600_000,
  });
  const page = await browser.newPage();
  page.on('console', (m) => console.error('[chrome]', m.text()));
  page.on('pageerror', (e) => console.error('[page error]', e.message));
  await page.goto(`http://127.0.0.1:${port}/?pace=0&${args.query}`);
  for (const name of ['mcpx', 'bios', 'hdd', 'disc', 'eeprom']) {
    if (args[name]) await (await page.$(`input[name=${name}]`)).uploadFile(args[name]);
  }
  const result = await page.evaluate(() => new Promise((resolve, reject) => {
    window.addEventListener('machine-stopped', (e) => resolve(e.detail));
    const state = document.querySelector('#state');
    new MutationObserver(() => {
      if (state.dataset.state === 'error') reject(new Error(state.textContent));
    }).observe(state, { attributes: true });
    document.querySelector('#boot').requestSubmit();
  }));
  console.log(await browser.version(), args.headed ? 'headed' : 'headless');
  console.log(result.report.trimEnd());
  const mips = result.instructions / result.seconds / 1e6;
  console.log(`host seconds: ${result.seconds.toFixed(2)} (${mips.toFixed(1)} MIPS)`);
  console.log(`hard disk image: ${result.hddReads} reads, ${result.hddMs.toFixed(1)} ms in total`);
  const waits = result.discFetchMs.sort((a, b) => a - b);
  if (waits.length) {
    const at = (q) => waits[Math.floor((waits.length - 1) * q)].toFixed(2);
    console.log(`browser disc fetches: ${waits.length}; ms: p50 ${at(0.5)} p95 ${at(0.95)} max ${at(1)}`);
  }
  if (args.serial) await writeFile(args.serial, result.serial);
} finally {
  await browser?.close();
  server.kill();
}
// A helper process of Chrome can outlive it and keep a socket of ours open.
process.exit();
