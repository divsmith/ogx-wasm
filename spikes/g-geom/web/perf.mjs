// GPU time for 100,000 vertices in 200 draws at 640x480, half with a 64-slot vertex
// program and half with lit fixed function, each draw with its own constants.
import { assembly, computeSource, directSource, jobs, pruneInputs, STRIDE } from './shaders.mjs';
import { buffer, device, H, manifest, module, packUniforms, text, translate, W } from './page.mjs';

const DRAWS = 200;
const COLS = 20;
const ROWS = 25; // 500 vertices a draw
const FRAMES = 200;
const WARMUP = 30;
const align = (n) => Math.ceil(n / 256) * 256;

function patches(strip, size) {
  const verts = new Float32Array(DRAWS * COLS * ROWS * 16);
  const idx = [];
  const draws = [];
  for (let d = 0; d < DRAWS; d++) {
    // size 1 is 64 x 72 pixels a patch: three layers over the whole target.
    const [pw, ph] = [64 * size, 72 * size];
    const x0 = ((d * 37) % 97) / 97 * (W - pw);
    const y0 = ((d * 53) % 89) / 89 * (H - ph);
    const base = d * COLS * ROWS;
    for (let v = 0; v < COLS * ROWS; v++) {
      // Strips zigzag between two lines, 10 bands of 50 vertices with a fold at each end.
      const band = (v / 50) | 0;
      const u = strip ? (v % 50) >> 1 : v % COLS;
      const t = strip ? band + (v & 1) : (v / COLS) | 0;
      const sx = x0 + (u * pw) / (strip ? 24 : COLS - 1);
      const sy = y0 + (t * ph) / (strip ? 10 : ROWS - 1);
      const w = 1e5 * (1 + d / 20) * (1 + 0.05 * Math.sin(u + t));
      verts.set([((sx - 320) * w) / 500, ((sy - 240) * w) / 500, w, 1, u / COLS, t / ROWS, 0.5, 1, 0.1, 0.1, 0.1, 1, 0.5, 0.5, 0.5, 1], (base + v) * 16);
    }
    const first = idx.length;
    if (strip) {
      for (let v = 0; v < COLS * ROWS; v++) idx.push(base + v);
    } else {
      for (let t = 0; t + 1 < ROWS; t++) {
        for (let u = 0; u + 1 < COLS; u++) {
          const a = base + t * COLS + u;
          idx.push(a, a + 1, a + COLS, a + COLS, a + 1, a + COLS + 1);
        }
      }
    }
    draws.push([first, idx.length - first, base]);
  }
  return { verts, idx: new Uint32Array(idx), draws };
}

function repeated(one) {
  const step = align(one.byteLength);
  const all = new Uint8Array(step * DRAWS);
  for (let d = 0; d < DRAWS; d++) all.set(new Uint8Array(one), d * step);
  return { step, all };
}

const stats = (list) => {
  const s = [...list].sort((a, b) => a - b);
  const q = (p) => +s[Math.min(s.length - 1, Math.ceil(p * s.length) - 1)].toFixed(3);
  return { p50: q(0.5), p95: q(0.95), max: q(1) };
};

async function measure({ strip, direct, offset = false, size = 1 }) {
  const { COMPUTE, VERTEX, FRAGMENT } = GPUShaderStage;
  const { STORAGE, UNIFORM, COPY_SRC, COPY_DST, MAP_READ, QUERY_RESOLVE, INDEX } = GPUBufferUsage;
  const { verts, idx, draws } = patches(strip, size);
  const c = [...manifest.perfUniforms.c];
  const rows = [500, 0, 0, 0, 0, 500, 0, 0, 0, 0, 16777215, -16777215 * 5000, 0, 0, 1, 0];
  rows.forEach((x, i) => { c[96 * 4 + i] = x; c[i] = x; });
  const uniforms = { ...manifest.perfUniforms, c };
  const sources = await Promise.all([text('perf_program.vert'), text('perf_fixed.vert')]);
  const frag = await text('perf.frag');
  const constants = repeated(packUniforms(sources[0], 'VshUniforms', uniforms, 0.5));
  const attr = buffer(verts, STORAGE);
  const elements = buffer(idx, STORAGE | INDEX);
  const stored = device.createBuffer({ size: DRAWS * COLS * ROWS * STRIDE * 16, usage: STORAGE });
  const vshU = buffer(constants.all, UNIFORM);
  const vsBlock = packUniforms(sources[0], 'VshUniforms', uniforms, 0.5);
  const packed = new Uint8Array(vsBlock.byteLength * DRAWS);
  for (let d = 0; d < DRAWS; d++) packed.set(new Uint8Array(vsBlock), d * vsBlock.byteLength);
  const constB = buffer(packed, STORAGE);
  const tables = [0, 1].map((k) => draws.flatMap(([, , base], d) => ((d & 1) === k ? jobs(base, COLS * ROWS, d) : [])));
  const jobB = tables.map((t) => buffer(new Uint32Array(t), STORAGE));
  const pshU = buffer(packUniforms(frag, 'PshUniforms', uniforms), UNIFORM);
  const params = new DataView(new ArrayBuffer(DRAWS * 256));
  const ranges = new Uint32Array(DRAWS * 64);
  draws.forEach(([first, count, base], d) => {
    params.setUint32(d * 256, first, true);
    params.setUint32(d * 256 + 4, count, true);
    params.setFloat32(d * 256 + 16, W, true);
    params.setFloat32(d * 256 + 20, H, true);
    ranges.set([base, COLS * ROWS], d * 64);
  });
  const paramU = buffer(params, UNIFORM);
  const rangeU = buffer(ranges, UNIFORM);

  const uni = (binding, visibility, dynamic) => ({ binding, visibility, buffer: { type: 'uniform', hasDynamicOffset: dynamic } });
  const sto = (binding, visibility, type = 'read-only-storage') => ({ binding, visibility, buffer: { type } });
  const bgl = (entries) => device.createBindGroupLayout({ entries });
  const bind = (layout, list) => device.createBindGroup({ layout, entries: list.map(([binding, b, size]) => ({ binding, resource: { buffer: b, size } })) });
  const vsSize = packUniforms(sources[0], 'VshUniforms', uniforms).byteLength;

  const compL = bgl([sto(0, COMPUTE), sto(21, COMPUTE), sto(22, COMPUTE, 'storage'), sto(23, COMPUTE)]);
  const fsL = bgl([uni(1, FRAGMENT, false)]);
  const asmL = bgl([uni(0, VERTEX, true), sto(1, VERTEX), sto(2, VERTEX)]);
  const dirL = bgl([uni(0, VERTEX, true), sto(21, VERTEX), uni(23, VERTEX, true)]);
  const layout = (...bindGroupLayouts) => device.createPipelineLayout({ bindGroupLayouts });
  const pruned = pruneInputs(frag);
  const asm = assembly({ prim: strip ? 'triangle_strip' : 'triangles', poly: 'fill', smooth: true, zpersp: true, indexed: true, offset }, { reads: pruned.reads });
  const fragment = { module: module(translate(pruned.src, 'frag')), targets: [{ format: 'rgba8unorm' }] };
  const depthStencil = { format: 'depth32float', depthCompare: 'less', depthWriteEnabled: true };
  const render = (code, groups, topology) => device.createRenderPipelineAsync({
    layout: layout(...groups), vertex: { module: module(code) }, fragment, depthStencil,
    primitive: { topology, unclippedDepth: true, ...(topology === 'triangle-strip' && { stripIndexFormat: 'uint32' }) } });
  const comps = direct ? [] : await Promise.all(sources.map((s) => device.createComputePipelineAsync({
    layout: layout(compL), compute: { module: module(translate(computeSource(s), 'comp')) } })));
  const pipes = direct
    ? await Promise.all(sources.map((s) => render(translate(directSource(s), 'vert'), [fsL, dirL], strip ? 'triangle-strip' : 'triangle-list')))
    : [await render(asm.code, [fsL, asmL], asm.topology)];
  const compB = jobB.map((b) => bind(compL, [[0, constB], [21, attr], [22, stored], [23, b]]));
  const fsB = bind(fsL, [[1, pshU]]);
  const asmB = bind(asmL, [[0, paramU, 32], [1, stored], [2, elements]]);
  const dirB = bind(dirL, [[0, vshU, vsSize], [21, attr], [23, rangeU, 16]]);

  const color = device.createTexture({ size: [W, H], format: 'rgba8unorm', usage: GPUTextureUsage.RENDER_ATTACHMENT });
  const depth = device.createTexture({ size: [W, H], format: 'depth32float', usage: GPUTextureUsage.RENDER_ATTACHMENT });
  const set = device.createQuerySet({ type: 'timestamp', count: 4 });
  const resolve = device.createBuffer({ size: 256, usage: QUERY_RESOLVE | COPY_SRC });
  const read = device.createBuffer({ size: 32, usage: COPY_DST | MAP_READ });
  const total = []; const compute = []; const raster = []; const cpu = [];
  for (let f = 0; f < WARMUP + FRAMES; f++) {
    const t0 = performance.now();
    const e = device.createCommandEncoder();
    if (!direct) {
      const p = e.beginComputePass({ timestampWrites: { querySet: set, beginningOfPassWriteIndex: 0, endOfPassWriteIndex: 1 } });
      comps.forEach((pipe, k) => {
        p.setPipeline(pipe);
        p.setBindGroup(0, compB[k]);
        p.dispatchWorkgroups(tables[k].length / 4);
      });
      p.end();
    }
    const r = e.beginRenderPass({
      colorAttachments: [{ view: color.createView(), loadOp: 'clear', storeOp: 'store' }],
      depthStencilAttachment: { view: depth.createView(), depthLoadOp: 'clear', depthStoreOp: 'store', depthClearValue: 1 },
      timestampWrites: { querySet: set, beginningOfPassWriteIndex: 2, endOfPassWriteIndex: 3 },
    });
    r.setBindGroup(0, fsB);
    if (direct) r.setIndexBuffer(elements, 'uint32');
    else r.setPipeline(pipes[0]);
    draws.forEach(([first, count], d) => {
      if (direct) {
        r.setPipeline(pipes[d & 1]);
        r.setBindGroup(1, dirB, [d * constants.step, d * 256]);
        r.drawIndexed(count, 1, first);
      } else {
        r.setBindGroup(1, asmB, [d * 256]);
        r.draw(asm.vertices(count));
      }
    });
    r.end();
    e.resolveQuerySet(set, 0, 4, resolve, 0);
    e.copyBufferToBuffer(resolve, 0, read, 0, 32);
    device.queue.submit([e.finish()]);
    const t1 = performance.now();
    await read.mapAsync(GPUMapMode.READ);
    const t = new BigUint64Array(read.getMappedRange().slice(0));
    read.unmap();
    if (f < WARMUP) continue;
    const ms = (a, b) => Number(t[b] - t[a]) / 1e6;
    total.push(ms(direct ? 2 : 0, 3));
    if (!direct) compute.push(ms(0, 1));
    raster.push(ms(2, 3));
    cpu.push(t1 - t0);
  }
  for (const b of [constB, ...jobB, attr, elements, stored, vshU, pshU, paramU, rangeU, color, depth, set, resolve, read]) b.destroy();
  return { triangles: draws.reduce((n, [, k]) => n + (strip ? k - 2 : k / 3), 0), gpuMs: stats(total),
    computePassMs: direct ? null : stats(compute), renderPassMs: stats(raster), encodeCpuMs: stats(cpu), series: total.map((x) => +x.toFixed(2)) };
}

window.perf = async () => ({
  vertices: DRAWS * COLS * ROWS, draws: DRAWS, frames: FRAMES,
  indexedMeshes: await measure({ strip: false, direct: false }),
  strips: await measure({ strip: true, direct: false }),
  indexedMeshesTiny: await measure({ strip: false, direct: false, size: 0.05 }),
  indexedMeshesTinyDirect: await measure({ strip: false, direct: true, size: 0.05 }),
  indexedMeshesOffset: await measure({ strip: false, direct: false, offset: true }),
  indexedMeshesDirect: await measure({ strip: false, direct: true }),
  stripsDirect: await measure({ strip: true, direct: true }),
});
window.ready = true;
