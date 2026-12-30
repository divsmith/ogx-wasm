// Capability probe for WebGPU in Chrome. Everything is read from the live API.
const out = {
  userAgent: navigator.userAgent,
  secureContext: window.isSecureContext,
  crossOriginIsolated: window.crossOriginIsolated,
  hasNavigatorGpu: 'gpu' in navigator && !!navigator.gpu,
  webgpuErrors: [],
};
if (typeof navigator.gpu !== 'undefined') {
  const gpu = navigator.gpu;
  out.wgslLanguageFeatures = gpu.wgslLanguageFeatures ? [...gpu.wgslLanguageFeatures] : null;
  out.preferredCanvasFormat = gpu.getPreferredCanvasFormat();
  out.jspi = {
    Suspending: typeof WebAssembly.Suspending,
    promising: typeof WebAssembly.promising,
  };

  for (const powerPreference of ['high-performance', 'low-power']) {
    try {
      const t0 = performance.now();
      const adapter = await gpu.requestAdapter({ powerPreference });
      const ms = +(performance.now() - t0).toFixed(2);
      if (!adapter) {
        out.webgpuErrors.push(`requestAdapter(${powerPreference}): null`);
        out[`adapter_${powerPreference}`] = null;
        continue;
      }
      const info = adapter.info || {};
      const a = {
        ms,
        info: {
          vendor: info.vendor,
          architecture: info.architecture,
          device: info.device,
          description: info.description,
          isFallbackAdapter: adapter.info?.isFallbackAdapter ?? adapter.isFallbackAdapter ?? null,
        },
        features: [...adapter.features].sort(),
        limits: {},
        isFallbackAdapter: adapter.isFallbackAdapter,
      };
      const limitNames = [
        'maxTextureDimension1D', 'maxTextureDimension2D', 'maxTextureDimension3D', 'maxTextureArrayLayers',
        'maxBindGroups', 'maxBindGroupsPlusVertexBuffers', 'maxBindingsPerBindGroup', 'maxDynamicUniformBuffersPerPipelineLayout',
        'maxDynamicStorageBuffersPerPipelineLayout', 'maxSampledTexturesPerShaderStage', 'maxSamplersPerShaderStage',
        'maxStorageBuffersPerShaderStage', 'maxStorageTexturesPerShaderStage', 'maxUniformBuffersPerShaderStage',
        'maxUniformBufferBindingSize', 'maxStorageBufferBindingSize', 'minUniformBufferOffsetAlignment',
        'minStorageBufferOffsetAlignment', 'maxVertexBuffers', 'maxBufferSize', 'maxVertexAttributes',
        'maxVertexBufferArrayStride', 'maxInterStageShaderVariables', 'maxColorAttachments', 'maxColorAttachmentBytesPerSample',
        'maxComputeWorkgroupStorageSize', 'maxComputeInvocationsPerWorkgroup', 'maxComputeWorkgroupSizeX',
        'maxComputeWorkgroupSizeY', 'maxComputeWorkgroupSizeZ', 'maxComputeWorkgroupsPerDimension',
      ];
      for (const k of limitNames) {
        try { a.limits[k] = adapter.limits[k]; } catch (e) { a.limits[k] = `ERR ${e.message}`; }
      }
      a.limitKeys = Object.keys(adapter.limits);
      out[`adapter_${powerPreference}`] = a;
      if (powerPreference === 'high-performance') {
        const reqFeatures = [];
        for (const f of ['texture-compression-bc', 'depth-clip-control', 'timestamp-query', 'shader-f16', 'float32-filterable', 'depth32float-stencil8']) {
          if (adapter.features.has(f)) reqFeatures.push(f);
        }
        try {
          const t1 = performance.now();
          const device = await adapter.requestDevice({ requiredFeatures: reqFeatures });
          a.deviceCreateMs = +(performance.now() - t1).toFixed(2);
          a.requestedDeviceFeatures = reqFeatures;
          device.lost.then((l) => { out.deviceLost = { reason: l.reason, message: l.message }; });

          // Real createTexture attempts.
          const fmtTests = [
            'rgba8unorm', 'rgba8unorm-srgb', 'bgra8unorm', 'bgra8unorm-srgb',
            'r8unorm', 'r8uint', 'rg8unorm', 'rgba16float', 'r16float', 'rg16float',
            'r32float', 'rg32float', 'rgba32float', 'r32uint', 'rgba32uint',
            'rgb10a2unorm', 'rg11b10ufloat',
            'bc1-rgba-unorm', 'bc1-rgba-unorm-srgb', 'bc2-rgba-unorm', 'bc2-rgba-unorm-srgb',
            'bc3-rgba-unorm', 'bc3-rgba-unorm-srgb', 'bc4-r-unorm', 'bc5-rg-unorm',
            'bc6h-rgb-ufloat', 'bc7-rgba-unorm', 'etc2-rgb8unorm', 'astc-4x4-unorm',
            'depth16unorm', 'depth24plus', 'depth24plus-stencil8', 'depth32float', 'stencil8',
            'depth32float-stencil8',
          ];
          a.textureCreate = {};
          for (const fmt of fmtTests) {
            try {
              const tex = device.createTexture({
                size: [4, 4], format: fmt, usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
              });
              a.textureCreate[fmt] = { ok: true };
              tex.destroy();
            } catch (e) {
              a.textureCreate[fmt] = { ok: false, error: `${e.name}: ${e.message}` };
            }
          }

          async function withScope(dev, fn) {
            dev.pushErrorScope('validation');
            let syncError = null;
            try { await fn(dev); } catch (e) { syncError = `${e.name}: ${e.message}`; }
            const scoped = await dev.popErrorScope();
            if (syncError) {
              // Prefer the validation message when the sync throw was just a wrapper (e.g.
              // "createRenderPipeline is invalid"); keep both.
              return { ok: false, error: scoped ? `${scoped.message}` : syncError };
            }
            if (scoped) return { ok: false, error: `${scoped.message}` };
            return { ok: true };
          }

          const vsQuad = `@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { var p = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0)); return vec4f(p[i], 0.0, 1.0); }`;
          const fsConst = `@fragment fn fs() -> @location(0) vec4f { return vec4f(1.0); }`;
          const makeProbes = (device) => ({
            colorRender: async (fmt) => {
              const mod = device.createShaderModule({ code: `${vsQuad}\n${fsConst}` });
              device.createRenderPipeline({ layout: 'auto', vertex: { module: mod, entryPoint: 'vs' }, fragment: { module: mod, entryPoint: 'fs', targets: [{ format: fmt }] } });
            },
            colorBlend: async (fmt) => {
              const mod = device.createShaderModule({ code: `${vsQuad}\n${fsConst}` });
              device.createRenderPipeline({ layout: 'auto', vertex: { module: mod, entryPoint: 'vs' }, fragment: { module: mod, entryPoint: 'fs', targets: [{ format: fmt, blend: { color: { srcFactor: 'src-alpha', dstFactor: 'one-minus-src-alpha', operation: 'add' }, alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' } } }] } });
            },
            colorMsaa4: async (fmt) => {
              const mod = device.createShaderModule({ code: `${vsQuad}\n${fsConst}` });
              device.createRenderPipeline({ layout: 'auto', vertex: { module: mod, entryPoint: 'vs' }, fragment: { module: mod, entryPoint: 'fs', targets: [{ format: fmt }] }, multisample: { count: 4 } });
            },
            depthTarget: async (fmt) => {
              const mod = device.createShaderModule({ code: `${vsQuad}\n${fsConst}` });
              device.createRenderPipeline({ layout: 'auto', vertex: { module: mod, entryPoint: 'vs' }, fragment: { module: mod, entryPoint: 'fs', targets: [{ format: 'rgba8unorm' }] }, depthStencil: { format: fmt, depthWriteEnabled: true, depthCompare: 'less' } });
            },
            sampleLoad: async (fmt) => {
              const tex = device.createTexture({ size: [4, 4], format: fmt, usage: GPUTextureUsage.TEXTURE_BINDING });
              const mod = device.createShaderModule({ code: `${vsQuad}\n@group(0) @binding(0) var t: texture_2d<f32>;\n@fragment fn fs() -> @location(0) vec4f { return textureLoad(t, vec2i(0, 0), 0); }` });
              const pl = device.createRenderPipeline({ layout: 'auto', vertex: { module: mod, entryPoint: 'vs' }, fragment: { module: mod, entryPoint: 'fs', targets: [{ format: 'rgba8unorm' }] } });
              device.createBindGroup({ layout: pl.getBindGroupLayout(0), entries: [{ binding: 0, resource: tex.createView() }] });
              tex.destroy();
            },
            sampleFilterLinear: async (fmt) => {
              const tex = device.createTexture({ size: [4, 4], format: fmt, usage: GPUTextureUsage.TEXTURE_BINDING });
              const mod = device.createShaderModule({ code: `${vsQuad}\n@group(0) @binding(0) var t: texture_2d<f32>;\n@group(0) @binding(1) var s: sampler;\n@fragment fn fs() -> @location(0) vec4f { return textureSample(t, s, vec2f(0.5)); }` });
              const pl = device.createRenderPipeline({ layout: 'auto', vertex: { module: mod, entryPoint: 'vs' }, fragment: { module: mod, entryPoint: 'fs', targets: [{ format: 'rgba8unorm' }] } });
              device.createBindGroup({ layout: pl.getBindGroupLayout(0), entries: [{ binding: 0, resource: tex.createView() }, { binding: 1, resource: device.createSampler({ magFilter: 'linear', minFilter: 'linear' }) }] });
              tex.destroy();
            },
            sampleFilterNearest: async (fmt) => {
              const tex = device.createTexture({ size: [4, 4], format: fmt, usage: GPUTextureUsage.TEXTURE_BINDING });
              const mod = device.createShaderModule({ code: `${vsQuad}\n@group(0) @binding(0) var t: texture_2d<f32>;\n@group(0) @binding(1) var s: sampler;\n@fragment fn fs() -> @location(0) vec4f { return textureSample(t, s, vec2f(0.5)); }` });
              const pl = device.createRenderPipeline({ layout: 'auto', vertex: { module: mod, entryPoint: 'vs' }, fragment: { module: mod, entryPoint: 'fs', targets: [{ format: 'rgba8unorm' }] } });
              device.createBindGroup({ layout: pl.getBindGroupLayout(0), entries: [{ binding: 0, resource: tex.createView() }, { binding: 1, resource: device.createSampler({ magFilter: 'nearest', minFilter: 'nearest' }) }] });
              tex.destroy();
            },
            storageWrite: async (fmt) => {
              const mod = device.createShaderModule({ code: `@group(0) @binding(0) var t: texture_storage_2d<${fmt}, write>;\n@compute @workgroup_size(1) fn main() { textureStore(t, vec2i(0, 0), vec4f(0.0)); }` });
              device.createComputePipeline({ layout: 'auto', compute: { module: mod, entryPoint: 'main' } });
            },
            storageReadWrite: async (fmt) => {
              const mod = device.createShaderModule({ code: `@group(0) @binding(0) var t: texture_storage_2d<${fmt}, read_write>;\n@compute @workgroup_size(1) fn main() { let v = textureLoad(t, vec2i(0, 0)); textureStore(t, vec2i(0, 0), v); }` });
              device.createComputePipeline({ layout: 'auto', compute: { module: mod, entryPoint: 'main' } });
            },
          });

          const probeFormats = [
            'rgba8unorm', 'rgba8unorm-srgb', 'bgra8unorm', 'bgra8unorm-srgb', 'r8unorm', 'r8uint', 'rg8unorm',
            'rgba16float', 'r16float', 'rg16float', 'r32float', 'rg32float', 'rgba32float', 'r32uint', 'rgba32uint',
            'rgb10a2unorm', 'rg11b10ufloat',
            'bc1-rgba-unorm', 'bc2-rgba-unorm', 'bc3-rgba-unorm', 'bc4-r-unorm', 'bc5-rg-unorm', 'bc7-rgba-unorm',
            'depth16unorm', 'depth24plus', 'depth24plus-stencil8', 'depth32float', 'stencil8',
          ];
          const probes = makeProbes(device);
          a.formatProbes = {};
          for (const fmt of probeFormats) {
            const r = {};
            for (const [kind, fn] of Object.entries(probes)) {
              r[kind] = await withScope(device, () => fn(fmt));
            }
            a.formatProbes[fmt] = r;
          }

          // Feature-gated formats: request a fresh adapter per feature (an adapter can
          // only produce one device).
          const extra = {};
          for (const [feature, fmts] of Object.entries({
            'depth32float-stencil8': ['depth32float-stencil8'],
            'texture-compression-etc2': ['etc2-rgb8unorm'],
            'texture-compression-astc': ['astc-4x4-unorm'],
            'rg11b10ufloat-renderable': ['rg11b10ufloat'],
          })) {
            if (!adapter.features.has(feature)) { extra[feature] = { available: false }; continue; }
            try {
              const ad2 = await gpu.requestAdapter({ powerPreference });
              const dev2 = await ad2.requestDevice({ requiredFeatures: [feature] });
              const p2 = makeProbes(dev2);
              const res = {};
              for (const fmt of fmts) {
                res[fmt] = {
                  createTexture: await withScope(dev2, (d) => {
                    const t = d.createTexture({ size: [4, 4], format: fmt, usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_DST });
                    t.destroy();
                  }),
                };
                for (const kind of ['colorRender', 'colorBlend', 'depthTarget', 'sampleLoad', 'sampleFilterLinear', 'storageWrite']) {
                  res[fmt][kind] = await withScope(dev2, () => p2[kind](fmt));
                }
              }
              extra[feature] = { available: true, fmts: res };
              dev2.destroy();
            } catch (e) {
              extra[feature] = { available: true, error: `${e.name}: ${e.message}` };
            }
          }
          a.featureGatedFormats = extra;

          device.destroy();
        } catch (e) {
          a.deviceError = `${e.name}: ${e.message}`;
        }
      }
    } catch (e) {
      out.webgpuErrors.push(`requestAdapter(${powerPreference}) threw ${e.name}: ${e.message}`);
    }
  }
}
window.__result = out;
document.getElementById('out').textContent = JSON.stringify(out, null, 2);
window.__done = true;
