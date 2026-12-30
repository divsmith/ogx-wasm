// OPFS measurements with SYNTHETIC data only. Runs in a dedicated worker.
import { writeQcow2, importQcow2, CSIZE } from './qcow2.js';
const MIB = 1 << 20, GIB = 1024 * MIB;
const pct = (a, p) => { const s = [...a].sort((x, y) => x - y); return s[Math.max(0, Math.ceil((p / 100) * s.length) - 1)]; };
const stats = (a) => ({ n: a.length, p50: pct(a, 50), p95: pct(a, 95), p99: pct(a, 99), max: pct(a, 100) });
let seed = 1;
const rnd = (n) => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return Math.floor((seed / 2 ** 32) * n); };
const pattern = (len) => { const u = new Uint32Array(len / 4); let x = 7; for (let i = 0; i < u.length; i++) { x ^= x << 13; x ^= x >>> 17; x ^= x << 5; u[i] = x; } return new Uint8Array(u.buffer); };
const est = async () => { const e = await navigator.storage.estimate(); return { quota: e.quota, usage: e.usage, usageDetails: e.usageDetails }; };
const tryIt = async (fn) => { try { return { ok: true, value: await fn() }; } catch (e) { return { ok: false, error: `${e.name}: ${e.message}` }; } };

let root;
const open = async (name) => (await root.getFileHandle(name, { create: true })).createSyncAccessHandle();

async function run() {
  root = await navigator.storage.getDirectory();
  const out = { estimateStart: await est(), persisted: await navigator.storage.persisted() };

  // 1. 8 GiB logical file by truncate (is it sparse? how is usage charged?)
  out.sparseTruncate = await tryIt(async () => {
    const h = await open('sparse8g.img');
    let t = performance.now(); h.truncate(8 * GIB); const truncateMs = performance.now() - t;
    const one = pattern(65536);
    t = performance.now(); h.write(one, { at: 8 * GIB - 65536 }); h.flush(); const tailWriteMs = performance.now() - t;
    const hole = new Uint8Array(65536).fill(1); h.read(hole, { at: 4 * GIB });
    const size = h.getSize(); h.close();
    return { truncateMs, tailWriteMs, size, holeReadsZero: hole.every((v) => v === 0), estimate: await est() };
  });
  await root.removeEntry('sparse8g.img').catch(() => {});

  // 2. SharedArrayBuffer views straight into sync access handles
  out.sabViews = await tryIt(async () => {
    const h = await open('sab.bin');
    const s = new Uint8Array(new SharedArrayBuffer(4096)).fill(5);
    const w = await tryIt(async () => h.write(s, { at: 0 }));
    h.flush();
    const t = new Uint8Array(new SharedArrayBuffer(4096));
    const r = await tryIt(async () => h.read(t, { at: 0 }));
    h.close(); await root.removeEntry('sab.bin');
    return { write: w, read: r, roundTrip: t[4095] === 5 };
  });

  // 3. Chunked sparse layout: one data file, chunk index in memory (8 GiB virtual),
  //    chunks appended on first write. Sequential then random I/O.
  const total = 1 * GIB;
  out.chunked = [];
  for (const chunk of [65536, MIB]) {
    const h = await open('chunks.img');
    h.truncate(0);
    const map = new Int32Array((8 * GIB) / chunk).fill(-1);
    const data = pattern(chunk), dv = new DataView(data.buffer);
    const n = total / chunk, vchunks = [];
    const used = new Set();
    while (used.size < n) used.add(rnd(map.length));
    let next = 0, t = performance.now();
    for (const v of used) { dv.setUint32(0, v, true); map[v] = next; h.write(data, { at: next * chunk }); next++; vchunks.push(v); }
    const t1 = performance.now(); h.flush();
    const r = { chunk, bytes: total, seqAllocWriteMBs: total / 1e6 / ((t1 - t) / 1e3), flushAfterWriteMs: performance.now() - t1 };
    const buf = new Uint8Array(chunk), bv = new DataView(buf.buffer);
    let bad = 0; t = performance.now();
    for (let i = 0; i < n; i++) { h.read(buf, { at: i * chunk }); if (bv.getUint32(0, true) !== vchunks[i]) bad++; }
    r.seqReadMBs = total / 1e6 / ((performance.now() - t) / 1e3); r.verifyErrors = bad;
    for (const io of [4096, 65536]) {
      const b = pattern(io), rd = [], wr = [], wf = [];
      for (let i = 0; i < 4000; i++) {
        const v = vchunks[rnd(n)], at = map[v] * chunk + rnd(chunk / io) * io;
        let s = performance.now(); h.read(b, { at }); rd.push(performance.now() - s);
        s = performance.now(); h.write(b, { at }); wr.push(performance.now() - s);
        if (i % 40 === 0) { h.write(b, { at }); s = performance.now(); h.flush(); wf.push(performance.now() - s); }
      }
      r[`rand${io}`] = { readMs: stats(rd), writeMs: stats(wr), flushMs: stats(wf) };
    }
    h.close(); await root.removeEntry('chunks.img');
    out.chunked.push(r);
  }

  // 4. Alternative layout: one file per 1 MiB chunk (cost of opening handles)
  {
    const dir = await root.getDirectoryHandle('perchunk', { create: true });
    const data = pattern(MIB), createMs = [], reopenMs = [];
    for (let i = 0; i < 256; i++) {
      const t = performance.now();
      const h = await (await dir.getFileHandle(`c${i}`, { create: true })).createSyncAccessHandle();
      h.write(data, { at: 0 }); h.close(); createMs.push(performance.now() - t);
    }
    const b = new Uint8Array(4096);
    for (let i = 0; i < 256; i++) {
      const t = performance.now();
      const h = await (await dir.getFileHandle(`c${rnd(256)}`)).createSyncAccessHandle();
      h.read(b, { at: 0 }); h.close(); reopenMs.push(performance.now() - t);
    }
    out.fileperChunk = { createWrite1MiBMs: stats(createMs), openReadCloseMs: stats(reopenMs) };
    await root.removeEntry('perchunk', { recursive: true });
  }

  // 5. qcow2 import: synthetic 8 GiB-virtual image, 1 GiB of 64 KiB clusters allocated.
  //    'extents': 16 contiguous 64 MiB runs (like a real disk). 'spread': every 8th
  //    cluster (worst case: each 1 MiB chunk is only 1/8 full).
  out.qcow2 = [];
  for (const layout of ['extents', 'spread']) {
    const src = await open('synth.qcow2'); src.truncate(0);
    const nAlloc = GIB / CSIZE, stride = Math.floor((8 * GIB) / CSIZE / nAlloc);
    const picks = Array.from({ length: nAlloc }, (_, i) => layout === 'spread' ? i * stride : Math.floor(i / 1024) * 8192 + (i % 1024));
    const base = pattern(CSIZE);
    const fileBytes = writeQcow2((at, u) => src.write(u, { at }), 8 * GIB, picks, (d, dv, c) => { d.set(base); dv.setUint32(0, c, true); });
    src.flush();
    const res = { layout, fileBytes, allocatedBytes: GIB, runs: [] };
    out.qcow2.push(res);
    const CHUNK = MIB;
    for (const reader of ['syncAccessHandle', 'File.slice']) {
      if (reader === 'File.slice') src.close();
      const file = reader === 'File.slice' ? await (await root.getFileHandle('synth.qcow2')).getFile() : null;
      const dst = await open('import.img'); dst.truncate(0);
      const map = new Int32Array((8 * GIB) / CHUNK).fill(-1);
      let next = 0;
      // 1 MiB read-ahead keeps File.slice from issuing one async read per cluster.
      let ra = null, raAt = 0;
      const read = file
        ? async (at, len) => {
            if (!ra || at < raAt || at + len > raAt + ra.length) { raAt = at; ra = new Uint8Array(await file.slice(at, at + Math.max(len, 4 * MIB)).arrayBuffer()); }
            return ra.subarray(at - raAt, at - raAt + len);
          }
        : (at, len) => { const u = new Uint8Array(len); src.read(u, { at }); return u; };
      const t = performance.now();
      const r = await importQcow2(read, (g, u) => {
        const v = Math.floor(g / CHUNK);
        if (map[v] < 0) map[v] = next++;       // a new chunk's gaps read as zero
        dst.write(u, { at: map[v] * CHUNK + (g % CHUNK) });
      });
      dst.flush();
      const ms = performance.now() - t;
      const b = new Uint8Array(4), bv = new DataView(b.buffer);
      let bad = 0;
      for (const c of picks) { const g = c * CSIZE; dst.read(b, { at: map[Math.floor(g / CHUNK)] * CHUNK + (g % CHUNK) }); if (bv.getUint32(0, true) !== c) bad++; }
      res.runs.push({ reader, ms, dataMBs: GIB / 1e6 / (ms / 1e3), clusters: r.clusters, destChunks: next, destBytes: dst.getSize(), verifyErrors: bad });
      dst.close(); await root.removeEntry('import.img');
    }
    await root.removeEntry('synth.qcow2');
  }

  // 6. persistence marker, re-read after a browser restart by the runner
  { const h = await open('marker.bin'); const d = pattern(MIB); h.truncate(0); for (let i = 0; i < 64; i++) h.write(d, { at: i * MIB }); h.flush(); h.close(); }
  out.estimateEnd = await est();
  return out;
}

async function checkMarker() {
  root = await navigator.storage.getDirectory();
  return tryIt(async () => ({ size: (await (await root.getFileHandle('marker.bin')).getFile()).size, estimate: await est() }));
}

self.onmessage = async (e) => {
  try { postMessage({ result: e.data === 'marker' ? await checkMarker() : await run() }); }
  catch (err) { postMessage({ result: { error: String(err.stack || err) } }); }
};
