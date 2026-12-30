# Spike E: disc streaming through `File.slice()`

Gate: **>= 50 MB/s and <= 5 ms for 2 MB reads** on the real 3.5 GB xiso.

    ./run.sh                 # needs system Chrome, root node_modules, python3
    XISO=/path TRIALS=5 ./run.sh

Exit code 0 = PASS, 1 = FAIL or error. Output: `results/summary.txt`, `results/raw.json`
(timings, sizes, counts and offsets-derived statistics only; no disc bytes or hashes).

## Method

- Chrome (headless) gets the file through `<input type=file>` over CDP, so it reads
  from disk. Only the page scripts are served over HTTP (with COOP/COEP).
- Two workers, as in the emulator. A "machine" worker posts a request and blocks in
  `Atomics.wait`; an I/O worker does `file.slice().arrayBuffer()`, copies into a
  `SharedArrayBuffer` and notifies. Latency is request to bytes-visible at the blocked
  worker, so it includes IPC and the copy. `read` and `copy` are also shown alone.
- "2 MB" is taken as 2 MiB (2,097,152 bytes), the stricter reading. MB/s is decimal.
- **Gated statistic:** p95 of the worst cold trial (p50, p99, max also shown).
  Throughput: worst cold trial, sequential whole file in 2 MiB requests.
- The gate is applied twice: back-to-back reads, and reads with 100 ms idle gaps
  (closer to a game, and slower). Max over all cold reads is printed for information;
  read strictly ("no read over 5 ms") it is the harshest interpretation.

## Cold vs warm

Each cold phase reads a fresh APFS clone (`cp -c`) of the xiso in a temp directory
outside the repo (removed on exit). The clone shares disk blocks but has its own vnode,
so none of its pages are in the OS page cache. `residency.py` (mmap + mincore) checks
this before and after every phase; a cold phase must start below 1% resident.
No sudo or purge.

What "cold" does not cover: SSD controller cache, APFS metadata, and Chrome's own
process state. Random reads use only every other 2 MiB slot, so readahead from one
sample cannot pre-load another. "warm" repeats the same offsets immediately.
`seq-2M-rerun` is a second pass that is only partly resident, so it is not called warm.

## Other phases (informational)

- `seq-64K-cold`: first 512 MiB in 64 KiB requests (small-read cost).
- `strategies-2M-cold`: `arrayBuffer()`, `FileReaderSync`, 8 parallel 256 KiB slices,
  and `stream()`, interleaved so they see the same background load.
- `node-*`: `fs.readSync` plus copy into a SAB on the same offsets and fresh clones.
  A host ceiling, not the gate.

## Limits

- Results depend heavily on CPU load (Chrome crosses processes for every read, Node
  does not). Run on an idle machine; each phase records the 1-minute load average.
- Headless Chrome, `<input type=file>` rather than a File System Access handle (both
  give a disk-backed `File`; not separately measured).
- One disc image, one machine (M1 Pro). No decompression or sector translation.
- Integrity check covers the first 4 reads of each browser phase, not every read.
