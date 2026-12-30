# Spike A: interpreter speed and slice/yield overhead

Run: `./run.sh` (needs rustc 1.90 with `wasm32-unknown-unknown`, clang, `python3` with
`unicorn`, Node, system Google Chrome, root `node_modules` with puppeteer). Raw output:
`results/{reference,node,chrome}.json`, `results/summary.txt`, `results/host.txt`.
Exit status is non-zero if a gate fails.

## Method
- `guest/guest.c`: synthetic freestanding i386 workload (pool allocator, linked lists,
  hash table, `rep movsd/stosd`, `repe cmpsb`, `repne scasb`, byte loops, CRC32,
  scheduler with indirect calls and a switch, 64-bit arithmetic), built by clang
  `-O2 -march=pentium3`. No game or console data.
- `src/lib.rs`: interpreter that decodes the x86 bytes on every execution (no decode
  cache), lazy flags, 1024-entry software TLB over real 4 KB guest page tables, shared
  linear memory, pending-interrupt check at every branch.
- Reference: Unicorn runs the same binary (`ref.py`). A short run compares all GPRs, a
  SHA-256 of guest 0x80010000-0x803FFFFF, and the exact retired count. Every timed run
  compares GPRs and the hash.
- MIPS = guest instructions retired / wall time; a REP string instruction counts as one
  (the stricter reading). Gate judged on the median of 9 runs in ~1 ms slices, both
  without and with a MessageChannel yield between slices, in Node and Chrome workers.

## Limits
- Small hot program (under 2 KB of code): host instruction and branch caches and the TLB
  behave far better than with a kernel or a game. No x87/SSE/MMX, segmentation,
  exceptions, interrupts actually delivered, MMIO, or self-modifying code.
- The interpreter implements only what this spike needs and is not a CPU core. AF is not
  modelled; RCL/RCR and 8/16-bit MUL/DIV fault.
- Per-slice overhead is a difference of two noisy timings; use the raw yield latency.
