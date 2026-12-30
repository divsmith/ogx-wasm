// Checks the probe's synthetic qcow2 writer/reader against qemu-img (synthetic data only).
import { openSync, writeSync, readSync, closeSync, rmSync, readFileSync, mkdtempSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { writeQcow2, importQcow2, CSIZE } from '../pages/qcow2.js';

const dir = mkdtempSync(join(tmpdir(), 'qcow-'));
const q = join(dir, 's.qcow2'), raw = join(dir, 's.raw');
const size = 1 << 30, picks = [0, 1, 77, 8191, 8192, 16383];
let fd = openSync(q, 'w+');
writeQcow2((at, u) => writeSync(fd, u, 0, u.length, at), size, picks, (d, dv, c) => { d.fill(c & 255); dv.setUint32(0, c, true); });
console.log(execFileSync('qemu-img', ['check', q]).toString().trim());
execFileSync('qemu-img', ['convert', '-O', 'raw', q, raw]);
const rfd = openSync(raw, 'r');
let bad = 0;
const r = await importQcow2((at, len) => { const b = Buffer.alloc(len); readSync(fd, b, 0, len, at); return new Uint8Array(b); }, (g, u) => {
  const b = Buffer.alloc(CSIZE); readSync(rfd, b, 0, CSIZE, g);
  if (!b.equals(Buffer.from(u))) bad++;
});
console.log(JSON.stringify({ imported: r.clusters, expected: picks.length, mismatchVsQemuConvert: bad }));
closeSync(fd); closeSync(rfd); rmSync(dir, { recursive: true });
process.exit(bad || r.clusters !== picks.length ? 1 : 0);
