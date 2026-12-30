import { Worker, isMainThread, parentPort } from 'node:worker_threads';
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { runSpikeB } from './bench.mjs';

const at = (p) => new URL(p, import.meta.url);
if (isMainThread) {
  const w = new Worker(at('./node-main.mjs'));
  w.on('message', (result) => {
    writeFileSync(at('./results/node.json'), JSON.stringify({ env: `node ${process.version}`, ...result }, null, 1));
    w.terminate();
  });
  w.on('error', (e) => { console.error(e); process.exit(1); });
} else {
  parentPort.postMessage(await runSpikeB({
    wasm: readFileSync(at('../a/target/interp.wasm')),
    guest: readFileSync(at('../a/target/guest/guest.bin')),
    ref: JSON.parse(readFileSync(at('../a/results/reference.json'))),
    sha256: async (b) => createHash('sha256').update(b).digest('hex'),
  }));
}
