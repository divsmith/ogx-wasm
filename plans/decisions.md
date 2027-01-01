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

## 2026-12-29 — G-D: Spike D readback gate FAILED

Gate: >= 300 MB/s upload and <= 4 ms readback at 640x480. Official serial run (commit
`b572c0b`), primary config headless-metal, p95 of the worse of back-to-back and paced:

| Config | Official | Repeat |
|---|---|---|
| headless-metal (primary, gated) | **7.50 FAIL** (p99 10.15, max 12.13) | **6.10 FAIL** |
| headless-default | 7.52 | 3.14 |
| headless + mapSync flag | 4.82 | 2.65 |
| headed-metal | 2.91 | 2.42 |

Upload PASS (682 and 701 MB/s). Only the paced (16 ms) series fails; back-to-back is under
1 ms at p95. Cause not established (inferred: GPU or scheduler wake-up cost between sparse
submissions). The agent's earlier 2.16 ms did not reproduce. The headed figures pass at p95,
but the primary config is not being switched after seeing the results.

Plan fallbacks: "adjust timing model" or stop. Lead recommendation: keep the gate and its
FAIL, proceed with documented risk: the plan already dilates virtual time around readbacks;
design Phase 2 to read back only dirty surfaces; re-measure in Phase 2 headed, with real
frames and CPU load. **Decision: pending owner.**

## 2026-12-29 — G-E: Spike E latency gate FAILED

Gate: >= 50 MB/s and <= 5 ms for 2 MB reads. Cold reads, request to bytes in shared memory,
p95 of the worst of 3 trials:

| Series | Official | Repeat |
|---|---|---|
| back-to-back | **6.29 FAIL** (pooled 5.31; max 31.2) | 3.08 PASS |
| 100 ms idle gaps | **6.96 FAIL** | **8.12 FAIL** |

Throughput PASS (805 and 1127 MB/s worst trial). 0 integrity mismatches. Node reads the same
data at p95 0.84 ms, so the cost is in the browser read path or its scheduling (inferred).

Plan fallbacks: "adjust timing model" or stop. Lead recommendation: keep the gate and its
FAIL, proceed with documented risk. Disc I/O is asynchronous to the guest (plan §3), so the
virtual drive's completion time can absorb a few milliseconds. Add a read-ahead cache in the
Phase 1b disc layer and measure guest-visible latency there. **Decision: pending owner.**

## 2026-12-30 — Owner accepted the lead's recommendations; open items closed

- **G-D, G-E:** both gates stay recorded as FAILED. Proceed with documented risk. D: re-measure
  in Phase 2 headed, with real frames and CPU load; read back only dirty surfaces. E: read-ahead
  cache in Phase 1b; measure guest-visible latency.
- **D-1:** the plan now says we run whatever BIOS the user supplies and add no bypass of our own.
- **D-2:** boot milestones use a hardware-access trace compared with xemu; a project-owned nxdk
  program writes to the UART.
- **D-4:** add `abaire/nxdk_pgraph_tests`. Counts stay at 10 and 25. The split (Phase 2: 8 nxdk
  visual + 2 suites; Phase 3: 17 nxdk + 8 suites) is the lead's restatement; the suites are not
  yet built or named.
- Plan bumped to rev 4. Other research corrections (matrix §1, inventory §13) are not yet folded
  into the plan.

## 2026-12-30 — 1a: minimal SMBus/SMC pulled forward from 1b (lead's choice)

2BL does the SMC challenge/response, so it cannot be passed without the SMBus host and SMC. 1a
includes them, plus empty encoder, temperature and EEPROM devices. EEPROM generation stays in 1b.
"Reached 1BL and 2BL" is read as: strict trace match through the last 2BL access.

## 2026-12-31 — 1b: "USB enumeration" is done by the title, not the kernel (lead's reading)

Evidence: in xemu's traces the kernel never touches the OHCI registers. The no-disc run has no
OHCI access at all; in the disc run they begin at line 60,129, at program counters inside the
title (XAPI), after the kernel has launched it. So "kernel init reaches storage/USB enumeration"
cannot be met by kernel init alone. It is read as: kernel init reaches storage, and the launched
title enumerates USB. The plan's wording is left as written.

## 2026-12-31 — 1b: virtual time per instruction (lead's choice)

`xbox-boot --cpi N` sets how many 733 MHz cycles an instruction takes (default 1). Boot runs that
must pass the dashboard use 4, because the title starts about 9 s into virtual time. The value is
not calibrated against hardware.

## 2026-12-31 — G-E: read-ahead cache added; the gate stays FAILED

The cache (`crates/xbox/src/readahead.rs`) serves about 90 % of disc reads during the Forza boot
without waiting. Reads that do wait still take the full host latency, so with Spike E's 7 ms p95
the guest sees a p95 of 6.8 ms, above the 5 ms gate. These figures use a modelled host latency in
the native runner. Measuring with real browser reads is still open.

## 2027-01-01 — G-GEOM: proposed design and thresholds (written before any measurement). **PASS, see the next entry.**

**Design (lead's recommendation): transform in a compute pass, then assemble in the vertex shader.**

1. A compute shader runs the NV2A vertex program once per vertex and stores all its outputs in a
   buffer. NV2A vertex programs cannot read textures, so these passes can run before the render pass
   that uses them, and many draws can share one.
2. The render pipeline's vertex shader takes no vertex attributes. From `vertex_index` it finds its
   primitive and corner, reads that primitive's transformed vertices from the buffer, and outputs what
   `geom.c` outputs: three flat positions, `triMZ`, and colours from the provoking vertex.
3. xemu's pixel shader then stays as it is, including its own depth calculation.

This covers quads, quad strips, flat shading from any provoking vertex, line and point fill modes, and the
coincident-vertex test, all without rewriting indices on the CPU.

It replaces matrix §3.2 items 1 and 2 (interpolated depth, slope from derivatives). Those need less vertex
work but give different depth values from xemu, and multipass `EQUAL` tests could fail. Running the
program three times per corner would also be exact, at about three times the vertex cost.

**Reference:** xemu's own generated vertex, geometry and pixel shaders, run in native OpenGL on the
same GPU with the same synthetic scenes (no game data).

**Scenes:** triangles, strips, fans, quads, quad strips and polygons; smooth and flat with first and last
provoking vertex; fill, line and point modes; Z and W buffering; 16 and 24 bit depth; polygon offset;
coincident vertices, including opposite signs of `w`.

**Pass thresholds, all required:**

| Check | Threshold |
|---|---|
| Coverage in fill mode | at most 0.1 % of covered pixels differ |
| Depth, where both cover the pixel | at least 99.9 % identical after quantisation, none off by more than 1 step |
| `EQUAL` second pass with a different pixel shader | 100 % of first-pass pixels pass |
| Flat-shaded colour, where both cover the pixel | 100 % identical |
| Smooth colour | at most 1/255 per channel |
| Line and point modes | every drawn pixel has a match within 1 pixel, both ways |
| Cost on the M1 Pro at 640x480 | 100,000 vertices in 200 draws: GPU time at most 4 ms (p95) |

If a correctness check fails, the fallback to test is running the vertex program per corner.

## 2027-01-01 — G-GEOM: **PASS** with the proposed design

The thresholds are those of the entry above, unchanged. 268 scenes, 18.8 M covered pixels, Chrome 159 on
an M1 Pro against xemu's shaders in native OpenGL (`spikes/g-geom/`).

| Check | Threshold | Result |
|---|---|---|
| Fill coverage differs | at most 0.1 % | 0.0000 % (worst scene 0.0008 %) |
| Depth identical | at least 99.9 %, none over 1 step | 99.9994 % fill, 99.9977 % line and point; none over 1 step |
| `EQUAL` second pass | 100 % | 100 % |
| Flat colour | identical | identical |
| Smooth colour | within 1/255 | within 1/255 |
| Line and point match within 1 pixel | all | all |
| GPU time, p95 | at most 4 ms | 3.47 ms indexed meshes, 3.25 ms strips |

- **Depth is judged on the totals.** Two single scenes, both with polygon offset and Z buffering, are
  below 99.9 % on their own (99.86 % and 99.72 %, off by 1 step).
- **The time passes with little margin.** It is the p95 of 2,000 frames in ten runs; two of the ten runs
  exceeded 4 ms on their own. The median is 2.3 ms, with three layers of pixels over the target. The
  assembly design itself accounts for about 1.1 ms of it; most of the rest is xemu's pixel shader.
- **The first version failed twice.** Depth was only 78 % identical in the first 27 scenes, and the GPU
  time was 7.5 to 8.5 ms. The two rules below fixed them.

**Rules for the Phase 2 renderer:**

1. **Protect `precise`.** Chrome compiles WGSL with fast maths, which removes xemu's rounding corrections.
   Each `precise` result goes through an XOR with a zero known only at run time (`web/precise.mjs`).
2. **Batch vertex programs.** WebGPU runs dispatches one after another, and 200 small ones took 3 to 4 ms.
   One dispatch per vertex program, with a job record per workgroup, takes 0.3 to 0.5 ms.
3. **Remove pixel shader inputs that are never read,** which xemu leaves to the driver.

Not covered: other GPUs and browsers, floating-point depth formats, culling, two-sided lighting,
textures and real game draws. Culling must use the original winding, since `geom.c` emits quads in
its own order.
