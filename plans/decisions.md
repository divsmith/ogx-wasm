# Phase 0 decisions

Decisions required by the Phase 0 gate-failure policy and any scope/interpretation
choices. Gates are not silently weakened; every red gate is recorded with measured
numbers, the chosen fallback (or stop), and rationale.

## Baseline

- No gate failures recorded yet.
- Scope fixed to Phase 0 only. No Phase 1 implementation (CPU interpreter, devices,
  renderer backend) is started in this phase.

## 2026-12-29 — Plan conflicts found by research (not Spike gate failures; owner decision wanted)

### D-1 Supplied BIOS is modified; plan says "no bypass"
`Complex_4627.bin` is a modified retail BIOS. Plan §5 says region/media checks are
performed by the real kernel with no bypass. See `hardware-inventory.md` §13 #1.
Options: (a) amend §5 to "we emulate hardware faithfully and run whatever BIOS the user
supplies"; (b) require an unmodified retail BIOS, which per xemu's docs needs DVD
authentication that xemu does not implement. Lead recommendation: (a). **Open.**

### D-2 Serial output cannot be the Phase 1 boot signal as written
With the supplied BIOS in xemu 0.8.141 the serial file stayed empty through boot to the
dashboard. Phase 1a and the Phase 1 exit assume serial output from 1BL/2BL/nxdk.
Lead recommendation: use an I/O and SMC/LED write trace compared against xemu for boot
milestones, and have the nxdk "hello" program drive the UART itself. **Open.**

## 2026-12-29 — G-C: Spike C gate FAILED (provisional timings; status failures are load-independent)

Gate: every sample translates in <= 50 ms in a worker.
Measured by the spike agent (load 12–40), 335 synthetic-state shaders from xemu's generators:
- xemu text unmodified: 0/231 vertex+pixel translate. **FAIL.**
- with source rewrites (`spikes/c/web/rewrite.mjs`): 231/231 translate and Chrome accepts them.
  Warm worker p50/p95/max 7.7/17.8/38.1 ms. Cold first call (new worker) 109/212/838 ms, 231/231 over.
- geometry shaders: 0/104 (WebGPU has no geometry stage). **FAIL.**

No fallback has been applied and nothing depends on the bridge yet. The gate is unchanged.
Work on the other Phase 0 items continues because none of them depends on it.
Options:
- (a) keep glslang + naga with the rewrites and a pre-warmed worker, and redefine the gate as
  warm-worker. This is a gate change and needs the owner's approval.
- (b) the plan's stated fallback: port the generators to emit WGSL directly.
Both need a new design for what `geom.c` does (matrix §3), and both must handle WGSL's NaN/Inf
assumptions. **Decision: pending owner.** Numbers will be replaced by the lead's idle rerun.

## 2026-12-29 — D-4 nxdk corpus is smaller than the plan's gates assume

Phase 2 names 10 nxdk graphics demos and Phase 3 names 25 demos. At the pinned nxdk commit there
are 17 samples in total, 8 with visual output as their purpose, 3 using the NV2A 3D engine
(`test/nxdk.md`). Gates not edited. Options: (a) add `abaire/nxdk_pgraph_tests` (123 test source
files, hardware golden images; cloned for counting, not built) as the graphics corpus and restate
both counts; (b) lower the counts to what exists. Lead recommendation: (a). **Open, owner.**
The stock nxdk hello prints to screen, not serial (see D-2).

## 2026-12-29 — G-C resolution (approved by owner)

The owner accepted the lead's recommendation. Supersedes "pending owner" under G-C.

- **Bridge:** keep glslang(WASM) + naga(WASM). Build the source rewrites into the Rust generator
  ports. Pre-warm the compile worker at start-up.
- **Gate C, restated:** every vertex and pixel sample translates, with the rewrites, and is accepted
  by Chrome in <= 50 ms in a pre-warmed worker. Previous wording: "every sample translates in
  <= 50 ms in a worker". The original failure (0/231 unmodified; cold first call over 50 ms) stays
  on record.
- **Fallback retained:** direct WGSL emitters if rendered output does not match xemu.
- **New gate G-GEOM (geometry-stage replacement), required before Phase 2 renderer work:** a design
  and prototype covering depth/W, flat shading, quads and fill modes without a geometry shader,
  checked by executing it against xemu output. Pass thresholds are to be written down before the
  prototype is measured. Phase 1 (null renderer) is not blocked by it.
- **Still unverified:** no translated shader has been executed; NaN/Inf and fma/precise behaviour.
- Point size is dropped by a rewrite, so points are drawn as expanded quads; `uint-texture-fetch`
  loses sampler state on X8Y24 depth.
