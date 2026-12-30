// Shared (Node + browser) wrapper around the interpreter WASM: memory layout,
// guest page tables, reset, run and state verification.
export const L = {
  STATE: 0x100000, TLB: 0x110000, JC: 0x120000, PAGEVER: 0x130000, CODEPAGE: 0x140000,
  RAM: 0x1000000, RAM_SIZE: 0x1000000, PAGES: 512,
};
export const VBASE = 0x80000000, ENTRY = 0x80010000, ESP0 = 0x80400000;
const HLT_EIP_AFTER = ENTRY + 14;
export const S = { EIP: 32, HALTED: 52, IRQ: 56, CR3: 60, RETIRED: 64, DF: 72, FAULT: 76, TLBMISS: 80, REPITERS: 84 };
const PD_PHYS = 0x1000;

export async function createMachine(wasmBytes, guestBytes) {
  const memory = new WebAssembly.Memory({ initial: L.PAGES, maximum: 1024, shared: true });
  const module = await WebAssembly.compile(wasmBytes);
  const instance = await WebAssembly.instantiate(module, { env: { memory } });
  const ex = instance.exports;
  const u32 = new Uint32Array(memory.buffer), u8 = new Uint8Array(memory.buffer);
  const st = L.STATE >>> 2;

  function reset(iters) {
    u8.fill(0, L.STATE, L.STATE + 256);
    u8.fill(0, L.PAGEVER, L.CODEPAGE + 4096);
    u8.fill(0, L.RAM, L.RAM + L.RAM_SIZE);
    // 16 MB of 4 KB pages: 0x80000000 -> physical 0 (page tables at 0x1000).
    const pd = (L.RAM + PD_PHYS) >>> 2;
    for (let t = 0; t < 4; t++) {
      const ptPhys = PD_PHYS + 0x1000 * (t + 1);
      u32[pd + (VBASE >>> 22) + t] = ptPhys | 3;
      for (let i = 0; i < 1024; i++) u32[((L.RAM + ptPhys) >>> 2) + i] = ((t * 1024 + i) << 12) | 3;
    }
    u8.set(guestBytes, L.RAM + (ENTRY - VBASE));
    for (let p = (ENTRY - VBASE) >>> 12; p <= (ENTRY - VBASE + guestBytes.length - 1) >>> 12; p++) u8[L.CODEPAGE + p] = 1;
    u32[st + 1] = iters;          // ECX
    u32[st + S.EIP / 4] = ENTRY;
    u32[st + S.CR3 / 4] = PD_PHYS;
    ex.tlb_flush();
  }

  const retired = () => u32[st + S.RETIRED / 4] + u32[st + S.RETIRED / 4 + 1] * 2 ** 32;
  const word = (off) => u32[st + off / 4];

  async function verify(ref, sha256Hex) {
    const regs = Array.from(u32.subarray(st, st + 8));
    // ECX/EDX etc. are compared too: all eight GPRs must match the reference.
    const [lo, hi] = [0x10000, 0x400000];
    const sha = await sha256Hex(u8.slice(L.RAM + lo, L.RAM + hi));
    const res = {
      halted: word(S.HALTED) === 1 && word(S.EIP) === HLT_EIP_AFTER,
      fault: word(S.FAULT),
      regsMatch: regs.every((v, i) => v === ref.regs[i]),
      memMatch: sha === ref.sha256,
      retired: retired(),
    };
    if (ref.instructions !== undefined) res.countMatch = res.retired === ref.instructions;
    res.pass = res.halted && res.fault === 0 && res.regsMatch && res.memMatch && res.countMatch !== false;
    return res;
  }

  function runToHalt(chunk = 0x40000000) {
    while (word(S.HALTED) === 0 && word(S.FAULT) === 0) ex.run_slice(chunk);
  }

  return { memory, instance, ex, u8, u32, reset, retired, word, verify, runToHalt };
}

export function stats(samples) {
  const s = [...samples].sort((a, b) => a - b);
  const q = (p) => s[Math.min(s.length - 1, Math.max(0, Math.ceil(p * s.length) - 1))];
  const mid = s.length >> 1;
  return { n: s.length, min: s[0], p50: s.length % 2 ? s[mid] : (s[mid - 1] + s[mid]) / 2, p95: q(0.95), max: s[s.length - 1] };
}
