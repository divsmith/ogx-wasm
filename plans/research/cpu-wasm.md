# x86 CPU emulation in WebAssembly: state of the art and local measurements

Appendix C deliverable 4. Written 2026-12-29.

Marks: **[V]** verified (source read, or measured here), **[S]** seen only in a
search-result summary (source not read), **[I]** inferred.

## 1. Summary

- Every browser x86 emulator that runs real code at usable speed interprets cold code
  and compiles hot code to WebAssembly modules at run time. [V: CheerpX, v86, qemu-wasm]
- On this M1 Pro, the spike interpreter runs about 100 MIPS and the spike translator
  about 260-340 MIPS (Chrome) through a `call_indirect` dispatcher, on a small synthetic workload.
  Both are provisional (section 3).
- A Pentium III at 733 MHz may well retire several hundred million instructions per
  second in real code (the IPC is not measured here). The dispatcher result therefore
  does **not** show that full speed is reachable. [I]
- The translator's margin over the 250 MIPS gate is small (about 1.05-1.35x in Chrome).

## 2. State of the art

### 2.1 CheerpX (Leaning Technologies, proprietary)
- Multi-tier: an interpreter that also records code structure, and a JIT that generates
  WebAssembly; supports self-modifying code; userspace x86 with Linux syscall emulation,
  not a whole machine. [V] <https://labs.leaningtech.com/blog/cx-10> (2024-12-04)
- Vendor's figures: "expected to run complex applications 5x-10x slower than native",
  "as low as 2x-3x" in the best case. [V] same URL
- TabBench: 3.6-8.9x slower than native on shell tools, 32-58x on Node.js workloads.
  [V] <https://github.com/leaningtech/tabbench>
- **Correction to `2026-12-29_verified-facts.md` section 3:** the 3.6-8.9x figure is not
  independent. TabBench is maintained by Leaning Technologies, CheerpX's vendor, and the
  same suite reports much worse ratios for JIT-heavy guests (Node.js). [V] same URL

### 2.2 v86 (copy/v86, open source)
- Full-PC emulator. Hot **pages** are compiled, the generated code covering the page and
  directly reachable ones; one function per module with a `br_table` for entry points;
  modules are not linked and return to a main loop. [V]
  <https://github.com/copy/v86/blob/master/docs/how-it-works.md>
- Lazy flags, with arithmetic + conditional jump fused. Software TLB with inline
  page-crossing check and a slow path for page walks, faults, MMIO and code pages. [V]
  same URL
- Stated constraints: module count is limited by browser memory overhead ("can't
  generate more than a few thousand"), module generation is slow but asynchronous,
  softfloat x87 is "very slow". [V] same URL
- Around Pentium 4 instruction set. [V] <https://github.com/copy/v86/blob/master/Readme.md>
- No published speed figures found. Open question.

### 2.3 QEMU: TCI and the WebAssembly TCG backend
- qemu-wasm runs translation blocks on a forked TCI interpreter and compiles only blocks
  that run many times (README example: 1000) to Wasm, because compile overhead otherwise
  slows execution. TCI for 32-bit guests is upstream since QEMU 10.1; the Wasm JIT backend
  is "under discussion". [V] <https://github.com/ktock/qemu-wasm>
- Patch series v4 for a wasm64 backend; no benchmark numbers in its cover letter. [V]
  <https://patchew.org/QEMU/cover.1769407033.git.ktokunaga.mail@gmail.com>
- TCI is roughly 5-10x slower than native TCG in old native-host reports (2011, 2021). [S]
  <https://lore.kernel.org/all/02ad8dba-48a5-b547-05ba-d7fa1150b1d0@weilnetz.de/>
- No measurement of qemu-wasm against native was found. Open question. The plan's
  "TCI is an order of magnitude too slow" is therefore unmeasured. [I]

### 2.4 V8 behaviour that matters
- Liftoff is the fast baseline compiler and TurboFan replaces it later in background
  threads. [V] <https://v8.dev/blog/liftoff> (the post is from 2018; current tier-up
  policy differs and was not checked)
- In the spike, `WebAssembly.compile` of a ~190 KB module took under 1 ms (p50) while the
  first call of all its functions took ~4 ms, which indicates lazy per-function
  compilation. Latency figures that stop at `compile` would be misleading. [V measured,
  I explanation]
- In one early test, running the workload as a single very long `run_slice` call gave
  13 MIPS against 17-71 MIPS for repeated short calls, under heavy load. A plausible
  cause is that a function already executing does not switch to optimised code. Weak
  evidence; recheck before relying on it. [I]

## 3. Local measurements (PROVISIONAL)

**The lead replaces this section with serial reruns on an idle machine.** These were
taken with load averages of 25-80 on an 8-core M1 Pro (16 GB), Node 26.15.1, headless
Chrome 159.0.8154.113. Reproduce with `spikes/a/run.sh` and `spikes/b/run.sh`.

Method: a synthetic C workload built by clang for i386 (48.3 M instructions per run; a
REP string instruction counts once), run with 4 KB guest paging, shared memory and a
software TLB. Results are checked against Unicorn (GPRs, memory hash, and exact retired
count on a shorter run). See the spike READMEs.

### 3.1 Throughput (median MIPS of 9 runs, 1 ms slices with MessageChannel yield)

| Engine | Chrome worker | Node worker | Gate |
|---|---|---|---|
| Interpreter (spike A) | 99-103 | 96-101 (49 in one run under load) | >= 60 |
| JIT, `call_indirect` dispatcher (**gated**) | 264-337 | 352 (39-50 in two runs under load) | >= 250 |
| JIT, `return_call_indirect` | 255-330 | 326 (58-102 under load) | info |
| JIT, block-linked `return_call` (optimistic) | 299-400 | 405 (66-347 under load) | info |

- The low Node JIT runs are contention, not a code path difference: the same code under
  load ~55 delivered 250-300 MIPS per **CPU**-second in Node while wall-clock was
  35-55 MIPS (ad hoc check, not part of the harness). They are still failures of that run, and only an idle rerun settles them.
- Tail calls gave no gain over the dispatcher here; direct linking gave 13-22% in Chrome.
- Helper calls per run that the translator does not inline: about 0.97 M interpreter
  single-steps (REP strings and similar) and 0.67 M condition-code evaluations. Both are
  obvious optimisation targets; their cost was not measured separately.

### 3.2 Slice and yield overhead (spike A; raw task round trip, no work)

| Mechanism | Chrome p50 | Node p50 |
|---|---|---|
| `MessageChannel` | 1.7-2.7 us | 0.8-0.9 us (4.6 us under load) |
| `scheduler.postTask` | 1.4-3.1 us | not available |
| `setImmediate` | not available | 16-38 us |
| `setTimeout(0)` | ~5 ms (nested-timer clamp) | ~1.2 ms |

A `run_slice(0)` call costs 6-16 ns. `MessageChannel`/`postTask` cost well under 1% of a
1 ms slice; `setTimeout` is unusable. The harness's "slice plus yield minus slice"
difference is dominated by timing noise (-30 to +530 us) and should not be quoted.

### 3.3 Module compile latency (spike B; 100 distinct 4 KB pages, ~290 blocks, ~190 KB Wasm)

Chrome, ms, ranges over three runs and two code modes:

| Stage | p50 | p95 | max |
|---|---|---|---|
| Translate (JS) | 2.4-3.4 | 3.9-6.6 | 14-20 |
| compile + instantiate + table insert | 0.7-1.0 | 1.0-3.1 | 1.5-6 |
| First call of every block | 3.2-3.8 | 4.3-5.7 | 5-7 |
| **End to end** (request to all blocks callable) | 7.0-9.7 | 9-15 | **18-26** (gate <= 50) |
| Post `Module` round trip | 0.05-0.07 | 0.1-0.3 | 0.3-5 |

- Pathological pages (4096 bytes of pushes, `adc` to memory, or 2048 two-byte branches,
  10 of each): Chrome end-to-end max 36-37 ms.
- Node under heavy load exceeded the gate (max 170-372 ms). Latency is very sensitive to
  CPU contention, which matters because the real machine, renderer and audio threads
  will compete with the compile workers. [V measured, I consequence]
- Wasm size is about 46x the guest code size. With v86's module-overhead warning, code
  cache size and eviction need a design. [I]

## 4. How far this is from real kernel and game code

Treat the numbers as an upper bound for the same engine design, not a prediction.

- The workload is under 2 KB of code and 106 translated blocks. Host instruction cache,
  branch prediction, the jump cache and the software TLB (11 misses per run) are all at
  their best. Kernel and game code have orders of magnitude more blocks and data pages.
- Integer only. No x87, MMX or SSE; games lean heavily on them, and an 80-bit-exact x87
  would be far slower (v86 reports softfloat as "very slow").
- No exceptions, delivered interrupts, segmentation, privilege changes, CR3 reloads or
  TLB flushes, MMIO, self-modifying code or invalidation.
- The translator does not implement precise fault-state recovery inside a block, does
  not fuse flags beyond the block, and has no eviction. Some of that adds cost and some
  optimisation would remove cost; the net is unknown.
- REP counted as one instruction understates MIPS for copy-heavy code; MIPS is not a
  measure of frame time.
- Neither Forza's instruction mix nor its required instruction rate has been measured.

## 5. Implications for Phase 1 and later [I]

1. Keep the plan's two tiers. An interpreter at ~100 MIPS is enough to bring up and test
   the kernel, not to play.
2. Compile off the hot path with a hotness threshold, as v86 and qemu-wasm do; batch by
   page.
3. Call `call_indirect` dispatch the baseline; add direct linking later. Tail calls alone
   are not worth their complexity on this evidence.
4. Extend the benchmark with a much larger code footprint and random data access as soon
   as there is a real core, and re-estimate the required rate from xemu traces.

## 6. Open questions

- Guest instruction rate Forza actually needs (measurable with xemu instrumentation).
- v86 and qemu-wasm speed relative to native on this machine (not run).
- V8 module/code-memory limits for thousands of modules, and current tier-up policy.
- Rust-in-Wasm translator speed versus the JS translator used here.
- Behaviour on efficiency cores, which the OS may use for a background tab.
