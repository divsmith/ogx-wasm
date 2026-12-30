// Minimal WASM binary encoder used by the spike translator.
export const uleb = (v) => { const o = []; v >>>= 0; do { let b = v & 0x7f; v >>>= 7; if (v) b |= 0x80; o.push(b); } while (v); return o; };
export const sleb = (v) => { const o = []; v |= 0; for (;;) { const b = v & 0x7f; v >>= 7; if ((v === 0 && !(b & 0x40)) || (v === -1 && b & 0x40)) { o.push(b); return o; } o.push(b | 0x80); } };
const str = (s) => [...uleb(s.length), ...[...s].map((c) => c.charCodeAt(0))];
const vec = (items) => [...uleb(items.length), ...items.flat()];
const section = (id, body) => [id, ...uleb(body.length), ...body];
const I32 = 0x7f;
const fnType = (p, r) => [0x60, ...uleb(p), ...Array(p).fill(I32), ...uleb(r), ...Array(r).fill(I32)];

export const T = { BLOCK: 0, LOAD: 1, STORE: 2, COND: 3, STEP: 4, DISPATCH: 5 };
export const F = { h_load: 0, h_store: 1, h_cond: 2, h_step: 3 };
export const NIMPORT = 4;

/** funcs: [{name, type, locals: number_of_i32_locals, code: number[]}] */
export function buildModule(funcs) {
  const types = [fnType(0, 1), fnType(2, 1), fnType(3, 0), fnType(1, 1), fnType(0, 0), fnType(1, 1)];
  const imports = [
    [...str('env'), ...str('memory'), 0x02, 0x03, ...uleb(512), ...uleb(1024)], // shared memory
    [...str('env'), ...str('table'), 0x01, 0x70, 0x00, ...uleb(1)],
    ...[['h_load', T.LOAD], ['h_store', T.STORE], ['h_cond', T.COND], ['h_step', T.STEP]].map(([n, t]) => [...str('env'), ...str(n), 0x00, t]),
  ];
  const parts = [
    [0x00, 0x61, 0x73, 0x6d, 1, 0, 0, 0],
    section(1, vec(types)),
    section(2, vec(imports)),
    section(3, vec(funcs.map((f) => uleb(f.type)))),
    section(7, vec(funcs.map((f, i) => [...str(f.name), 0x00, ...uleb(NIMPORT + i)]))),
  ];
  const bodies = [];
  let size = 0;
  for (const f of funcs) {
    const locals = f.locals ? [1, ...uleb(f.locals), I32] : [0];
    const head = [...uleb(locals.length + f.code.length + 1), ...locals];
    bodies.push(head, f.code, [0x0b]);
    size += head.length + f.code.length + 1;
  }
  const count = uleb(funcs.length);
  parts.push([10, ...uleb(count.length + size), ...count]);
  const all = parts.concat(bodies);
  const out = new Uint8Array(all.reduce((n, p) => n + p.length, 0));
  let o = 0;
  for (const p of all) { out.set(p, o); o += p.length; }
  return out;
}
