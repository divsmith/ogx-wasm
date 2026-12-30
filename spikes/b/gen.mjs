// Synthetic 4 KB guest code pages for compile-latency measurement. Every seed
// gives different bytes, so no engine-level code cache can help.
export const PAGE = 4096;

function rng(seed) {
  let x = (Math.imul(seed + 1, 0x9e3779b1) >>> 0) || 1;
  return (n) => { x ^= x << 13; x >>>= 0; x ^= x >>> 17; x ^= x << 5; x >>>= 0; return x % n; };
}

const REG = [0, 1, 2, 3, 6, 7];
const ALU_RR = [0x01, 0x09, 0x21, 0x29, 0x31];
const ALU_RM = [0x03, 0x0b, 0x23, 0x2b, 0x33];

/** Compiler-like mix: ~45% memory accesses, a branch every ~8 instructions. */
export function representativePage(seed) {
  const R = rng(seed), reg = () => REG[R(REG.length)];
  const modrm = (md, r, m) => (md << 6) | (r << 3) | m;
  const mem = (r) => [modrm(1, r, R(3) ? 5 : reg()), R(256)]; // mostly [ebp+disp8]
  const insns = [], branches = [];
  let size = 0;
  while (size < PAGE - 16) {
    const p = R(100), r = reg(), s = reg();
    let b;
    if (p < 20) b = [0x8b, ...mem(r)];
    else if (p < 32) b = [0x89, ...mem(r)];
    else if (p < 40) b = [0x89, modrm(3, s, r)];
    else if (p < 49) b = [ALU_RR[R(5)], modrm(3, s, r)];
    else if (p < 55) b = [0x83, modrm(3, [0, 1, 4, 5, 6][R(5)], r), R(256)];
    else if (p < 60) b = [ALU_RM[R(5)], ...mem(r)];
    else if (p < 63) b = [0xb8 + r, R(256), R(256), R(256), R(256)];
    else if (p < 67) b = [0x8d, ...mem(r)];
    else if (p < 72) b = [0x50 + r];
    else if (p < 76) b = [0x58 + r];
    else if (p < 80) b = [R(2) ? 0x85 : 0x39, modrm(3, s, r)];
    else if (p < 83) b = [0xc1, modrm(3, [4, 5, 7][R(3)], r), 1 + R(31)];
    else if (p < 86) b = [0x0f, 0xb6, ...mem(r)];
    else if (p < 89) b = [0x40 + 8 * R(2) + r];
    else if (p < 97) { b = [0x70 + [2, 3, 4, 5, 12, 13, 14, 15][R(8)], 0]; branches.push(insns.length); }
    else b = [0xe8, R(256), R(256), 0x10, 0]; // target outside this page
    insns.push(b);
    size += b.length;
  }
  // Point each jcc forward at a real instruction boundary.
  for (const i of branches) {
    let disp = 0;
    for (let j = i + 1, want = 1 + R(12); j <= i + want && j < insns.length && disp + insns[j].length <= 127; j++) disp += insns[j].length;
    insns[i][1] = disp;
  }
  const page = new Uint8Array(PAGE).fill(0xc3);
  page.set(insns.flat());
  return page;
}

/** Pathological pages: densest possible memory / branch work per guest byte. */
export function worstPage(kind, seed) {
  const R = rng(seed), page = new Uint8Array(PAGE).fill(0xc3);
  for (let i = 0; i + 2 < PAGE - 2; i += 2) {
    if (kind === 'push') page.set([0x50 + [0, 1, 2, 3, 6, 7][R(6)], 0x50 + R(4)], i);
    else if (kind === 'adc-mem') page.set([0x11, [0x00, 0x08, 0x10, 0x18, 0x30, 0x38][R(6)]], i);
    else page.set([0x70 + R(16), 0], i); // branch: a block every two bytes
  }
  return page;
}
