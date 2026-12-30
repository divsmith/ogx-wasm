// Stand-in for the emulator's machine worker: posts a request to the I/O worker
// and blocks in Atomics.wait until the bytes are in the SharedArrayBuffer.

// FNV-1a over 32-bit words (any trailing bytes individually); Node computes the same.
function fnv(u8, len) {
  const words = new Uint32Array(u8.buffer, 0, len >>> 2);
  let h = 0x811c9dc5;
  for (let i = 0; i < words.length; i++) h = Math.imul(h ^ words[i], 0x01000193);
  for (let i = words.length * 4; i < len; i++) h = Math.imul(h ^ u8[i], 0x01000193);
  return h >>> 0;
}

self.onmessage = ({ data: init }) => {
  const { port, requests, gapMs, checkFirst } = init;
  const ctrl = new Int32Array(init.ctrl, 0, 4);
  const times = new Float64Array(init.ctrl, 16, 2);
  const data = new Uint8Array(init.data);
  const sleeper = new Int32Array(new SharedArrayBuffer(4));
  const totalMs = [], readMs = [], copyMs = [], checks = [];
  let bytes = 0, excludedMs = 0;
  const wallStart = performance.now();
  for (let i = 0; i < requests.length; i++) {
    const { off, len, expect, how } = requests[i];
    if (gapMs) {
      const g = performance.now();
      Atomics.wait(sleeper, 0, 0, gapMs);
      excludedMs += performance.now() - g;
    }
    const seq = i + 1;
    const t0 = performance.now();
    port.postMessage({ off, len, how, seq });
    while (Atomics.load(ctrl, 0) !== seq) {
      if (Atomics.wait(ctrl, 0, seq - 1, 30000) === 'timed-out') throw new Error('I/O timeout');
    }
    const t1 = performance.now();
    if (ctrl[2] || ctrl[1] !== expect) throw new Error(`bad read at ${off}: ${ctrl[1]} != ${expect}`);
    totalMs.push(t1 - t0);
    readMs.push(times[0]);
    copyMs.push(times[1]);
    bytes += ctrl[1];
    if (i < checkFirst) {
      const h = performance.now();
      checks.push({ off, len: expect, fnv: fnv(data, expect) });
      excludedMs += performance.now() - h;
    }
  }
  const wallMs = performance.now() - wallStart - excludedMs;
  self.postMessage({ totalMs, readMs, copyMs, bytes, wallMs, checks });
};
