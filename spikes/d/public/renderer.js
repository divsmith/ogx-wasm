// "Renderer" worker: owns the GPUDevice. It only ever uses Atomics.waitAsync, so it
// never blocks on the machine worker.
import { W, H, FRAME_BYTES, MIB, SRC_OFF, SRC_BYTES, READBACK_OFF, REQ, DONE, MODE, STATUS,
  CHANNEL, MODE_RENDER, MODE_UNDER_LOAD, TICK, T_WAKE, T_SUBMIT, T_MAPPED, T_DONE, clearColour, triColour, now } from './shared.js';

let device, queue, memory, ctrl, stamps, port;
const tickSlot = new Int32Array(new SharedArrayBuffer(4)); // never notified: a sub-ms timer
const errors = [];
let frame; // readback resources

async function init(m) {
  ({ memory, port } = m); ctrl = new Int32Array(m.ctrl); stamps = new Float64Array(m.stamps);
  const adapter = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
  if (!adapter) throw new Error('no WebGPU adapter');
  device = await adapter.requestDevice({ requiredFeatures: ['texture-compression-bc'] });
  queue = device.queue;
  device.addEventListener('uncapturederror', (e) => errors.push(e.error.message));
  device.lost.then((l) => errors.push(`device lost: ${l.message}`));
  const i = adapter.info;
  return {
    hasMapSync: 'mapSync' in GPUBuffer.prototype,
    vendor: i.vendor, architecture: i.architecture, device: i.device, description: i.description,
    isFallbackAdapter: i.isFallbackAdapter ?? adapter.isFallbackAdapter ?? null,
    features: [...adapter.features].sort(),
  };
}

const fence = async (encoder) => { queue.submit([encoder.finish()]); await queue.onSubmittedWorkDone(); };

async function mapCopy(srcBuf, size) {
  const b = device.createBuffer({ size, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
  const e = device.createCommandEncoder();
  e.copyBufferToBuffer(srcBuf, 0, b, 0, size);
  queue.submit([e.finish()]);
  await b.mapAsync(GPUMapMode.READ);
  const out = new Uint8Array(b.getMappedRange().slice(0));
  b.destroy();
  return out;
}

async function writeBufferTests(cfg) {
  const total = 16 * MIB;
  const dst = device.createBuffer({ size: total, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.COPY_SRC });
  const scratch = device.createBuffer({ size: 16, usage: GPUBufferUsage.COPY_DST });
  const shared = new Uint8Array(memory.buffer, SRC_OFF, SRC_BYTES);
  const plain = new Uint8Array(SRC_BYTES); plain.set(shared);
  const barrier = () => { const e = device.createCommandEncoder(); e.copyBufferToBuffer(dst, 0, scratch, 0, 16); return fence(e); };
  const cases = [];
  for (const [source, view] of [['shared', shared], ['non-shared', plain]]) {
    const chunks = source === 'shared' ? cfg.chunks : [65536, MIB, 4 * MIB];
    for (const chunk of chunks) {
      const n = total / chunk;
      // (a) batch: 16 MiB in `chunk`-sized writes, then one fence.
      const batchMs = []; let lastBase = 0;
      for (let s = 0; s < cfg.uploadWarmup + cfg.uploadSamples; s++) {
        lastBase = (s % 3) * total;
        const t0 = performance.now();
        for (let i = 0; i < n; i++) queue.writeBuffer(dst, i * chunk, view, lastBase + i * chunk, chunk);
        await barrier();
        if (s >= cfg.uploadWarmup) batchMs.push(performance.now() - t0);
      }
      const got = await mapCopy(dst, total);
      const g = new Uint32Array(got.buffer), x = new Uint32Array(shared.buffer, SRC_OFF + lastBase, total / 4);
      let mismatches = 0; for (let i = 0; i < g.length; i++) if (g[i] !== x[i]) mismatches++;
      // (b) single write + fence latency.
      const singleMs = [];
      for (let s = 0; s < cfg.uploadWarmup + cfg.singleSamples; s++) {
        const t0 = performance.now();
        queue.writeBuffer(dst, 0, view, (s % Math.min(8, SRC_BYTES / chunk)) * chunk, chunk);
        await barrier();
        if (s >= cfg.uploadWarmup) singleMs.push(performance.now() - t0);
      }
      cases.push({ kind: 'writeBuffer', source, chunk, bytesPerBatch: total, batchMs, singleMs, mismatches });
    }
  }
  dst.destroy(); scratch.destroy();
  return cases;
}

const BC = { 'bc1-rgba-unorm': 8, 'bc2-rgba-unorm': 16, 'bc3-rgba-unorm': 16 };
const expand5 = (v) => (v << 3) | (v >> 2), expand6 = (v) => (v << 2) | (v >> 4);
const blockValues = (bx, by) => ({ r: bx & 31, g: (by ^ bx) & 63, b: by & 31, a: (bx + by) & 15 });

// Blocks whose every texel uses endpoint 0, so the decoded value is exact.
function bcPattern(format, size) {
  const bs = BC[format], nb = size / 4;
  const sab = new SharedArrayBuffer(nb * nb * bs), dv = new DataView(sab);
  for (let by = 0; by < nb; by++) for (let bx = 0; bx < nb; bx++) {
    let o = (by * nb + bx) * bs;
    const { r, g, b, a } = blockValues(bx, by);
    if (format === 'bc2-rgba-unorm') { for (let k = 0; k < 8; k++) dv.setUint8(o + k, a * 17); o += 8; }
    else if (format === 'bc3-rgba-unorm') { dv.setUint8(o, a * 17); dv.setUint8(o + 1, 0); o += 8; }
    dv.setUint16(o, (r << 11) | (g << 5) | b, true);
  }
  return new Uint8Array(sab);
}

async function bcVerify(format, size) {
  const tex = device.createTexture({ size: [size, size], format, usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST });
  const data = bcPattern(format, size);
  queue.writeTexture({ texture: tex }, data, { bytesPerRow: (size / 4) * BC[format], rowsPerImage: size / 4 }, [size, size]);
  const rt = device.createTexture({ size: [size, size], format: 'rgba8unorm', usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC });
  const module = device.createShaderModule({ code: `
    @group(0) @binding(0) var t: texture_2d<f32>;
    @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
      var p = array<vec2f,3>(vec2f(-1,-1), vec2f(3,-1), vec2f(-1,3)); return vec4f(p[i], 0, 1); }
    @fragment fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f { return textureLoad(t, vec2i(p.xy), 0); }` });
  const p = device.createRenderPipeline({ layout: 'auto', vertex: { module }, fragment: { module, targets: [{ format: 'rgba8unorm' }] } });
  const bg = device.createBindGroup({ layout: p.getBindGroupLayout(0), entries: [{ binding: 0, resource: tex.createView() }] });
  const buf = device.createBuffer({ size: size * size * 4, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
  const e = device.createCommandEncoder();
  const pass = e.beginRenderPass({ colorAttachments: [{ view: rt.createView(), loadOp: 'clear', storeOp: 'store' }] });
  pass.setPipeline(p); pass.setBindGroup(0, bg); pass.draw(3); pass.end();
  e.copyTextureToBuffer({ texture: rt }, { buffer: buf, bytesPerRow: size * 4 }, [size, size]);
  queue.submit([e.finish()]);
  await buf.mapAsync(GPUMapMode.READ);
  const px = new Uint8Array(buf.getMappedRange());
  let mismatches = 0;
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
    const { r, g, b, a } = blockValues(x >> 2, y >> 2), o = (y * size + x) * 4;
    const want = [expand5(r), expand6(g), expand5(b), format === 'bc1-rgba-unorm' ? 255 : a * 17];
    for (let c = 0; c < 4; c++) if (Math.abs(px[o + c] - want[c]) > 1) { mismatches++; break; }
  }
  buf.destroy(); tex.destroy(); rt.destroy();
  return mismatches;
}

async function bcTests(cfg) {
  const cases = [];
  const scratch = device.createBuffer({ size: 256, usage: GPUBufferUsage.COPY_DST });
  for (const format of Object.keys(BC)) for (const size of cfg.bcSizes) {
    const bytes = (size / 4) * (size / 4) * BC[format];
    const perBatch = Math.ceil((16 * MIB) / bytes);
    const textures = Array.from({ length: 8 }, () => device.createTexture({ size: [size, size], format, usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST | GPUTextureUsage.COPY_SRC }));
    const src = new Uint8Array(memory.buffer, SRC_OFF, SRC_BYTES);
    const layoutFor = (k) => ({ offset: (k * bytes) % (SRC_BYTES - bytes), bytesPerRow: (size / 4) * BC[format], rowsPerImage: size / 4 });
    const barrier = (t) => { const e = device.createCommandEncoder(); e.copyTextureToBuffer({ texture: t }, { buffer: scratch, bytesPerRow: 256 }, [4, 4]); return fence(e); };
    const batchMs = [], singleMs = [];
    for (let s = 0; s < cfg.uploadWarmup + cfg.uploadSamples; s++) {
      const t0 = performance.now();
      for (let i = 0; i < perBatch; i++) queue.writeTexture({ texture: textures[i % 8] }, src, layoutFor(s + i), [size, size]);
      await barrier(textures[(perBatch - 1) % 8]);
      if (s >= cfg.uploadWarmup) batchMs.push(performance.now() - t0);
    }
    for (let s = 0; s < cfg.uploadWarmup + cfg.singleSamples; s++) {
      const t0 = performance.now();
      queue.writeTexture({ texture: textures[s % 8] }, src, layoutFor(s), [size, size]);
      await barrier(textures[s % 8]);
      if (s >= cfg.uploadWarmup) singleMs.push(performance.now() - t0);
    }
    textures.forEach((t) => t.destroy());
    cases.push({ kind: format, source: 'shared', size, chunk: bytes, bytesPerBatch: perBatch * bytes, batchMs, singleMs, mismatches: await bcVerify(format, size) });
  }
  scratch.destroy();
  return cases;
}

function setupFrame() {
  const module = device.createShaderModule({ code: `
    @group(0) @binding(0) var<uniform> c: vec4f;
    @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
      var p = array<vec2f,3>(vec2f(-1,-1), vec2f(1,-1), vec2f(-1,1)); return vec4f(p[i], 0, 1); }
    @fragment fn fs() -> @location(0) vec4f { return c; }` });
  const pipeline = device.createRenderPipeline({ layout: 'auto', vertex: { module }, fragment: { module, targets: [{ format: 'rgba8unorm' }] } });
  const uniform = device.createBuffer({ size: 16, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
  const loadBuf = device.createBuffer({ size: 4 * MIB, usage: GPUBufferUsage.COPY_DST });
  const loadTex = device.createTexture({ size: [1024, 1024], format: 'bc3-rgba-unorm', usage: GPUTextureUsage.COPY_DST | GPUTextureUsage.TEXTURE_BINDING });
  const rt = device.createTexture({ size: [W, H], format: 'rgba8unorm', usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC });
  frame = {
    pipeline, uniform, rt, view: rt.createView(), loadBuf, loadTex,
    bind: device.createBindGroup({ layout: pipeline.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: uniform } }] }),
    read: device.createBuffer({ size: FRAME_BYTES, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST }),
  };
}

async function service(seq) {
  stamps[T_WAKE] = now();
  try {
    const mode = Atomics.load(ctrl, MODE);
    if (mode === MODE_UNDER_LOAD) {
      const src = new Uint8Array(memory.buffer, SRC_OFF, SRC_BYTES);
      queue.writeBuffer(frame.loadBuf, 0, src, 0, 4 * MIB);
      queue.writeTexture({ texture: frame.loadTex }, src, { bytesPerRow: 4096, rowsPerImage: 256 }, [1024, 1024]);
    }
    const e = device.createCommandEncoder();
    if (mode === MODE_RENDER || mode === MODE_UNDER_LOAD) {
      queue.writeBuffer(frame.uniform, 0, new Float32Array(triColour(seq).map((v) => v / 255)));
      const [r, g, b, a] = clearColour(seq).map((v) => v / 255);
      const pass = e.beginRenderPass({ colorAttachments: [{ view: frame.view, loadOp: 'clear', storeOp: 'store', clearValue: { r, g, b, a } }] });
      pass.setPipeline(frame.pipeline); pass.setBindGroup(0, frame.bind); pass.draw(3); pass.end();
    }
    e.copyTextureToBuffer({ texture: frame.rt }, { buffer: frame.read, bytesPerRow: W * 4 }, [W, H]);
    queue.submit([e.finish()]);
    stamps[T_SUBMIT] = now();
    const how = Atomics.load(ctrl, TICK);
    if (how === 2) {
      frame.read.mapSync(GPUMapMode.READ); // experimental, flag-gated; blocks the renderer on the GPU only
    } else {
      let pending = true;
      const mapped = frame.read.mapAsync(GPUMapMode.READ).finally(() => { pending = false; });
      // Mitigation under test: an empty submit every ~0.5 ms until the map resolves.
      while (how === 1 && pending) {
        queue.submit([]);
        const w = Atomics.waitAsync(tickSlot, 0, 0, 0.5);
        await Promise.race([w.value, mapped]);
      }
      await mapped;
    }
    stamps[T_MAPPED] = now();
    new Uint8Array(memory.buffer, READBACK_OFF, FRAME_BYTES).set(new Uint8Array(frame.read.getMappedRange()));
    frame.read.unmap();
    stamps[T_DONE] = now();
    Atomics.store(ctrl, STATUS, errors.length ? 1 : 0);
  } catch (err) {
    errors.push(String(err));
    Atomics.store(ctrl, STATUS, 1);
  }
  Atomics.store(ctrl, DONE, seq);
  Atomics.notify(ctrl, DONE);
}

async function serveReadbacks() {
  setupFrame();
  let last = Atomics.load(ctrl, REQ);
  port.onmessage = (e) => { last = e.data; service(e.data); };
  (async () => {
    let seen = last;
    for (;;) {
      const w = Atomics.waitAsync(ctrl, REQ, seen);
      if (w.async) await w.value;
      seen = Atomics.load(ctrl, REQ);
      // postMessage-channel requests are served by port.onmessage instead.
      if (Atomics.load(ctrl, CHANNEL) === 0 && seen !== last) { last = seen; await service(seen); }
    }
  })();
}

self.onmessage = async (e) => {
  try {
    const m = e.data;
    let result = true;
    if (m.cmd === 'init') result = await init(m);
    else if (m.cmd === 'uploads') result = [...await writeBufferTests(m.cfg), ...await bcTests(m.cfg)];
    else if (m.cmd === 'serveReadbacks') await serveReadbacks();
    else if (m.cmd === 'errors') result = errors;
    if (errors.length && m.cmd !== 'errors') throw new Error(errors.join('; '));
    postMessage({ result });
  } catch (err) {
    postMessage({ error: String(err.stack || err) });
  }
};
