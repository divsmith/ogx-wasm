// The design under test, as source text:
//   computeSource() turns xemu's vertex shader into a compute shader that stores its outputs;
//   assembly()      is the WGSL vertex shader that does what xemu's geom.c does.

// vec4s per stored vertex: position, 4 colours, 4 texcoords, vtxPos, (fog, point size).
export const STRIDE = 11;
const ATTRS = [0, 3, 4, 9]; // attributes the scenes supply; the rest hold (0, 0, 0, 1)
const OUT = ['xePosition', 'vtxD0', 'vtxD1', 'vtxB0', 'vtxB1', 'vtxT0', 'vtxT1', 'vtxT2', 'vtxT3', 'vtxPos0'];

const loadAttrs = (index) => Array.from({ length: 16 }, (_, i) => {
  const k = ATTRS.indexOf(i);
  return `  v${i} = ${k < 0 ? 'vec4(0.0, 0.0, 0.0, 1.0)' : `xeAttr[${index} * ${ATTRS.length}u + ${k}u]`};`;
}).join('\n');

// For comparison of cost only: the same program in the vertex stage, with no assembly step.
export function directSource(vert) {
  return vert
    .replace(/^layout\(location = \d+\) in vec4 (v\d+);$/gm, 'vec4 $1;')
    .replace(/^#version 450\n/, `#version 450
layout(set = 1, binding = 21, std430) readonly buffer XeAttr { vec4 xeAttr[]; };
layout(set = 1, binding = 23, std140) uniform XeRange { uvec4 xeRange; };
`)
    .replace(/binding = 0, std140/, 'set = 1, binding = 0, std140')
    .replace('void main() {\n', `void main() {\n  uint xeVertex = uint(gl_VertexIndex);\n${loadAttrs('xeVertex')}\n`);
}

// Draws that share a vertex program share a dispatch, so their constants sit side by side in a
// storage buffer and each workgroup picks its own.
function indexedConstants(src) {
  const block = /layout\(binding = 0, std140\) uniform VshUniforms \{\n([^}]*)\};\n/;
  const members = src.match(block)[1];
  const names = [...members.matchAll(/ (\w+)(?:\[\d+\])?;$/gm)].map((m) => m[1]);
  const rest = src.replace(block, '@BLOCK@')
    .replace(new RegExp(`(?<![.\\w])(${names.join('|')})\\b(?!\\s*\\()`, 'g'), 'xeConstants[xeJob.z].$1');
  return rest.replace('@BLOCK@', `struct XeVsh {\n${members}};
layout(binding = 0, std140) readonly buffer XeConstants { XeVsh xeConstants[]; };
`);
}

// Workgroup records for a run of vertices.
export function jobs(first, count, constants) {
  const list = [];
  for (let at = 0; at < count; at += 64) list.push(first + at, Math.min(64, count - at), constants, 0);
  return list;
}

export function computeSource(vert) {
  const src = indexedConstants(vert)
    .replace(/^layout\(location = \d+\) (?:flat )?out (\w+) (\w+);$/gm, '$1 $2;')
    .replace(/^layout\(location = \d+\) in vec4 (v\d+);$/gm, 'vec4 $1;')
    .replace(/\bgl_Position\b/g, 'xePosition')
    .replace(/\bgl_PointSize\b/g, 'xePointSize')
    .replace(/^#version 450\n/, `#version 450
layout(local_size_x = 64) in;
layout(binding = 21, std430) readonly buffer XeAttr { vec4 xeAttr[]; };
layout(binding = 22, std430) buffer XeOut { vec4 xeOut[]; };
// One record per workgroup: first vertex, vertex count, which constants, and a run-time zero.
layout(binding = 23, std430) readonly buffer XeJobs { uvec4 xeJobs[]; };
uvec4 xeJob;
vec4 xePosition;
float xePointSize;
`)
    .replace('void main() {\n', `void main() {
  xeJob = xeJobs[gl_WorkGroupID.x];
  if (gl_LocalInvocationID.x >= xeJob.y) { return; }
  uint xeVertex = xeJob.x + gl_LocalInvocationID.x;
${loadAttrs('xeVertex')}
`);
  return `${src.slice(0, src.lastIndexOf('}'))}
  uint xeAt = xeVertex * ${STRIDE}u;
${OUT.map((n, i) => `  xeOut[xeAt + ${i}u] = ${n};`).join('\n')}
  xeOut[xeAt + ${OUT.length}u] = vec4(vtxFog, xePointSize, 0.0, 0.0);
}
`;
}

// xemu passes every interpolated value to every pixel shader and lets the driver drop the unused
// ones. Here the renderer has to: returns the shader without them, and the names it still reads.
export function pruneInputs(frag) {
  const reads = new Set();
  const uses = (src, name) => (src.match(new RegExp(`\\b${name}\\b`, 'g')) || []).length;
  let src = frag;
  for (const [line, type, name] of [...frag.matchAll(/^layout\(location = \d+\) (?:flat )?in (\w+) (vtx\w+|triMZ);\n/gm)]) {
    // `vec4 pT1 = vtxT1;` with pT1 never read again does not count as a use.
    const copy = src.match(new RegExp(`^vec4 (\\w+) = .*\\b${name}\\b.*;\\n`, 'm'));
    const dead = uses(src, name) === 1 || (uses(src, name) === 2 && copy && uses(src, copy[1]) === 1);
    if (!dead) { reads.add(name); continue; }
    src = src.replace(line, `const ${type} ${name} = ${type}(0.0);\n`);
  }
  return { src, reads };
}

// What each primitive reads and emits. `input` gives the element numbers of primitive `p`;
// `emit` lists the corners of each output triangle, line or point, as indices into the input;
// `plane` names the three inputs whose plane supplies depth and slope. All from geom.c.
const TRI = {
  triangles: ['3u*p', '3u*p+1u', '3u*p+2u'],
  triangle_strip: ['p', 'p+1u+(p&1u)', 'p+2u-(p&1u)'],
  triangle_fan: ['p+1u', 'p+2u', '0u'],
  polygon: ['p+1u', 'p+2u', '0u'],
};

function table({ prim, poly, first }) {
  const single = (kind, input, prims, provoking) => ({ kind, input, prims, provoking, emit: [input.map((_, i) => i)], plane: [null] });
  const end = first ? 0 : 1;
  if (prim === 'points') return single('point', ['p'], (n) => n, 0);
  if (prim === 'lines') return single('line', ['2u*p', '2u*p+1u'], (n) => n >> 1, end);
  if (prim === 'line_strip') return single('line', ['p', 'p+1u'], (n) => n - 1, end);
  if (prim === 'line_loop') return single('line', ['p', '(p+1u)%count'], (n) => n, end);
  if (prim === 'polygon' && poly === 'line') return single('line', ['p', '(p+1u)%count'], (n) => n, 0);

  if (TRI[prim]) {
    const last = { triangles: 2, triangle_strip: 'select(2u, 1u, (p&1u)==1u)', triangle_fan: 1 }[prim];
    const base = {
      input: TRI[prim],
      provoking: prim === 'polygon' ? 2 : first ? 0 : last,
      prims: prim === 'triangles' ? (n) => (n / 3) | 0 : (n) => n - 2,
    };
    const t = [0, 1, 2];
    if (poly === 'fill') return { ...base, kind: 'tri', emit: [t], plane: [t] };
    if (poly === 'line') return { ...base, kind: 'line', emit: [[0, 1], [1, 2], [2, 0]], plane: [t, t, t] };
    return { ...base, kind: 'point', emit: [[0], [1], [2]], plane: [t, t, t] };
  }

  const strip = prim === 'quad_strip';
  const a = strip ? [2, 0, 1] : [0, 1, 2];
  const b = strip ? [2, 1, 3] : [0, 2, 3];
  const base = {
    input: [0, 1, 2, 3].map((i) => `${strip ? 2 : 4}u*p+${i}u`),
    provoking: 3,
    prims: strip ? (n) => (n - 2) >> 1 : (n) => n >> 2,
  };
  if (poly === 'fill') return { ...base, kind: 'tri', emit: strip ? [[0, 1, 2], [2, 1, 3]] : [[1, 2, 0], [2, 3, 0]], plane: [a, b] };
  if (poly === 'line') {
    return {
      ...base, kind: 'line',
      emit: strip ? [[0, 1], [1, 3], [3, 2], [2, 0]] : [[0, 1], [1, 2], [2, 3], [3, 0]],
      plane: strip ? [a, b, b, a] : [a, a, b, b],
    };
  }
  return { ...base, kind: 'point', emit: [[0], [1], [2], [3]], plane: [a, a, a, b] };
}

const CORNERS = { tri: 3, line: 2, point: 6 }; // a point becomes a square of two triangles

export function assembly(s, { keep = true, reads = null } = {}) {
  const t = table(s);
  const parts = t.emit.length;
  const per = CORNERS[t.kind];
  const colour = s.smooth ? '' : '@interpolate(flat) ';
  const triples = (list) => list.map((v) => `vec3u(${[0, 1, 2].map((i) => `${v?.[i] ?? 0}u`).join(', ')})`).join(', ');
  const gradient = s.zpersp
    ? 'let b = vec2f(held(held(a0.w - a1.w) / held(a1.w * a0.w)), held(held(a0.w - a2.w) / held(a2.w * a0.w)));'
    : 'let b = vec2f(held(a1.z - a0.z), held(a2.z - a0.z));';
  const place = {
    tri: `out.pos0 = a0; out.pos1 = a1; out.pos2 = a2;
  // The plane uses the same three vertices as the triangle, so this is geom.c's test.
  let drop = all(a0.xy == a1.xy) || all(a1.xy == a2.xy) || all(a2.xy == a0.xy);`,
    line: `let q0 = word(input[emit.x], 9u);
  let q1 = word(input[emit.y], 9u);
  let delta = q1.xy - q0.xy;
  out.pos0 = q0; out.pos1 = q1;
  out.pos2 = vec4f(vec2f(-delta.y, delta.x) + q0.xy, q0.zw);
  let drop = all(q0.xy == q1.xy);`,
    point: `let q = word(me, 9u);
  out.pos0 = q; out.pos1 = q; out.pos2 = q;
  var square = array<vec2f, 6>(vec2f(-1, -1), vec2f(1, -1), vec2f(-1, 1), vec2f(-1, 1), vec2f(1, -1), vec2f(1, 1));
  out.position += vec4f(square[corner] * misc.y / draw.viewport * out.position.w, 0.0, 0.0);
  let drop = false;`,
  }[t.kind];
  // One output per primitive needs no tables: pick the corner's element directly.
  const simple = parts === 1 && t.kind === 'tri';
  const pick = simple ? `let p = index / 3u;
  let corner = index % 3u;
  let count = draw.count;
  let i0 = element(${t.input[0]});
  let i1 = element(${t.input[1]});
  let i2 = element(${t.input[2]});
  let me = select(select(i2, i1, corner == 1u), i0, corner == 0u);
  let colourFrom = ${s.smooth ? 'me' : typeof t.provoking === 'number' ? `i${t.provoking}` : 'select(i2, i1, (p&1u)==1u)'};`
    : `var emits = array<vec3u, ${parts}>(${triples(t.emit)});
  var planes = array<vec3u, ${parts}>(${triples(t.plane)});
  let p = index / ${parts * per}u;
  let rest = index % ${parts * per}u;
  let corner = rest % ${per}u;
  let count = draw.count;
  var input = array<u32, ${t.input.length}>(${t.input.map((e) => `element(${e})`).join(', ')});
  let emit = emits[rest / ${per}u];
  let plane = planes[rest / ${per}u];
  let me = input[emit[${t.kind === 'point' ? '0u' : 'corner'}]];
  let colourFrom = ${s.smooth ? 'me' : `input[${t.provoking}]`};`;
  const planeOf = simple ? ['i0', 'i1', 'i2'] : ['input[plane.x]', 'input[plane.y]', 'input[plane.z]'];
  const full = `
struct Draw { first: u32, count: u32, vertexBase: u32, zero: u32, viewport: vec2f };
@group(1) @binding(0) var<uniform> draw: Draw;
@group(1) @binding(1) var<storage, read> verts: array<vec4f>;
@group(1) @binding(2) var<storage, read> elements: array<u32>;

struct Out {
  @builtin(position) position: vec4f,
  @location(0) ${colour}d0: vec4f,
  @location(1) ${colour}d1: vec4f,
  @location(2) ${colour}b0: vec4f,
  @location(3) ${colour}b1: vec4f,
  @location(4) fog: f32,
  @location(5) t0: vec4f,
  @location(6) t1: vec4f,
  @location(7) t2: vec4f,
  @location(8) t3: vec4f,
  @location(9) @interpolate(flat) pos0: vec4f,
  @location(10) @interpolate(flat) pos1: vec4f,
  @location(11) @interpolate(flat) pos2: vec4f,
  @location(12) @interpolate(flat) triMZ: f32,
};

fn word(v: u32, k: u32) -> vec4f { return verts[v * ${STRIDE}u + k]; }
fn element(i: u32) -> u32 {
  ${s.indexed ? 'return elements[draw.first + i] + draw.vertexBase;' : 'return draw.first + i;'}
}
// See precise.mjs.
fn held(x: f32) -> f32 { return ${keep ? 'bitcast<f32>(bitcast<u32>(x) ^ draw.zero)' : 'x'}; }
fn kahan_det(a: f32, b: f32, c: f32, d: f32) -> f32 {
  let cd = held(c * d);
  let err = held(fma(-c, d, cd));
  return held(held(fma(a, b, -cd)) + err);
}
fn slope(a0: vec4f, a1: vec4f, a2: vec4f) -> f32 {
  let m0 = a1.xy - a0.xy;
  let m1 = a2.xy - a0.xy;
  ${gradient}
  let det = kahan_det(m0.x, m1.y, m1.x, m0.y);
  let nx = kahan_det(b.x, m1.y, b.y, m0.y);
  let ny = kahan_det(b.y, m0.x, b.x, m1.x);
  let dz = max(abs(nx / det), abs(ny / det));
  return select(dz, 0.0, (bitcast<u32>(dz) & 0x7fffffffu) >= 0x7f800000u);
}

@vertex fn main(@builtin(vertex_index) index: u32) -> Out {
  ${pick}
  var out: Out;
  out.position = word(me, 0u);
  out.d0 = word(colourFrom, 1u);
  out.d1 = word(colourFrom, 2u);
  out.b0 = word(colourFrom, 3u);
  out.b1 = word(colourFrom, 4u);
  out.t0 = word(me, 5u);
  out.t1 = word(me, 6u);
  out.t2 = word(me, 7u);
  out.t3 = word(me, 8u);
  let misc = word(me, 10u);
  out.fog = misc.x;
  out.triMZ = 0.0;
  ${t.plane[0] === null ? '' : `let a0 = word(${planeOf[0]}, 9u);
  let a1 = word(${planeOf[1]}, 9u);
  let a2 = word(${planeOf[2]}, 9u);
  ${s.offset ? 'out.triMZ = slope(a0, a1, a2);' : '' /* multiplied by a zero factor */}`}
  ${place}
  out.position.y = -out.position.y;
  if (drop) { out.position = vec4f(2.0, 2.0, 0.0, 1.0); }
  return out;
}
`;
  const fields = { d0: 'vtxD0', d1: 'vtxD1', b0: 'vtxB0', b1: 'vtxB1', fog: 'vtxFog', t0: 'vtxT0', t1: 'vtxT1', t2: 'vtxT2', t3: 'vtxT3' };
  const code = !reads ? full : Object.entries(fields).filter(([, name]) => !reads.has(name)).reduce((src, [f]) => src
    .replace(new RegExp(`^  @location.* ${f}: .*\\n`, 'm'), '').replace(new RegExp(`^  out\\.${f} = .*\\n`, 'm'), ''), full);
  return { code, topology: t.kind === 'line' ? 'line-list' : 'triangle-list', vertices: (n) => Math.max(0, t.prims(n)) * parts * per };
}
