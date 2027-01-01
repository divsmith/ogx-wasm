// Draws every scene with the compute-then-assemble path and compares with the OpenGL pixels.
import createGlslang from '../../c/target/glslang.mjs';
import { rewrite } from '../../c/web/rewrite.mjs';
import { keepPrecise } from './precise.mjs';
import { assembly, computeSource, jobs, pruneInputs, STRIDE } from './shaders.mjs';

export const W = 640;
export const H = 480;
const RUN = '../target/run/';
const STAGE = { vert: 0, frag: 4, comp: 5 };
const enc = new TextEncoder();
const dec = new TextDecoder();
let glslang;
let naga;
export let device;
export let manifest;

export const text = async (f) => (await fetch(RUN + f)).text();
const bytes = async (f) => (await fetch(RUN + f)).arrayBuffer();

window.start = async () => {
  glslang = await createGlslang();
  glslang._glslang_shim_init();
  naga = (await WebAssembly.instantiateStreaming(fetch('../../c/target/naga.wasm'), {})).instance.exports;
  const adapter = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
  const want = ['depth-clip-control', 'timestamp-query'];
  const missing = want.filter((f) => !adapter.features.has(f));
  if (missing.length) throw new Error(`missing WebGPU features: ${missing}`);
  const extra = [...adapter.features].filter((f) => /shader-module/.test(f));
  device = await adapter.requestDevice({ requiredFeatures: [...want, ...extra] });
  device.addEventListener('uncapturederror', (e) => console.error(e.error.message));
  manifest = await (await fetch(`${RUN}manifest.json`)).json();
  const { vendor, architecture, description } = adapter.info;
  return { features: [...adapter.features], gpu: { vendor, architecture, description }, reference: manifest.renderer, scenes: manifest.scenes.map((s) => s.name) };
};

let keep = true;
window.setKeep = (on) => { keep = on; };
const translated = new Map();
export function translate(source, stage) {
  const key = stage + source;
  if (translated.has(key)) return translated.get(key);
  // The run-time zero: an unused word of our own uniform, or the high bits of the pixel position.
  const zero = stage === 'comp' ? 'xeJob.w' : stage === 'vert' ? 'xeRange.w' : 'uint(gl_FragCoord.x) >> 24';
  const src = enc.encode(rewrite(keep ? keepPrecise(source, zero) : source).src);
  const p = glslang._malloc(src.length + 1);
  glslang.HEAPU8.set(src, p);
  glslang.HEAPU8[p + src.length] = 0;
  const failed = glslang._glslang_shim_compile(STAGE[stage], 1, p);
  glslang._free(p);
  const r = glslang._glslang_shim_result();
  const spv = glslang.HEAPU8.slice(r, r + glslang._glslang_shim_result_len());
  if (failed) throw new Error(`glslang: ${dec.decode(spv)}`);
  const q = naga.naga_alloc(spv.length);
  new Uint8Array(naga.memory.buffer).set(spv, q);
  const rc = naga.naga_compile(q, spv.length, STAGE[stage]);
  naga.naga_free(q, spv.length);
  const out = dec.decode(new Uint8Array(naga.memory.buffer, naga.naga_result_ptr(), naga.naga_result_len()));
  if (rc) throw new Error(`naga: ${out}`);
  translated.set(key, out);
  return out;
}

// Diagnosis only: a Chrome developer feature, not available to ordinary pages.
let strict = null;
window.setStrict = (on) => { strict = on; };
const modules = new Map();
export function module(code) {
  if (!modules.has(code)) modules.set(code, device.createShaderModule(strict === null ? { code } : { code, strictMath: strict }));
  return modules.get(code);
}

// std140 packing of xemu's uniform block, from its own declaration.
const LAYOUT = { int: [4, 4], uint: [4, 4], float: [4, 4], vec2: [8, 8], ivec2: [8, 8], vec3: [16, 12], vec4: [16, 16], ivec4: [16, 16], mat2: [16, 32] };
export function packUniforms(source, block, values, fallback = 0) {
  const body = source.match(new RegExp(`uniform ${block} \\{\\n([^}]*)\\}`))[1];
  const fields = [];
  let at = 0;
  for (const m of body.matchAll(/^(\w+) (\w+)(?:\[(\d+)\])?;$/gm)) {
    const [, type, name, n] = m;
    const [baseAlign, size] = LAYOUT[type];
    const align = n ? 16 : baseAlign;
    const stride = n ? Math.ceil(size / 16) * 16 : size;
    const count = n ? Number(n) : 1;
    at = Math.ceil(at / align) * align;
    fields.push({ type, name, count, at, stride, comps: size / 4 });
    at += stride * count;
  }
  const buf = new ArrayBuffer(Math.ceil(at / 16) * 16);
  const view = new DataView(buf);
  for (const f of fields) {
    const v = values[f.name];
    for (let i = 0; i < f.count * f.comps; i++) {
      const x = v ? v[i] : fallback;
      const o = f.at + Math.floor(i / f.comps) * f.stride + (i % f.comps) * 4;
      if (/^[iu]/.test(f.type)) view.setInt32(o, x, true);
      else view.setFloat32(o, x, true);
    }
  }
  return buf;
}

export function buffer(data, usage) {
  const size = Math.max(16, Math.ceil(data.byteLength / 4) * 4);
  const b = device.createBuffer({ size, usage: usage | GPUBufferUsage.COPY_DST });
  device.queue.writeBuffer(b, 0, data);
  return b;
}

const { STORAGE, UNIFORM, COPY_SRC, COPY_DST, MAP_READ } = GPUBufferUsage;
const entries = (list) => list.map(([binding, b]) => ({ binding, resource: { buffer: b } }));

async function readback(tex, aspect, bpp) {
  const row = Math.ceil((W * bpp) / 256) * 256;
  const b = device.createBuffer({ size: row * H, usage: COPY_DST | MAP_READ });
  const e = device.createCommandEncoder();
  e.copyTextureToBuffer({ texture: tex, aspect }, { buffer: b, bytesPerRow: row }, [W, H]);
  device.queue.submit([e.finish()]);
  await b.mapAsync(GPUMapMode.READ);
  const src = new Uint8Array(b.getMappedRange());
  const out = new Uint8Array(W * H * bpp);
  for (let y = 0; y < H; y++) out.set(src.subarray(y * row, y * row + W * bpp), y * W * bpp);
  b.destroy();
  return out.buffer;
}

let glVertices = false;
window.useGlVertices = (on) => { glVertices = on; };

// How often our stored vertices differ from OpenGL's, per component of (position, vtxPos).
window.vertices = async (i) => {
  const s = manifest.scenes[i];
  const [{ stored }, gl] = await Promise.all([renderScene(s), bytes(`${s.name}.xfb`)]);
  const ref = new Float32Array(gl);
  const ulps = (a, b) => { const v = new Int32Array(new Float32Array([a, b]).buffer); return Math.abs(v[0] - v[1]); };
  const comps = ['x', 'y', 'z', 'w', 'X', 'Y', 'Z', 'W'];
  const n = ref.length / 8;
  const r = { name: s.name, vs: s.vs, n };
  comps.forEach((c, k) => {
    let bad = 0; let max = 0;
    for (let v = 0; v < n; v++) {
      const u = ulps(stored[v * STRIDE * 4 + (k < 4 ? k : 32 + k)], ref[v * 8 + k]);
      if (u) { bad++; max = Math.max(max, u); }
    }
    if (bad) r[c] = `${bad} (max ${max} ulp)`;
  });
  return r;
};

async function renderScene(s) {
  const [vert, frag, frag2, vtx, idx] = await Promise.all([
    text(`${s.name}.vert`), text(`${s.name}.frag`), text(`${s.name}.frag2`), bytes(`${s.name}.vtx`), bytes(`${s.name}.idx`)]);
  const n = vtx.byteLength / 64;
  const made = [];
  const make = (d, u) => { const b = buffer(d, u); made.push(b); return b; };
  const attr = make(vtx, STORAGE);
  const elements = make(idx, STORAGE);
  const verts = device.createBuffer({ size: n * STRIDE * 16, usage: STORAGE | COPY_SRC | COPY_DST });
  const vshU = make(packUniforms(vert, 'VshUniforms', s.uniforms), STORAGE);
  const pshU = make(packUniforms(frag, 'PshUniforms', s.uniforms), UNIFORM);
  const range = make(new Uint32Array(jobs(0, n, 0)), STORAGE);

  device.pushErrorScope('validation');
  const comp = device.createComputePipeline({ layout: 'auto', compute: { module: module(translate(computeSource(vert), 'comp')) } });
  const compBind = device.createBindGroup({ layout: comp.getBindGroupLayout(0), entries: entries([[0, vshU], [21, attr], [22, verts], [23, range]]) });

  const depthFormat = s.d16 ? 'depth16unorm' : 'depth32float';
  let asm;
  const pipeline = (fs, depthCompare, depthWriteEnabled) => {
    const { src, reads } = pruneInputs(fs);
    asm = assembly(s, { keep, reads });
    return device.createRenderPipeline({
    layout: 'auto',
    vertex: { module: module(asm.code) },
    fragment: { module: module(translate(src, 'frag')), targets: [{ format: 'rgba8unorm' }] },
    primitive: { topology: asm.topology, unclippedDepth: true },
    depthStencil: { format: depthFormat, depthCompare, depthWriteEnabled },
    });
  };
  const first = pipeline(frag, s.less ? 'less' : 'always', true);
  const second = pipeline(frag2, 'equal', false);

  const usage = GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC;
  const [color, equal] = [0, 1].map(() => device.createTexture({ size: [W, H], format: 'rgba8unorm', usage }));
  const depth = device.createTexture({ size: [W, H], format: depthFormat, usage });

  const e = device.createCommandEncoder();
  const c = e.beginComputePass();
  c.setPipeline(comp);
  c.setBindGroup(0, compBind);
  c.dispatchWorkgroups(Math.ceil(n / 64));
  c.end();
  if (glVertices) {
    const xfb = make(await bytes(`${s.name}.xfb`), COPY_SRC);
    for (let v = 0; v < n; v++) {
      e.copyBufferToBuffer(xfb, v * 32, verts, v * STRIDE * 16, 16);
      e.copyBufferToBuffer(xfb, v * 32 + 16, verts, (v * STRIDE + 9) * 16, 16);
    }
  }
  const params = s.draws.map(([start, count]) => {
    const d = new DataView(new ArrayBuffer(32));
    d.setUint32(0, start, true);
    d.setUint32(4, count, true);
    d.setFloat32(16, W, true);
    d.setFloat32(20, H, true);
    return make(d, UNIFORM);
  });
  for (const [pipe, target, load] of [[first, color, 'clear'], [second, equal, 'load']]) {
    const r = e.beginRenderPass({
      colorAttachments: [{ view: target.createView(), loadOp: 'clear', storeOp: 'store', clearValue: [0, 0, 0, 0] }],
      depthStencilAttachment: { view: depth.createView(), depthLoadOp: load, depthStoreOp: 'store', depthClearValue: 1 },
    });
    r.setPipeline(pipe);
    r.setBindGroup(0, device.createBindGroup({ layout: pipe.getBindGroupLayout(0), entries: entries([[1, pshU]]) }));
    s.draws.forEach(([, count], i) => {
      const list = [[0, params[i]], [1, verts]];
      if (s.indexed) list.push([2, elements]);
      r.setBindGroup(1, device.createBindGroup({ layout: pipe.getBindGroupLayout(1), entries: entries(list) }));
      r.draw(asm.vertices(count));
    });
    r.end();
  }
  device.queue.submit([e.finish()]);
  const err = await device.popErrorScope();
  if (err) throw new Error(err.message);
  const raw = await readback(depth, 'depth-only', s.d16 ? 2 : 4);
  const copy = device.createBuffer({ size: verts.size, usage: COPY_DST | MAP_READ });
  const ce = device.createCommandEncoder();
  ce.copyBufferToBuffer(verts, 0, copy, 0, verts.size);
  device.queue.submit([ce.finish()]);
  await copy.mapAsync(GPUMapMode.READ);
  const result = {
    stored: new Float32Array(copy.getMappedRange().slice(0)),
    color: new Uint8Array(await readback(color, 'all', 4)),
    equal: new Uint8Array(await readback(equal, 'all', 4)),
    depth: s.d16 ? Uint32Array.from(new Uint16Array(raw)) : Uint32Array.from(new Float32Array(raw), (v) => Math.round(v * 16777215)),
  };
  for (const b of [...made, copy, verts, color, equal, depth]) b.destroy();
  return result;
}

// Drawn pixels of `a` with no drawn pixel of `b` within one pixel.
function unmatched(a, b) {
  let bad = 0;
  for (let i = 0; i < W * H; i++) {
    if (!a[i] || b[i]) continue;
    const x = i % W;
    const y = (i / W) | 0;
    let ok = false;
    for (let v = Math.max(0, y - 1); v <= Math.min(H - 1, y + 1); v++) {
      for (let u = Math.max(0, x - 1); u <= Math.min(W - 1, x + 1); u++) ok ||= !!b[v * W + u];
    }
    if (!ok) bad++;
  }
  return bad;
}

function compare(s, web, gl) {
  const wc = new Uint8Array(W * H);
  const gc = new Uint8Array(W * H);
  const r = { name: s.name, group: s.group, prim: s.prim, poly: s.poly, smooth: s.smooth, zpersp: s.zpersp, d16: s.d16, offset: s.offset,
    covered: 0, onlyWeb: 0, onlyGl: 0, both: 0, depthSame: 0, depthOne: 0, depthMore: 0, depthMax: 0,
    colourSame: 0, colourOne: 0, colourMore: 0, colourMax: 0, equalMissing: 0, equalMissingGl: 0, examples: [] };
  for (let i = 0; i < W * H; i++) {
    const a = wc[i] = web.color[i * 4 + 3] ? 1 : 0;
    const b = gc[i] = gl.color[i * 4 + 3] ? 1 : 0;
    if (a && !web.equal[i * 4 + 3]) r.equalMissing++;
    if (b && !gl.equal[i * 4 + 3]) r.equalMissingGl++;
    if (b) r.covered++;
    if (a && !b) r.onlyWeb++;
    if (b && !a) r.onlyGl++;
    if (!(a && b)) continue;
    r.both++;
    const dz = Math.abs(web.depth[i] - gl.depth[i]);
    if (dz === 0) r.depthSame++; else if (dz === 1) r.depthOne++; else r.depthMore++;
    r.depthMax = Math.max(r.depthMax, dz);
    let dc = 0;
    for (let k = 0; k < 4; k++) dc = Math.max(dc, Math.abs(web.color[i * 4 + k] - gl.color[i * 4 + k]));
    if (dc === 0) r.colourSame++; else if (dc === 1) r.colourOne++; else r.colourMore++;
    r.colourMax = Math.max(r.colourMax, dc);
    if ((dz > 1 || dc > 1) && r.examples.length < 4) {
      r.examples.push({ x: i % W, y: (i / W) | 0, web: [web.depth[i], ...web.color.subarray(i * 4, i * 4 + 3)], gl: [gl.depth[i], ...gl.color.subarray(i * 4, i * 4 + 3)] });
    }
  }
  r.farWeb = unmatched(wc, gc);
  r.farGl = unmatched(gc, wc);
  return r;
}

window.scene = async (i) => {
  const s = manifest.scenes[i];
  const [web, c, d, q] = await Promise.all([renderScene(s), bytes(`${s.name}.color`), bytes(`${s.name}.depth`), bytes(`${s.name}.equal`)]);
  return compare(s, web, { color: new Uint8Array(c), depth: new Uint32Array(d), equal: new Uint8Array(q) });
};

// OpenGL on the left, WebGPU on the right.
window.picture = async (i) => {
  const s = manifest.scenes[i];
  const web = await renderScene(s);
  const gl = new Uint8Array(await bytes(`${s.name}.color`));
  const canvas = new OffscreenCanvas(W * 2, H);
  const ctx = canvas.getContext('2d');
  for (const [k, px] of [[0, gl], [1, web.color]]) ctx.putImageData(new ImageData(new Uint8ClampedArray(px), W, H), k * W, 0);
  const png = new Uint8Array(await (await canvas.convertToBlob()).arrayBuffer());
  let s64 = '';
  for (let k = 0; k < png.length; k += 8192) s64 += String.fromCharCode(...png.subarray(k, k + 8192));
  return btoa(s64);
};
