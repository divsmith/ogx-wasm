import { PAGES, SRC_OFF, SRC_BYTES } from './shared.js';

window.runSpike = async (cfg) => {
  const memory = new WebAssembly.Memory({ initial: PAGES, maximum: PAGES, shared: true });
  // Synthetic, position-dependent source data (xorshift32).
  const src = new Uint32Array(memory.buffer, SRC_OFF, SRC_BYTES / 4);
  let x = 0x12345678;
  for (let i = 0; i < src.length; i++) { x ^= x << 13; x ^= x >>> 17; x ^= x << 5; src[i] = x; }
  const ctrl = new SharedArrayBuffer(64);
  const stamps = new SharedArrayBuffer(64);
  const channel = new MessageChannel();
  const renderer = new Worker('./renderer.js', { type: 'module' });
  const machine = new Worker('./machine.js', { type: 'module' });
  const call = (w, msg, transfer = []) => new Promise((resolve, reject) => {
    w.onmessage = (e) => (e.data.error ? reject(new Error(e.data.error)) : resolve(e.data.result));
    w.onerror = (e) => reject(new Error(`worker error: ${e.message}`));
    w.postMessage(msg, transfer);
  });
  const out = { crossOriginIsolated, userAgent: navigator.userAgent };
  out.adapter = await call(renderer, { cmd: 'init', memory, ctrl, stamps, port: channel.port1 }, [channel.port1]);
  await call(machine, { cmd: 'init', memory, ctrl, stamps, port: channel.port2 }, [channel.port2]);
  out.uploads = await call(renderer, { cmd: 'uploads', cfg });
  await call(renderer, { cmd: 'serveReadbacks' });
  out.readback = await call(machine, { cmd: 'readback', cfg: { ...cfg, hasMapSync: out.adapter.hasMapSync } });
  out.rendererErrors = await call(renderer, { cmd: 'errors' });
  renderer.terminate(); machine.terminate();
  return out;
};
window.ready = true;
