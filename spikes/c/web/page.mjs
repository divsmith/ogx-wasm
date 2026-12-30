// Main-thread driver: timing runs in workers, validation on a WebGPU device.
let nextId = 0;

function newWorker(query = '') {
  return new Worker(new URL(`./worker.mjs${query}`, import.meta.url), { type: 'module' });
}

function call(worker, msg) {
  return new Promise((resolve) => {
    const id = ++nextId;
    const done = (r) => {
      worker.removeEventListener('message', onmsg);
      worker.removeEventListener('error', onerr);
      resolve(r);
    };
    const onmsg = ({ data }) => data.id === id && done(data);
    const onerr = (e) => done({ ok: false, fatal: true, error: `worker ${e.message}` });
    worker.addEventListener('message', onmsg);
    worker.addEventListener('error', onerr);
    worker.postMessage({ id, ...msg });
  });
}

let warm = null;
window.translateWarm = async (msg, iterations) => {
  warm ||= newWorker();
  const times = [];
  let last;
  for (let i = 0; i < iterations; i++) {
    last = await call(warm, msg);
    if (last.fatal) {
      warm.terminate();
      warm = null;
      break;
    }
    times.push(last);
  }
  const { spv, ...rest } = last;
  return {
    ...rest,
    spvB64: spv ? btoa(Array.from(spv, (b) => String.fromCharCode(b)).join('')) : null,
    totals: times.map((t) => t.totalMs),
    glslang: times.map((t) => t.glslangMs),
    naga: times.map((t) => t.nagaMs ?? 0),
  };
};

// First call on a fresh worker: spawn + module fetch/compile/init + translate.
window.translatePrewarmed = async (msg) => {
  const w = newWorker('?prewarm=1');
  const r = await call(w, msg);
  w.terminate();
  return { ok: r.ok, initMs: r.initMs, translateMs: r.totalMs };
};

window.translateCold = async (msg) => {
  const t0 = performance.now();
  const w = newWorker();
  const r = await call(w, msg);
  const wallMs = performance.now() - t0;
  w.terminate();
  return { ok: r.ok, wallMs, initMs: r.initMs, translateMs: r.totalMs, error: r.error };
};

let device;
window.initGpu = async () => {
  const adapter = await navigator.gpu?.requestAdapter();
  if (!adapter) return null;
  device = await adapter.requestDevice();
  const i = adapter.info;
  return {
    vendor: i.vendor, architecture: i.architecture, description: i.description,
    wgslFeatures: [...navigator.gpu.wgslLanguageFeatures],
  };
};

async function checkModule(code) {
  const t0 = performance.now();
  device.pushErrorScope('validation');
  const module = device.createShaderModule({ code });
  const info = await module.getCompilationInfo();
  const err = await device.popErrorScope();
  const messages = info.messages.filter((m) => m.type === 'error')
    .map((m) => `${m.lineNum}:${m.linePos} ${m.message}`);
  if (err && !messages.length) messages.push(err.message);
  return { module, ms: performance.now() - t0, messages };
}

const FORMAT = { 'f32': 'float32', 'i32': 'sint32', 'u32': 'uint32' };
function vertexBuffers(code) {
  const head = code.match(/@vertex\s*\nfn main\((.*)\)\s*(?:->|\{)/)?.[1] ?? '';
  return [...head.matchAll(/@location\((\d+)\) \w+: (?:vec(\d)<(\w+)>|(\w+))/g)].map((m) => {
    const n = m[2] ? Number(m[2]) : 1;
    const t = m[3] || m[4];
    return {
      arrayStride: 16,
      attributes: [{ shaderLocation: Number(m[1]), offset: 0, format: n > 1 ? `${FORMAT[t]}x${n}` : FORMAT[t] }],
    };
  });
}

window.validate = async (wgsl) => {
  const r = await checkModule(wgsl);
  return { ms: r.ms, errors: r.messages };
};

window.pipeline = async (vsCode, fsCode) => {
  const vs = await checkModule(vsCode);
  const fs = await checkModule(fsCode);
  if (vs.messages.length || fs.messages.length) {
    return { ok: false, errors: [...vs.messages, ...fs.messages] };
  }
  const buffers = vertexBuffers(vsCode);
  // maxVertexBuffers is 8, so put all attributes in one buffer.
  const attributes = buffers.map((b, i) => ({ ...b.attributes[0], offset: i * 16 }));
  const t0 = performance.now();
  try {
    await device.createRenderPipelineAsync({
      layout: 'auto',
      vertex: {
        module: vs.module,
        buffers: attributes.length ? [{ arrayStride: 256, attributes }] : [],
      },
      fragment: { module: fs.module, targets: [{ format: 'rgba8unorm' }] },
      depthStencil: { format: 'depth24plus-stencil8', depthWriteEnabled: true, depthCompare: 'less' },
      primitive: { topology: 'triangle-list' },
    });
  } catch (e) {
    return { ok: false, errors: [e.message], ms: performance.now() - t0 };
  }
  return { ok: true, errors: [], ms: performance.now() - t0 };
};
window.spikeReady = true;
