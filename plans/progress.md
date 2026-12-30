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

## 2026-12-29 22:20 — Resumed; delegation

- State found: untracked partial work in `spikes/{a,c,e,research-browser}`,
  `tools/oracles/`, `artifacts/xemu/` (ignored). xemu 0.8.141 cask and Unicorn
  2.1.4 already installed; `~/code/xbox-emu-ref/{xemu,nxdk}` present, xemu at
  `aebf21894f2b7260e736827943f7e1d8d9b041bd`.
- The plan file is headed "rev 3"; the task named rev 2. Following the file on disk.
- `artifacts/xemu/asset-validation.txt` from the earlier session ends `RESULT: FAIL`
  with 3 failures that look like validator bugs; to be fixed and rerun.
- Delegated (disjoint ownership; agents do not run git or edit shared files):

| Agent | Owns |
|---|---|
| oracles | `tools/oracles/`, `tools/xemu-patch/`, `test/`, `artifacts/`, `reference/` |
| cpu | `spikes/a/`, `spikes/b/`, `plans/research/cpu-wasm.md` |
| shader | `spikes/c/` |
| gpu-browser | `spikes/d/`, `spikes/research-browser/`, `plans/research/browser-apis.md` |
| disc | `spikes/e/` |
| hw-inventory | `plans/research/hardware-inventory.md` |
| nv2a-matrix | `plans/research/nv2a-webgpu-matrix.md` |
| storage | `plans/research/storage.md` |

- Official gate numbers come from serial reruns by the lead after agents finish.

## 2026-12-29 — Appendix C item 2: NV2A → WebGPU matrix

- Commit: `5411342`. Path: `plans/research/nv2a-webgpu-matrix.md`. Document only; nothing run on a GPU.
- Lead spot check: `geom.c` `pgraph_glsl_need_geom` returns true for filled triangles and
  false for points (read at aebf218). Confirmed.
- Largest finding, absent from the plan: xemu uses a geometry shader for every non-point
  primitive and WebGPU has none. Also: occlusion queries give no pixel counts; WGSL may
  assume no NaN/Inf. Plan corrections C1–C10 are in section 1 of the document.

## 2026-12-29 — Appendix C item 1: hardware inventory

- Commit: `5f4d61a`. Path: `plans/research/hardware-inventory.md` (corrections in §13, open
  questions in §14).
- Run by the research agent: installed xemu 0.8.141 (release commit 9896f073, not the pinned
  aebf218), supplied ROMs, no disc, HDD overlay, `-device lpc47m157 -serial file:`; booted to
  dashboard, serial file empty after 30 s.
- Not traced: what 2BL and the kernel do on the supplied BIOS.

## 2026-12-29 — Appendix C item 5: storage

- Commit: `5f63904`. Path: `plans/research/storage.md`; open questions in §9.
- Run by the research agent: qcow2 reader vs `qemu-img convert` matched on all 131,072
  clusters; FATX superblock/FAT/root parse at all five partition offsets; IDE trace from two
  xemu 0.8.141 runs (throwaway HDD overlay, scratch EEPROM).
- Corrections: XMU USB block size is 512 (4096 is the FATX sector unit, from a public report,
  not tested here); cluster size varies by partition; kernel sends ATA SECURITY UNLOCK and
  DVD MODE SENSE page 0x3E (supports D-1); raw XGD1 needs a 0x18300000 offset.

## 2026-12-29 — Oracles and corpus

- Commit: `3300278`. Paths: `tools/oracles/`, `tools/xemu-patch/`, `test/nxdk.md`.
- Agent results: asset validator fixed (3 parser bugs), PASS; Unicorn 2.1.4 smoke PASS; xemu
  aebf218 built with dump + screenshot patches; Forza boot dump 7,298 ops / 3,535 draws (stopped
  at 256 MB cap); 17/17 nxdk samples built and showed output in patched xemu; originals' SHA-256
  unchanged.
- Gaps: serial log 0 bytes on every run; retail-path Forza menus not reached; `build.sh` not run
  from a fresh copy; only the OpenGL renderer exercised.

## 2026-12-29 — Spike C

- Commit: `6274389`. Path: `spikes/c/`. Result and decision: `decisions.md` G-C.

## 2026-12-29 — Appendix C items 3 and 4; Spikes A, B, D, E harnesses

- Commits: `09a692b` (A, B, E and `cpu-wasm.md`), `025a7bc` (D and `browser-apis.md`).

## 2026-12-29 23:04–23:17 — Official serial runs

- Commit: `b572c0b`. Command: `caffeinate -dims ./spikes/<x>/run.sh`, x = a..e, one at a time;
  load average 1.8–4.1 (another session's processes were running). Raw output:
  `spikes/<x>/results/` including `official-console.txt`.
- A: PASS. Interpreter 123.0 MIPS Node, 122.8 Chrome (gate >= 60).
- B: PASS. Dispatcher 390.4 Node, 362.4 Chrome (>= 250); module max 23.9 / 15.8 ms (<= 50).
- C: restated gate PASS. Pre-warmed first call max 21.7 ms, warm max 23.3 ms, 231/231.
  Original wording: FAIL (0/231 unmodified; cold first call p50 86.7, max 772 ms).
- D: FAIL (readback). E: FAIL (latency). Both repeated once, both failed again; `decisions.md`
  G-D and G-E.

## 2026-12-30 — Phase 0 closed

- Owner accepted the recommendations; plan updated to rev 4. Phase 1 not started.
- Verification before close (commit `737f313`): `cargo check --workspace` ok; `npm test` 4/4;
  `tsc --noEmit` ok; `validate_assets.py` PASS; `unicorn_smoke.py` PASS; both xemu patches apply
  to a clean checkout of `aebf218`.

## 2026-12-30 — Research corrections folded into the plan (rev 5)

- Sources: `nv2a-webgpu-matrix.md` §1 (C1–C10), `hardware-inventory.md` §13, plus the storage
  findings (XMU block size, cluster size, XGD1 offset, ATA unlock, MODE SENSE 0x3E, chunked HDD).
- `verified-facts.md` gets a new §6 of corrections; its original text is unchanged.
- Appendix C acceptance criteria are left as originally written. §10 size estimate not revised.
- Documents only; nothing built or run.
