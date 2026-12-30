# Phase 0 progress log

Scope: Phase 0 foundations, benchmark spikes A–E, and Appendix C research deliverables.
Every entry records the milestone, commit hash, commands run, and raw results.

## 2026-12-29 — Phase 0 started

- Read `plans/2026-12-29_xbox-emulator_glm-5.4.md` (rev 3) and
  `plans/research/2026-12-29_verified-facts.md` in full.
- Created `plans/progress.md` and `plans/decisions.md` before implementation work.
- Baseline commit: `5ab117b` (progress/decision logs only).

## 2026-12-29 — Repo scaffold

- Commit: `80b7d2c` (scaffold), `a0fe8c1` (Cargo.lock).
- Created Cargo workspace with `crates/{x86,xbox,nv2a,apu,xbe}` empty Phase 0
  scaffolds, `rust-toolchain.toml` pinning Rust 1.90 and both WASM targets.
- Installed targets:
  - command: `rustup target add wasm32-unknown-unknown wasm32-wasip1-threads`
  - result: both targets installed.
- Created `web/` Vite + TypeScript app, `headers.js` shared isolation headers,
  COOP/COEP dev/preview config, `serve-static.mjs`, `public/_headers`,
  `vercel.json`, `deploy/nginx.conf`, vitest test, Puppeteer dependency.
- Added GPL-2.0 `LICENSE`, `NOTICE` (xemu/QEMU attribution), `.gitignore` covering
  ROMs, BIOS/HDD/disc images, game-derived traces/captures and build output.
- Commands / results:
  - `cargo check --workspace` → `Finished dev profile ... in 2.54s` (5 crates).
  - `npm install` → 68 packages, 0 vulnerabilities (Puppeteer postinstall skipped
    by npm allowScripts policy; system Chrome 159.0.8154.113 used explicitly).
  - `npm test` → build succeeded (5 modules, 351 ms); `vitest run`: 1 file,
    4 tests passed (headers, static server, static-host configs, dist `_headers`).
  - `npm run typecheck` → `tsc --noEmit` passed with no output.
  - Puppeteer launch against `/Applications/Google Chrome.app/Contents/MacOS/Google Chrome`
    → `Chrome/159.0.8154.113`.

## Pending milestones

- [ ] Oracles and corpus (xemu cask, Unicorn, pinned xemu source + patch, asset validation, nxdk toolchain + test/nxdk.md)
- [ ] Oracles and corpus (xemu cask, Unicorn, pinned xemu source + patch, asset validation, nxdk toolchain + test/nxdk.md)
- [ ] Spike A — interpreter speed + slice/yield overhead
- [ ] Spike B — JIT-to-WASM throughput + compile latency + Module transfer
- [ ] Spike C — GLSL → glslang WASM → SPIR-V → naga WASM → WGSL
- [ ] Spike D — WebGPU worker upload/readback
- [ ] Spike E — disc streaming throughput/latency
- [ ] Appendix C deliverables 1–5 + NV2A→WebGPU matrix
- [ ] Phase 0 gate review and final verification
