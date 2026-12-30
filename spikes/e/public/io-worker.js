// I/O worker: read from the File -> copy into the shared data buffer -> notify.
// `req.how` selects the read API; the default (and the gated one) is slice().arrayBuffer().
let file, ctrl, times, data;
const PART = 256 * 1024;

const readers = {
  async arrayBuffer(off, len) {
    return [new Uint8Array(await file.slice(off, off + len).arrayBuffer())];
  },
  async fileReaderSync(off, len) {
    return [new Uint8Array(new FileReaderSync().readAsArrayBuffer(file.slice(off, off + len)))];
  },
  // Same bytes, issued as concurrent 256 KiB slices.
  async parallel256K(off, len) {
    const parts = [];
    for (let p = 0; p < len; p += PART) {
      parts.push(file.slice(off + p, off + Math.min(len, p + PART)).arrayBuffer());
    }
    return (await Promise.all(parts)).map((ab) => new Uint8Array(ab));
  },
  async stream(off, len) {
    const chunks = [];
    for await (const chunk of file.slice(off, off + len).stream()) chunks.push(chunk);
    return chunks;
  },
};

self.onmessage = ({ data: init }) => {
  ({ file } = init);
  ctrl = new Int32Array(init.ctrl, 0, 4); // [done seq, bytes returned, error]
  times = new Float64Array(init.ctrl, 16, 2); // [read ms, copy ms]
  data = new Uint8Array(init.data);
  init.port.onmessage = async ({ data: req }) => {
    try {
      const t0 = performance.now();
      const chunks = await readers[req.how ?? 'arrayBuffer'](req.off, req.len);
      const t1 = performance.now();
      let n = 0;
      for (const c of chunks) {
        data.set(c, n);
        n += c.length;
      }
      const t2 = performance.now();
      times[0] = t1 - t0;
      times[1] = t2 - t1;
      ctrl[1] = n;
    } catch (err) {
      console.error(String(err));
      ctrl[2] = 1;
    }
    Atomics.store(ctrl, 0, req.seq);
    Atomics.notify(ctrl, 0);
  };
};
