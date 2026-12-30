const result = {
  href: location.href,
  origin: location.origin,
  isSecureContext: window.isSecureContext,
  crossOriginIsolated: window.crossOriginIsolated,
  typeofSharedArrayBuffer: typeof SharedArrayBuffer,
  canConstructSAB: (() => {
    try {
      const sab = new SharedArrayBuffer(16);
      return sab.byteLength === 16;
    } catch (e) {
      return `${e.name}: ${e.message}`;
    }
  })(),
  typeofAtomicsWait: typeof Atomics.wait,
  typeofAtomicsWaitAsync: typeof Atomics.waitAsync,
  sabViaPostMessageToWorker: null,
  worker: null,
  crossOriginEmbedderPolicy: null,
  coepReported: null,
};
if ('crossOriginEmbedderPolicy' in window) {
  result.coepReported = window.crossOriginEmbedderPolicy;
}

// Worker + SAB + WASM threads feature detection.
async function workerChecks() {
  if (typeof Worker !== 'function') return { error: 'no Worker' };
  const src = `
    self.onmessage = (e) => {
      const { sab } = e.data;
      const view = new Int32Array(sab);
      const out = { sabInWorker: sab instanceof SharedArrayBuffer, byteLength: sab.byteLength };
      // Test Atomics.wait in worker: another worker notifies after 20ms.
      const w2 = new Worker(URL.createObjectURL(new Blob([
        'setTimeout(() => { const v = new Int32Array(self.sab); Atomics.store(v, 0, 42); Atomics.notify(v, 0); }, 20);'
      ], { type: 'text/javascript' })));
      v0: {
        Atomics.store(view, 0, 0);
        const t0 = performance.now();
        const r = Atomics.wait(view, 0, 0, 2000);
        out.atomicsWaitInWorker = { result: r, waitedMs: +(performance.now() - t0).toFixed(2), value: Atomics.load(view, 0) };
      }
      out.wasmThreads = (() => {
        try { return WebAssembly.validate(new Uint8Array([0,97,115,109,1,0,0,0])); } catch (e) { return String(e); }
      })();
      out.wasmMemoryShared = (() => {
        try { const m = new WebAssembly.Memory({ initial: 1, maximum: 2, shared: true }); return m.buffer instanceof SharedArrayBuffer; } catch (e) { return e.name + ': ' + e.message; }
      })();
      postMessage(out);
    };
  `;
  const w = new Worker(URL.createObjectURL(new Blob([src], { type: 'text/javascript' })));
  let sab;
  try { sab = new SharedArrayBuffer(64); } catch (e) { return { error: `${e.name}: ${e.message}` }; }
  const res = await new Promise((resolve) => {
    w.onmessage = (e) => resolve(e.data);
    w.postMessage({ sab });
    setTimeout(() => resolve({ error: 'worker timeout' }), 5000);
  });
  w.terminate();
  return res;
}

result.worker = await workerChecks();
window.__result = result;
document.getElementById('out').textContent = JSON.stringify(result, null, 2);
window.__done = true;
