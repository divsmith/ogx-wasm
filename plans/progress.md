# Phase 0 progress log

Scope: Phase 0 foundations, benchmark spikes A–E, and Appendix C research deliverables.
Every entry records the milestone, commit hash, commands run, and raw results.

## 2026-12-29 — Phase 0 started

- Read `plans/2026-12-29_xbox-emulator_glm-5.4.md` (rev 3) and
  `plans/research/2026-12-29_verified-facts.md` in full.
- Created `plans/progress.md` and `plans/decisions.md` before implementation work.
- Baseline commit: `TBD` (pre-scaffold workspace state).

## Pending milestones

- [ ] Repo scaffold (Cargo workspace, web/Vite/TS, tests, COOP/COEP dev/static configs, GPL/NOTICE, gitignore)
- [ ] Oracles and corpus (xemu cask, Unicorn, pinned xemu source + patch, asset validation, nxdk toolchain + test/nxdk.md)
- [ ] Spike A — interpreter speed + slice/yield overhead
- [ ] Spike B — JIT-to-WASM throughput + compile latency + Module transfer
- [ ] Spike C — GLSL → glslang WASM → SPIR-V → naga WASM → WGSL
- [ ] Spike D — WebGPU worker upload/readback
- [ ] Spike E — disc streaming throughput/latency
- [ ] Appendix C deliverables 1–5 + NV2A→WebGPU matrix
- [ ] Phase 0 gate review and final verification
