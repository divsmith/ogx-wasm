# Spike C: xemu GLSL -> glslang(WASM) -> SPIR-V -> naga(WASM) -> WGSL

Gate (plan §6): every sample translates in <= 50 ms in a worker (headless Chrome).

## Run

    spikes/c/run.sh          # ITER=7 warm iterations by default

Needs: xemu at /Users/parker/code/xbox-emu-ref/xemu (`XEMU_SRC`), emsdk on PATH,
cmake, ninja, Rust with wasm32-unknown-unknown, Google Chrome, root
`node_modules` (puppeteer). First run fetches glslang at the revision in xemu's
`subprojects/glslang.wrap` into `GLSLANG_REF_DIR`.

## Pieces

| Path | What |
|---|---|
| `harness/` | compiles xemu's `pgraph/glsl/*.c` against small stubs; `gen.c` builds synthetic `VshState`/`PshState`/`GeomState` and calls the generators in Vulkan mode |
| `testdata/` | generator output from synthetic state only (no game data) + `manifest.json` |
| `glslang-wasm/` | C shim mirroring `pgraph_vk_compile_glsl_to_spv()`; resource limits extracted from xemu's `vk/glsl.c` |
| `naga-wasm/` | naga 31.0.1, `spv-in` + `wgsl-out`, default options (includes the position y-flip) |
| `web/rewrite.mjs` | every source-level rewrite, with reason and semantic cost |
| `web/`, `run.mjs` | worker timing, `createShaderModule`, render pipelines |
| `check/` | native tool: compares SPIR-V vs WGSL uniform byte layouts |
| `results/` | `summary.json`, `samples.json`, `pipelines.json`, `cold.json`, `prewarmed.json`, `run.txt` |

## Method

* Three source sets: `raw` (xemu text unmodified), `rw_without_std140`, `rw`.
  A sample counts only if it translates **and** Chrome accepts the module.
* SPIR-V 1.3 (xemu's Vulkan 1.1 branch) is measured; 1.6 (Vulkan 1.3/1.4
  branch) is checked for success only.
* Warm: one long-lived worker, per-sample worst of ITER runs.
* Cold (strict reading of the gate): a new worker per sample; wall time from
  `new Worker` to the result, so it includes spawn, module load and init.
  Wasm comes from the HTTP cache after the very first call.
* Prewarmed (information only, not a gate): new worker that translates a
  trivial VS and FS during start-up, then the sample.
* Timings include the rewrite step; `createShaderModule` and pipeline creation
  are reported separately.

## Limits

* States are hand-built, not captured from games; they are legal combinations
  as far as the generators' asserts go, not a sample of real usage.
* Acceptance by Chrome is not behavioural correctness: no shader is executed
  and no output compared with xemu.
* Without a geometry stage xemu's fragment depth is wrong: the pixel shader
  derives `gl_FragDepth` from `vtxPos0..2`/`triMZ`, which `geom.c` supplies.
  The vertex shader alone writes three equal positions and `triMZ = 0`.
* Geometry shaders are counted only; WebGPU has none.
* Palette formats are decoded outside the shaders, so no shader covers them.
