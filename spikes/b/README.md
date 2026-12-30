# Spike B: x86 to WASM translation

Run: `./run.sh` (same requirements as spike A, whose guest, interpreter and Unicorn
reference it builds and reuses). Raw output in `results/`; non-zero exit if a gate fails.

## Method
- `jit.mjs` translates x86 basic blocks to WASM functions, one module per 4 KB guest
  page per discovery batch, written in JS. Blocks use shared memory, an inline software
  TLB check per access, lazy flags, and a prologue that checks interrupt-pending, the
  code-page version, the code TLB entry and the slice budget. Rare or unhandled
  instructions (REP strings, MUL/DIV, BT, ...) call the interpreter (`h_step`); condition
  codes set in an earlier block call `h_cond`. Helper call counts are in the results.
- Modes: `dispatch` (a WASM loop does jump-cache lookup + `call_indirect`; **this one is
  gated**), `tail` (`return_call_indirect` between blocks), `linked` (`return_call` for
  static targets in the same module; optimistic).
- Every timed run is verified against the Unicorn GPR/memory result, and its retired
  count must equal the interpreter's.
- Latency: 100 distinct representative pages (random bytes, ~290 blocks each) plus 10
  each of three pathological pages. End to end = page bytes posted to a compile worker,
  translate, `WebAssembly.compile`, Module posted back, instantiate, table insert, and a
  first call of every block (with interrupt-pending set, so only the prologue runs) to
  force V8's lazy compilation. Gate: the max over the representative pages. Module
  post round trip is measured separately.

## Limits
- Same small hot workload as spike A; 106 blocks. Real code has far more blocks, more
  indirect branches, jump-cache conflicts, TLB misses, invalidation and exception exits.
- No precise-exception state recovery inside a block, no interrupt delivery, no
  invalidation/eviction, no x87/SSE/MMX, no module-count or memory pressure.
- Optimized (TurboFan) recompilation happens in the background after first execution and
  is not part of the latency number.
- The translator is JS; the planned one is Rust/WASM, whose translate time is unmeasured.
