// One tiny worker API over Node worker_threads and browser dedicated workers.
export async function spawnWorker(url) {
  if (globalThis.process?.versions?.node) {
    const { Worker } = await import('node:worker_threads');
    const w = new Worker(url);
    return { post: (m) => w.postMessage(m), on: (fn) => { w.on('message', fn); w.on('error', (e) => fn({ error: String(e.stack) })); }, terminate: () => w.terminate() };
  }
  const w = new Worker(url, { type: 'module' });
  return { post: (m) => w.postMessage(m), on: (fn) => { w.onmessage = (e) => fn(e.data); w.onerror = (e) => fn({ error: e.message }); }, terminate: () => w.terminate() };
}

export async function parent() {
  if (globalThis.process?.versions?.node) {
    const { parentPort } = await import('node:worker_threads');
    return { post: (m) => parentPort.postMessage(m), on: (fn) => parentPort.on('message', fn) };
  }
  return { post: (m) => self.postMessage(m), on: (fn) => { self.onmessage = (e) => fn(e.data); } };
}
