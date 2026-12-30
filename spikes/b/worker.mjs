import { runSpikeB } from './bench.mjs';

const bytes = async (u) => new Uint8Array(await (await fetch(u)).arrayBuffer());
try {
  if (!crossOriginIsolated) throw new Error('not cross-origin isolated');
  const result = await runSpikeB({
    wasm: await bytes('../a/target/interp.wasm'),
    guest: await bytes('../a/target/guest/guest.bin'),
    ref: await (await fetch('../a/results/reference.json')).json(),
    sha256: async (b) => Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', b)), (x) => x.toString(16).padStart(2, '0')).join(''),
  });
  result.crossOriginIsolated = true;
  postMessage({ result });
} catch (e) {
  postMessage({ error: String(e.stack || e) });
}
