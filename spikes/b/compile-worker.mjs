// Compile worker: translate a guest page, compile it, post the Module back.
import { parent } from './port.mjs';
import { decodeBlock, successors, translateModule } from './jit.mjs';

const host = await parent();
let last;

/** Linear sweep: leaders are the page start, post-terminator and jcc targets. */
export function pageBlocks(page, base) {
  const end = base + page.length, leaders = new Set([base]);
  for (let pc = base; pc < end;) {
    const b = decodeBlock(page, base, pc);
    for (const t of [...successors(b), b.fall]) if (t > base && t < end) leaders.add(t);
    pc = b.fall > pc ? b.fall : end;
  }
  return [...leaders].sort((a, b) => a - b).map((l) => decodeBlock(page, base, l, leaders)).filter((b) => b.list.length);
}

host.on(async (msg) => {
  try {
    if (msg.cmd === 'echo') return host.post({ module: msg.withModule ? last : undefined });
    const t0 = performance.now();
    const blocks = pageBlocks(msg.page, msg.base);
    const bytes = translateModule(blocks, msg.mode);
    const t1 = performance.now();
    last = await WebAssembly.compile(bytes);
    const t2 = performance.now();
    host.post({ module: last, names: blocks.map((b) => 'b' + b.eip.toString(16)), wasmBytes: bytes.length, translate_ms: t1 - t0, compile_ms: t2 - t1 });
  } catch (e) {
    host.post({ error: String(e.stack || e) });
  }
});
host.post({ ready: true });
