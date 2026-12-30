const tryIt = async (fn) => { try { return { ok: true, value: await fn() }; } catch (e) { return { ok: false, error: `${e.name}: ${e.message}` }; } };

async function audio() {
  const out = [];
  for (const latencyHint of ['interactive', 'balanced', 'playback', 0]) {
    out.push(await tryIt(async () => {
      const ac = new AudioContext({ latencyHint, sampleRate: 48000 });
      await ac.resume();
      await new Promise((r) => setTimeout(r, 1500));
      const v = {
        latencyHint, state: ac.state, sampleRate: ac.sampleRate, baseLatencyMs: ac.baseLatency * 1000,
        outputLatencyMs: ac.outputLatency === undefined ? null : ac.outputLatency * 1000,
        renderQuantumSize: ac.renderQuantumSize ?? null, outputTimestamp: ac.getOutputTimestamp?.() ?? null,
      };
      if (latencyHint === 'interactive') {
        await ac.audioWorklet.addModule('./audio-worklet.js');
        const sab = new SharedArrayBuffer(64);
        const node = new AudioWorkletNode(ac, 'ring', { outputChannelCount: [2], processorOptions: { sab } });
        node.connect(ac.destination);
        const w = new Worker('./audio-producer.js');
        v.ring = await new Promise((r) => { w.onmessage = (e) => r(e.data); w.postMessage({ sab }); });
        w.terminate();
        v.outputLatencyAfterMs = ac.outputLatency * 1000;
      }
      await ac.close();
      return v;
    }));
  }
  return out;
}

async function files() {
  const idb = () => new Promise((res, rej) => { const q = indexedDB.open('p', 1); q.onupgradeneeded = () => q.result.createObjectStore('s'); q.onsuccess = () => res(q.result); q.onerror = () => rej(q.error); });
  return {
    showOpenFilePicker: typeof window.showOpenFilePicker,
    showSaveFilePicker: typeof window.showSaveFilePicker,
    showDirectoryPicker: typeof window.showDirectoryPicker,
    queryPermission: typeof self.FileSystemHandle?.prototype.queryPermission,
    requestPermission: typeof self.FileSystemHandle?.prototype.requestPermission,
    getAsFileSystemHandle: typeof self.DataTransferItem?.prototype.getAsFileSystemHandle,
    handleInIndexedDB: await tryIt(async () => {
      // OPFS handle as a stand-in: a picker handle cannot be obtained without a user.
      const h = await (await navigator.storage.getDirectory()).getFileHandle('h.txt', { create: true });
      const db = await idb();
      await new Promise((res, rej) => { const t = db.transaction('s', 'readwrite'); t.objectStore('s').put(h, 'k'); t.oncomplete = res; t.onerror = () => rej(t.error); });
      const got = await new Promise((res) => { const q = db.transaction('s').objectStore('s').get('k'); q.onsuccess = () => res(q.result); });
      return got instanceof FileSystemFileHandle && (await got.isSameEntry(h));
    }),
  };
}

function gamepad() {
  return {
    getGamepads: typeof navigator.getGamepads,
    connectedPads: navigator.getGamepads ? [...navigator.getGamepads()].filter(Boolean).length : null,
    GamepadHapticActuator: typeof self.GamepadHapticActuator,
    playEffect: typeof self.GamepadHapticActuator?.prototype.playEffect,
    reset: typeof self.GamepadHapticActuator?.prototype.reset,
    vibrationActuatorOnGamepad: self.Gamepad ? 'vibrationActuator' in Gamepad.prototype : null,
    hapticActuatorsOnGamepad: self.Gamepad ? 'hapticActuators' in Gamepad.prototype : null,
    gamepadConnectedEvent: 'ongamepadconnected' in window,
  };
}

// Which host APIs accept views of shared (guest) memory?
async function sharedViews() {
  const sab = new SharedArrayBuffer(65536), u8 = new Uint8Array(sab);
  const r = {};
  const probe = async (k, fn) => { const x = await tryIt(fn); r[k] = x.ok ? 'accepted' : x.error; };
  await probe('new Blob([view])', () => { new Blob([u8]); });
  await probe('TextDecoder.decode', () => { new TextDecoder().decode(u8); });
  await probe('new ImageData(view)', () => { new ImageData(new Uint8ClampedArray(sab, 0, 64), 4, 4); });
  await probe('WebAssembly.compile', async () => { u8.set([0, 97, 115, 109, 1, 0, 0, 0]); await WebAssembly.compile(u8.subarray(0, 8)); });
  await probe('crypto.getRandomValues', () => { crypto.getRandomValues(u8.subarray(0, 16)); });
  await probe('crypto.subtle.digest', async () => { await crypto.subtle.digest('SHA-1', u8); });
  await probe('AudioBuffer.copyToChannel', () => { new AudioBuffer({ length: 16, sampleRate: 48000 }).copyToChannel(new Float32Array(sab, 0, 16), 0); });
  await probe('IndexedDB-style structuredClone(view)', () => { structuredClone(u8); });
  return r;
}

window.run = async () => ({
  userAgent: navigator.userAgent, crossOriginIsolated, deviceMemory: navigator.deviceMemory ?? null, cores: navigator.hardwareConcurrency,
  files: await files(), gamepad: gamepad(), sharedViews: await sharedViews(), audio: await audio(),
});
window.opfs = (cmd) => new Promise((resolve) => {
  const w = new Worker('./opfs-worker.js', { type: 'module' });
  w.onmessage = (e) => { w.terminate(); resolve(e.data.result); };
  w.postMessage(cmd);
});
window.persist = async () => ({ persistResult: await navigator.storage.persist(), persisted: await navigator.storage.persisted() });
window.ready = true;
