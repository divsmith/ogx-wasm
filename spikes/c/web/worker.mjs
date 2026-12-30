// Translation worker: GLSL -> glslang(WASM) -> SPIR-V -> naga(WASM) -> WGSL.
import createGlslang from '../target/glslang.mjs';
import { rewrite } from './rewrite.mjs';

const STAGE = { vert: 0, geom: 3, frag: 4 };
const enc = new TextEncoder();
const dec = new TextDecoder();
let glslang;
let naga;
let initMs;

const initStart = performance.now();
async function init() {
  const [g, n] = await Promise.all([
    createGlslang(),
    WebAssembly.instantiateStreaming(fetch(new URL('../target/naga.wasm', import.meta.url)), {}),
  ]);
  glslang = g;
  glslang._glslang_shim_init();
  naga = n.instance.exports;
  initMs = performance.now() - initStart;
}
// ?prewarm=1: also run a trivial VS and FS through the pipeline at start-up.
const ready = init().then(() => {
  if (!new URL(self.location).searchParams.has('prewarm')) return;
  translate('#version 450\nvoid main() { gl_Position = vec4(0.0); }\n', 'vert', 1, 'raw', []);
  translate('#version 450\nlayout(location = 0) out vec4 c;\nvoid main() { c = vec4(0.0); }\n', 'frag', 1, 'raw', []);
  initMs = performance.now() - initStart;
});


function translate(source, stage, vk, mode, skip) {
  const t0 = performance.now();
  const rw = mode === 'raw' ? { src: source, applied: [] } : rewrite(source, skip);
  const tRewrite = performance.now() - t0;

  const bytes = enc.encode(rw.src);
  const p = glslang._malloc(bytes.length + 1);
  glslang.HEAPU8.set(bytes, p);
  glslang.HEAPU8[p + bytes.length] = 0;
  const failed = glslang._glslang_shim_compile(STAGE[stage], vk, p);
  glslang._free(p);
  const rp = glslang._glslang_shim_result();
  const out = glslang.HEAPU8.slice(rp, rp + glslang._glslang_shim_result_len());
  const t1 = performance.now();
  const base = { applied: rw.applied, rewriteMs: tRewrite, glslangMs: t1 - t0 - tRewrite };
  if (failed) {
    return { ...base, ok: false, error: `glslang ${dec.decode(out)}`, totalMs: t1 - t0 };
  }

  const q = naga.naga_alloc(out.length);
  new Uint8Array(naga.memory.buffer).set(out, q);
  const rc = naga.naga_compile(q, out.length, STAGE[stage]);
  naga.naga_free(q, out.length);
  const text = dec.decode(new Uint8Array(naga.memory.buffer, naga.naga_result_ptr(), naga.naga_result_len()));
  const t2 = performance.now();
  return {
    ...base, ok: rc === 0, nagaMs: t2 - t1, totalMs: t2 - t0, spv: out,
    wgsl: rc === 0 ? text : null, error: rc === 0 ? null : `naga ${text}`,
  };
}

self.onmessage = async ({ data }) => {
  try {
    await ready;
    self.postMessage({ id: data.id, initMs, ...translate(data.source, data.stage, data.vk, data.mode, data.skip) });
  } catch (e) {
    self.postMessage({ id: data.id, ok: false, fatal: true, error: `trap ${e?.stack || e}` });
  }
};
