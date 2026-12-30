// Machine-worker side of the JIT: function table, jump cache, on-demand page
// translation and the slice-level run loop.
import { L, S } from '../a/machine.mjs';
import { decodeBlock, successors, translateModule, dispatcherBytes, jcIndex, BUDGET } from './jit.mjs';

export function createJit(m, mode, guestBytes) {
  const table = new WebAssembly.Table({ element: 'anyfunc', initial: 4096 });
  const env = { memory: m.memory, table, h_load: m.ex.h_load, h_store: m.ex.h_store, h_cond: m.ex.h_cond, h_step: m.ex.h_step };
  const dispatch = new WebAssembly.Instance(new WebAssembly.Module(dispatcherBytes()), { env }).exports.dispatch;
  const slots = new Map();
  const st = L.STATE >>> 2;
  const jit = { table, env, modules: 0, blocks: 0, wasmBytes: 0, misses: 0 };
  const CODE_BASE = 0x80010000;

  /** Translate everything statically reachable from `entry` that is not yet built. */
  function translate(entry) {
    const todo = [entry], found = new Map();
    while (todo.length) {
      const eip = todo.pop();
      if (slots.has(eip) || found.has(eip) || eip < CODE_BASE || eip >= CODE_BASE + guestBytes.length) continue;
      const block = decodeBlock(guestBytes, CODE_BASE, eip);
      found.set(eip, block);
      todo.push(...successors(block));
    }
    if (!found.size) throw new Error('no code at 0x' + entry.toString(16));
    const pages = new Map();
    for (const b of found.values()) {
      const p = b.eip >>> 12;
      if (!pages.has(p)) pages.set(p, []);
      pages.get(p).push(b);
    }
    for (const blocks of pages.values()) {
      const bytes = translateModule(blocks, mode);
      const inst = new WebAssembly.Instance(new WebAssembly.Module(bytes), { env });
      jit.modules++; jit.wasmBytes += bytes.length;
      for (const b of blocks) {
        const slot = jit.blocks++;
        table.set(slot, inst.exports['b' + b.eip.toString(16)]);
        slots.set(b.eip, slot);
      }
    }
  }

  function install(eip) {
    if (!slots.has(eip)) translate(eip);
    const e = (L.JC >>> 2) + jcIndex(eip) * 2;
    m.u32[e] = eip;
    m.u32[e + 1] = slots.get(eip);
  }

  jit.reset = () => m.u32.fill(0, L.JC >>> 2, (L.JC >>> 2) + 8192);

  /** Run one slice of about `budget` guest instructions. */
  jit.runSlice = (budget) => {
    m.u32[st + BUDGET / 4] = budget;
    let eip = m.u32[st + S.EIP / 4];
    for (;;) {
      eip = dispatch(eip | 0) >>> 0;
      if (m.u32[st + S.HALTED / 4] || m.u32[st + S.FAULT / 4] || (m.u32[st + BUDGET / 4] | 0) <= 0) break;
      jit.misses++;
      install(eip);
    }
    m.u32[st + S.EIP / 4] = eip;
  };

  jit.runToHalt = (budget) => { while (!m.word(S.HALTED) && !m.word(S.FAULT)) jit.runSlice(budget); };
  return jit;
}
