// Worker: (1) records gaps between worklet callbacks, (2) keeps the ring at a target
// fill and counts underruns for several targets.
const pct = (a, p) => { const s = [...a].sort((x, y) => x - y); return s[Math.max(0, Math.ceil((p / 100) * s.length) - 1)]; };
const stats = (a) => ({ n: a.length, p50: pct(a, 50), p95: pct(a, 95), p99: pct(a, 99), max: pct(a, 100) });
self.onmessage = (e) => {
  const c = new Int32Array(e.data.sab);
  const gaps = [];
  let last = performance.now(), seen = Atomics.load(c, 4);
  const until = last + 5000;
  while (performance.now() < until) {
    Atomics.wait(c, 4, seen, 100); seen = Atomics.load(c, 4);
    const t = performance.now(); gaps.push(t - last); last = t;
  }
  const fills = [];
  for (const target of [128, 256, 512, 1024, 2048, 4096]) {
    Atomics.store(c, 0, Atomics.load(c, 1) + target);
    const settle = performance.now() + 200;
    let start = -1, u0 = 0, cb0 = 0;
    const end = performance.now() + 5200;
    while (performance.now() < end) {
      Atomics.store(c, 0, Atomics.load(c, 1) + target);      // top up on each wake
      Atomics.wait(c, 4, Atomics.load(c, 4), 1);
      if (start < 0 && performance.now() > settle) { start = performance.now(); u0 = Atomics.load(c, 2); cb0 = Atomics.load(c, 4); }
    }
    fills.push({ targetFrames: target, targetMs: (target / 48000) * 1000, underruns: Atomics.load(c, 2) - u0, callbacks: Atomics.load(c, 4) - cb0 });
  }
  postMessage({ quantum: Atomics.load(c, 3), callbackGapMs: stats(gaps), fills });
};
