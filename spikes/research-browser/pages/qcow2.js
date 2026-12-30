// Minimal synthetic qcow2 (v3, no compression/encryption/backing) writer and reader.
// Used with SYNTHETIC data only. Also runs under Node so qemu-img can validate it.
export const CB = 16, CSIZE = 1 << CB;           // 64 KiB clusters (qemu default)
const L2N = CSIZE / 8;

/** write(offset, u8). `picks` = ascending guest cluster numbers that carry data. */
export function writeQcow2(write, virtualSize, picks, fill) {
  const l1Size = Math.ceil(virtualSize / (CSIZE * L2N));
  const l2Used = [...new Set(picks.map((c) => Math.floor(c / L2N)))];
  // layout: 0 header, 1 refcount table, 2..(2+nrb-1) refcount blocks, L1, L2 tables, data
  let nrb = 1, total;
  for (;;) {
    total = 2 + nrb + 1 + l2Used.length + picks.length;
    const need = Math.ceil(total / (CSIZE / 2));
    if (need <= nrb) break;
    nrb = need;
  }
  const l1At = 2 + nrb, l2At = l1At + 1, dataAt = l2At + l2Used.length;
  const cluster = () => { const u = new Uint8Array(CSIZE); return [u, new DataView(u.buffer)]; };
  const put64 = (dv, o, v) => dv.setBigUint64(o, BigInt(v));
  const [h, hv] = cluster();
  hv.setUint32(0, 0x514649fb); hv.setUint32(4, 3); hv.setUint32(20, CB); put64(hv, 24, virtualSize);
  hv.setUint32(36, l1Size); put64(hv, 40, l1At * CSIZE); put64(hv, 48, CSIZE); hv.setUint32(56, 1);
  hv.setUint32(96, 4); hv.setUint32(100, 104);
  write(0, h);
  const [rt, rtv] = cluster();
  for (let i = 0; i < nrb; i++) put64(rtv, i * 8, (2 + i) * CSIZE);
  write(CSIZE, rt);
  for (let i = 0; i < nrb; i++) {
    const [rb, rbv] = cluster();
    for (let j = 0; j < CSIZE / 2; j++) if (i * (CSIZE / 2) + j < total) rbv.setUint16(j * 2, 1);
    write((2 + i) * CSIZE, rb);
  }
  const COPIED = 1n << 63n;
  const [l1, l1v] = cluster();
  l2Used.forEach((idx, k) => l1v.setBigUint64(idx * 8, COPIED | BigInt((l2At + k) * CSIZE)));
  write(l1At * CSIZE, l1);
  let d = 0;
  l2Used.forEach((idx, k) => {
    const [l2, l2v] = cluster();
    for (; d < picks.length && Math.floor(picks[d] / L2N) === idx; d++)
      l2v.setBigUint64((picks[d] % L2N) * 8, COPIED | BigInt((dataAt + d) * CSIZE));
    write((l2At + k) * CSIZE, l2);
  });
  const [data, dv] = cluster();
  for (let i = 0; i < picks.length; i++) { fill(data, dv, picks[i]); write((dataAt + i) * CSIZE, data); }
  return total * CSIZE;
}

/** read(offset, len) -> Uint8Array (may be async). emit(guestOffset, u8). */
export async function importQcow2(read, emit) {
  const h = await read(0, 104);
  const hv = new DataView(h.buffer, h.byteOffset);
  if (hv.getUint32(0) !== 0x514649fb) throw new Error('not qcow2');
  if (hv.getUint32(20) !== CB) throw new Error('probe handles 64 KiB clusters only');
  const size = Number(hv.getBigUint64(24)), l1Size = hv.getUint32(36), l1Off = Number(hv.getBigUint64(40));
  const l1 = await read(l1Off, l1Size * 8), l1v = new DataView(l1.slice().buffer);
  const MASK = 0x00fffffffffffe00n;
  let clusters = 0;
  for (let i = 0; i < l1Size; i++) {
    const l2Off = Number(l1v.getBigUint64(i * 8) & MASK);
    if (!l2Off) continue;
    const l2v = new DataView((await read(l2Off, CSIZE)).slice().buffer);
    for (let j = 0; j < L2N; j++) {
      const e = l2v.getBigUint64(j * 8);
      if (e & (1n << 62n)) throw new Error('compressed cluster unsupported');
      const off = Number(e & MASK);
      if (!off || (e & 1n)) continue;            // unallocated or zero cluster
      await emit(i * L2N * CSIZE + j * CSIZE, await read(off, CSIZE));
      clusters++;
    }
  }
  return { size, clusters };
}
