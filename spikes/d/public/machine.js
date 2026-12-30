// "Machine" worker: issues a readback request, then BLOCKS in Atomics.wait.
import { W, H, FRAME_BYTES, READBACK_OFF, REQ, DONE, MODE, STATUS, CHANNEL,
  MODE_RENDER, MODE_COPY_ONLY, MODE_UNDER_LOAD, TICK, T_WAKE, T_SUBMIT, T_MAPPED, T_DONE,
  clearColour, triColour, now } from './shared.js';

let ctrl, stamps, memory, port, seq = 0, parts;
const pack = ([r, g, b, a]) => (r | (g << 8) | (b << 16) | (a << 24)) >>> 0;

// Every pixel must be the clear or triangle colour of frame n, the corners must be
// right, and the triangle must cover half the frame (within one diagonal).
function verify(n) {
  const px = new Uint32Array(memory.buffer, READBACK_OFF, FRAME_BYTES / 4);
  const c = pack(clearColour(n)), t = pack(triColour(n));
  let tri = 0;
  for (let i = 0; i < px.length; i++) {
    const v = px[i];
    if (v === t) tri++;
    else if (v !== c) return false;
  }
  const at = (x, y) => px[y * W + x];
  return at(0, H - 1) === t && at(W - 1, 0) === c && Math.abs(tri - (W * H) / 2) <= W + H;
}

const sleepSab = new Int32Array(new SharedArrayBuffer(4));

function request(mode, channel) {
  seq++;
  const t0 = now();
  Atomics.store(ctrl, MODE, mode);
  Atomics.store(ctrl, CHANNEL, channel === 'postMessage' ? 1 : 0);
  Atomics.store(ctrl, REQ, seq);
  if (channel === 'postMessage') port.postMessage(seq);
  else Atomics.notify(ctrl, REQ);
  while (Atomics.load(ctrl, DONE) !== seq) {
    if (Atomics.wait(ctrl, DONE, seq - 1, 5000) === 'timed-out') throw new Error('readback timeout (deadlock?)');
  }
  const t1 = now(), ms = t1 - t0;
  // request -> renderer awake -> submitted -> map resolved -> copied -> machine awake
  parts = [stamps[T_WAKE] - t0, stamps[T_SUBMIT] - stamps[T_WAKE], stamps[T_MAPPED] - stamps[T_SUBMIT],
    stamps[T_DONE] - stamps[T_MAPPED], t1 - stamps[T_DONE]];
  if (Atomics.load(ctrl, STATUS) !== 0) throw new Error('renderer reported failure');
  return ms;
}

function series(name, { mode, samples, warmup, paceMs = 0, channel = 'waitAsync', map = 0 }) {
  Atomics.store(ctrl, TICK, map);
  const ms = [], breakdown = []; let bad = 0, lastRendered = 0;
  if (mode === MODE_COPY_ONLY) { request(MODE_RENDER, channel); lastRendered = seq; }
  for (let i = 0; i < warmup + samples; i++) {
    if (paceMs) Atomics.wait(sleepSab, 0, 0, paceMs);
    const t = request(mode, channel);
    if (i >= warmup) {
      ms.push(t); breakdown.push(parts);
      if (!verify(mode === MODE_COPY_ONLY ? lastRendered : seq)) bad++;
    }
  }
  return { name, mode, channel, paceMs, map, warmup, ms, breakdown, badFrames: bad };
}

self.onmessage = (e) => {
  try {
    const m = e.data;
    if (m.cmd === 'init') {
      ({ memory, port } = m); ctrl = new Int32Array(m.ctrl); stamps = new Float64Array(m.stamps);
      return postMessage({ result: true });
    }
    const n = m.cfg.readbackSamples;
    const results = [
      series('render+readback back-to-back', { mode: MODE_RENDER, samples: n, warmup: 50 }),
      series('render+readback paced 16ms', { mode: MODE_RENDER, samples: n / 2, warmup: 20, paceMs: 16 }),
      series('copy-only readback back-to-back', { mode: MODE_COPY_ONLY, samples: n / 2, warmup: 20 }),
      series('render+readback back-to-back (postMessage wake)', { mode: MODE_RENDER, samples: n / 2, warmup: 20, channel: 'postMessage' }),
      series('readback after 4MiB+BC3 upload, paced 16ms (informational)', { mode: MODE_UNDER_LOAD, samples: n / 4, warmup: 10, paceMs: 16 }),
      series('render+readback back-to-back, 0.5ms submit tick (informational)', { mode: MODE_RENDER, samples: n, warmup: 50, map: 1 }),
      series('render+readback paced 16ms, 0.5ms submit tick (informational)', { mode: MODE_RENDER, samples: n / 2, warmup: 20, paceMs: 16, map: 1 }),
    ];
    if (m.cfg.hasMapSync) results.push(
      series('render+readback back-to-back, mapSync (flag, informational)', { mode: MODE_RENDER, samples: n, warmup: 50, map: 2 }),
      series('render+readback paced 16ms, mapSync (flag, informational)', { mode: MODE_RENDER, samples: n / 2, warmup: 20, paceMs: 16, map: 2 }),
    );
    Atomics.store(ctrl, TICK, 0);
    // Negative control: the verifier must reject a stale frame.
    request(MODE_RENDER, 'waitAsync');
    const verifierRejectsStale = verify(seq) && !verify(seq - 1);
    postMessage({ result: { series: results, verifierRejectsStale } });
  } catch (err) {
    postMessage({ error: String(err.stack || err) });
  }
};
