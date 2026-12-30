// Source-level rewrites of xemu's GLSL, applied only in the "rewritten" runs.
// Each rule exists because the unmodified text fails somewhere in
// glslang -> naga -> Chrome. Rules that change meaning are flagged `semantic`.

const BITS = `
bool xe_isnan(float x) { return (floatBitsToUint(x) & 0x7FFFFFFFu) > 0x7F800000u; }
bool xe_isinf(float x) { return (floatBitsToUint(x) & 0x7FFFFFFFu) == 0x7F800000u; }
bvec4 xe_isnan(vec4 v) { return greaterThan(floatBitsToUint(v) & uvec4(0x7FFFFFFFu), uvec4(0x7F800000u)); }
`;

export const RULES = [
  {
    id: 'split-samplers',
    why: 'naga spv-in has no combined image samplers',
    semantic: 'binding layout changes: sampler for stage i moves to binding 6+i',
    apply: (src) => src.replace(
      /layout\(binding = (\d+)\) uniform (u?)sampler(2D|3D|Cube) texSamp(\d);/g,
      (_, b, u, dim, i) =>
        `layout(binding = ${b}) uniform ${u}texture${dim} xeTex${i};\n` +
        `layout(binding = ${Number(b) + 4}) uniform sampler xeSmp${i};\n` +
        `#define texSamp${i} ${u}sampler${dim}(xeTex${i}, xeSmp${i})`),
  },
  {
    id: 'isnan-isinf-bits',
    why: 'WGSL has no isNan/isInf; naga cannot emit OpIsNan/OpIsInf',
    semantic: 'WGSL lets implementations assume NaN/Inf never occur; bit tests are not guaranteed to see them',
    apply: (src) => {
      if (!/\bis(nan|inf)\s*\(/.test(src)) return src;
      return src.replace(/\bisnan\s*\(/g, 'xe_isnan(').replace(/\bisinf\s*\(/g, 'xe_isinf(')
        .replace(/^(#version \d+\n)/, `$1${BITS}`);
    },
  },
  {
    id: 'runtime-infinity',
    why: 'constant 1.0/0.0 folds to an Inf literal, which naga and WGSL reject',
    semantic: 'same NaN/Inf caveat; value is produced from a mutable global at run time',
    apply: (src) => src.replace('#define INFINITY (1.0 / 0.0)',
      'uint xe_inf_bits = 0x7F800000u;\n#define INFINITY uintBitsToFloat(xe_inf_bits)'),
  },
  {
    id: 'uint-texture-fetch',
    why: 'WGSL cannot textureSample a uint texture (X8_Y24 depth read through usampler2D)',
    semantic: 'sampler filter/address state is replaced by nearest + clamp-to-edge in the shader',
    apply: (src) => {
      if (!/uniform usampler2D|uniform utexture2D/.test(src)) return src;
      const units = [...src.matchAll(/utexture2D xeTex(\d)/g)].map((m) => m[1]);
      for (const i of units) {
        src = src.replace(new RegExp(`textureProj\\(texSamp${i}, (.*)\\);`, 'g'),
          (_, c) => `xe_ufetch${i}(${c});`)
          .replace(new RegExp(`(#define texSamp${i} .*\n)`), `$1uvec4 xe_ufetch${i}(vec3 p) {\n` +
            `  ivec2 sz = textureSize(texSamp${i}, 0);\n` +
            `  ivec2 t = clamp(ivec2(floor(p.xy / p.z * vec2(sz))), ivec2(0), sz - 1);\n` +
            `  return texelFetch(texSamp${i}, t, 0);\n}\n`);
      }
      return src;
    },
  },
  {
    id: 'pointcoord-to-varying',
    why: 'WGSL has no point_coord builtin',
    semantic: 'the renderer must expand points to quads and write location 13',
    apply: (src) => src.includes('gl_PointCoord')
      ? src.replace(/\bgl_PointCoord\b/g, 'xePointCoord')
        .replace(/^(#version \d+\n)/, '$1layout(location = 13) in vec2 xePointCoord;\n')
      : src,
  },
  {
    id: 'push-constants-to-ubo',
    why: 'WebGPU has no push constants',
    semantic: 'same as xemu with use_push_constants_for_uniform_attrs=false, but in its own block at binding 10',
    apply: (src) => src.replace('layout(push_constant) uniform PushConstants {',
      'layout(binding = 10, std140) uniform PushConstants {'),
  },
  {
    id: 'std140-arrays',
    why: 'naga emits array<f32,N>/array<u32,N>/array<mat2x2,N> with WGSL strides, not the std140 strides xemu fills buffers with (silent data corruption, or rejection without uniform_buffer_standard_layout)',
    semantic: 'none: byte layout is identical to std140',
    apply: (src) => {
      for (const [type, name] of [['float', 'pointParams'], ['float', 'bumpOffset'], ['float', 'bumpScale'],
        ['float', 'texScale'], ['uint', 'colorKey'], ['uint', 'colorKeyMask']]) {
        const decl = new RegExp(`^${type} ${name}\\[(\\d+)\\];`, 'm');
        const m = src.match(decl);
        if (!m) continue;
        const vec = type === 'uint' ? 'uvec4' : 'vec4';
        src = src.replace(decl, `${vec} xe_${name}[${m[1]}];`)
          .replace(new RegExp(`\\b${name}\\[([^\\]]+)\\]`, 'g'), `xe_${name}[$1].x`);
      }
      const mat = /^mat2 bumpMat\[(\d+)\];/m;
      const m = src.match(mat);
      if (m) {
        src = src.replace(mat, `vec4 xe_bumpMat[${2 * m[1]}];`)
          .replace(/\bbumpMat\[(\d+)\]/g, (_, i) => `mat2(xe_bumpMat[${2 * i}].xy, xe_bumpMat[${2 * i + 1}].xy)`);
      }
      return src;
    },
  },
  {
    id: 'runtime-fltmax',
    why: 'naga prints the folded f32::MAX constant as 340282350000000000000000000000000000000f, which Tint rejects ("cannot be represented as f32")',
    semantic: 'none: same bit pattern, produced from a mutable global at run time',
    apply: (src) => src.includes('uintBitsToFloat(0x7F7FFFFFu)')
      ? src.replaceAll('uintBitsToFloat(0x7F7FFFFFu)', 'uintBitsToFloat(xe_fltmax_bits)')
        .replace(/^(#version \d+\n)/, '$1uint xe_fltmax_bits = 0x7F7FFFFFu;\n')
      : src,
  },
  {
    id: 'drop-pointsize',
    why: 'WGSL has no point_size builtin',
    semantic: 'point size is LOST; point primitives need instanced-quad expansion in the renderer',
    apply: (src) => src.replace(/^\s*gl_PointSize = [^;]*;\n/gm, ''),
  },
];

export function rewrite(src, skip = []) {
  const applied = [];
  for (const rule of RULES) {
    if (skip.includes(rule.id)) continue;
    const next = rule.apply(src);
    if (next !== src) applied.push(rule.id);
    src = next;
  }
  return { src, applied };
}
