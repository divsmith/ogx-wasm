// Node reference for Spike E: fs.readSync into a Buffer, then copy into a
// SharedArrayBuffer. A host ceiling for comparison, NOT the gate.
import fs from 'node:fs';

export function nodePass(path, requests) {
  const fd = fs.openSync(path, 'r');
  try {
    const buf = Buffer.alloc(2 * 1024 * 1024);
    const sab = new Uint8Array(new SharedArrayBuffer(buf.length));
    const totalMs = [];
    let bytes = 0;
    const start = performance.now();
    for (const { off, expect } of requests) {
      const t0 = performance.now();
      const n = fs.readSync(fd, buf, 0, expect, off);
      sab.set(buf.subarray(0, n));
      totalMs.push(performance.now() - t0);
      if (n !== expect) throw new Error(`node short read at ${off}`);
      bytes += n;
    }
    return { totalMs, bytes, wallMs: performance.now() - start };
  } finally {
    fs.closeSync(fd);
  }
}

/** Same word-wise FNV-1a as public/machine-worker.js, over bytes read from disk. */
export function fnvAt(path, off, len) {
  const fd = fs.openSync(path, 'r');
  try {
    const u8 = new Uint8Array(len);
    if (fs.readSync(fd, u8, 0, len, off) !== len) throw new Error('short check read');
    const words = new Uint32Array(u8.buffer, 0, len >>> 2);
    let h = 0x811c9dc5;
    for (let i = 0; i < words.length; i++) h = Math.imul(h ^ words[i], 0x01000193);
    for (let i = words.length * 4; i < len; i++) h = Math.imul(h ^ u8[i], 0x01000193);
    return h >>> 0;
  } finally {
    fs.closeSync(fd);
  }
}
