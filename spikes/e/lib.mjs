// Deterministic PRNG and percentile statistics for Spike E.
export function mulberry32(seed) {
  let a = seed >>> 0;
  return function next() {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function shuffled(arr, seed) {
  const out = arr.slice();
  const rng = mulberry32(seed);
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(rng() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

/** Linear-interpolation percentile (NumPy default) on a sorted array. */
function percentileSorted(sorted, p) {
  const h = (sorted.length - 1) * p;
  const lo = Math.floor(h);
  const hi = Math.ceil(h);
  return sorted[lo] + (h - lo) * (sorted[hi] - sorted[lo]);
}

export function summarize(ms) {
  const s = ms.slice().sort((a, b) => a - b);
  return {
    n: s.length,
    min: s[0],
    p50: percentileSorted(s, 0.5),
    p95: percentileSorted(s, 0.95),
    p99: percentileSorted(s, 0.99),
    max: s[s.length - 1],
  };
}
