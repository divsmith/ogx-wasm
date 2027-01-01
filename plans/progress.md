# Progress log

Every entry records the milestone, commit hash, commands run, and raw results.
Entries are history; the status below is current.

## Current status (2027-01-01)

Phase 0 is closed. Milestones 1a, 1b and 1c are met, so the Phase 1 exit
criterion is met **in the native runner** (entries below). Phase 2 has not started; its entry gate
G-GEOM passed on 2027-01-01.

| Phase 0 item | Result |
|---|---|
| Repo scaffold | Done |
| Oracles and corpus | Done, with the gaps listed under "Oracles and corpus" below |
| Spike A, interpreter speed | PASS |
| Spike B, JIT-to-WASM | PASS |
| Spike C, shader bridge | PASS as restated; FAILED as first written |
| Spike D, WebGPU upload/readback | **FAILED** (readback); proceeding with documented risk |
| Spike E, disc streaming | **FAILED** (latency); proceeding with documented risk |
| Appendix C research 1–5 and NV2A → WebGPU matrix | Done |

Carried forward (details in `decisions.md`):

- G-E: read-ahead cache added in 1b and measured in Chrome on 2027-01-01 (entry below). To be measured
  again when the machine runs near real time; until then the gate stays FAILED.
- Before Phase 2 renderer work: name the `nxdk_pgraph_tests` suites.
- In Phase 2: re-measure readback headed, with real frames and CPU load (G-D).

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

## 2026-12-30 — Milestone 1a: boot ROM and 2BL

- Commit: `8aa4d34`.
- Added: interpreter (`crates/x86`), machine (`crates/xbox`: RAM, flash, MCPX overlay, PCI, PIC,
  PIT, Super-I/O serial, NV2A registers, and a minimal SMBus/SMC), runner `xbox-boot`,
  xemu trace oracle (`tools/trace/`), Unicorn differential test (`tools/cpu-diff/`).
- **Criterion: PASS.** Our port/MMIO trace matches xemu's in strict mode (no tolerances) through
  reference line 322, the last 2BL access:
  `python3 tools/trace/compare.py artifacts/trace/reference.trace artifacts/trace/ours/boot.trace --strict --until 322`
  → `matched: 322 accesses` / `RESULT: match through reference line 322`.
  Reference: xemu `aebf218` plus the trace patch (SHA-256 `c35a5f14…d356a1`). Ours: `e242dcb1…5d7a`,
  identical over two runs. Negative control: one changed value is reported as a divergence.
- Milestones (lines; stage taken from xemu's logged pc): MCPX ROM 1–229; MCPX disable 230–231;
  SMC challenge 238–259; response 265/272; kernel from 323.
- Beyond the criterion: the trace still matches through line 382 (kernel). First divergence at 383:
  IDE (00:09.0) command/status reads `00000000`, xemu `02800000`. Left for 1b. With the budget
  raised to 200 M instructions the CPU is at `8001b02e`, as at 50 M; not investigated.
- Checks: `cargo test --workspace` 19 + 6 passed; `cargo clippy --workspace --all-targets` no
  warnings; `cargo fmt --check` ok; wasm32 library build ok; `tools/cpu-diff/diff.py --cases
  20000` seeds 11 and 12, 0 mismatches each; `npm test` 4/4; `tsc --noEmit` ok.
- Not covered by the evidence: RAM contents (only port/MMIO accesses are compared); the
  differential test omits paging, segmentation, far transfers, interrupts, system instructions
  and I/O; x87/MMX/SSE are unimplemented (reported, not skipped); the wasm build was not run.
  `tools/trace/build.sh` was not run from a clean copy.
- **Speed:** about 21 MIPS over the first 10 M instructions and 34–37 MIPS over longer runs,
  native release, load average 4–8. Spike A measured 123 MIPS. Cause not profiled.
- Observed: 2BL runs at linear `0x0040xxxx`, not `0x80400000` as `hardware-inventory.md` says.

## 2026-12-31 — Milestone 1b: kernel init, storage, USB

- Commit: `8aa4d34`.
- Added: x87, MMX and SSE1 (`crates/x86`); NV2A register file, FIFO and null PGRAPH
  (`crates/nv2a`); APU front end and AC97 (`crates/apu`); ACPI, RTC, EEPROM generation, IDE with
  ATAPI, raw/qcow2 images, read-ahead cache, OHCI, hubs and the XID gamepad (`crates/xbox`).
- **Criterion: PASS in the native runner**, with USB read as in `decisions.md` (the title, not the
  kernel, enumerates it). The BIOS boots to the dashboard without a disc, and with the Forza disc
  it launches the title, which sets up OHCI and keeps rendering into the null renderer.
  (Correction, 2027-01-01: that title is the disc's `default.xbe`, the CDX menu, not Forza. The
  no-disc run stopped during the boot animation, with the dashboard loaded but not yet running;
  the 1c entry has a longer run in which it runs.)
- Disc boot: `xbox-boot … --dvd <xiso> --gamepad 1 --cpi 4 --max 2400000000 --max-trace 3000000`:
  13.1 s virtual, 671 flips, no FIFO error, 66 s host. Compared per device with
  `compare.py artifacts/trace/disc.trace artifacts/trace/ours/disc.trace --by-device`:
  - Full match: IDE 7,838, PCI config 2,194, RTC 482, AC97 170, other MMIO 68, other ports 8.
  - OHCI: the first 395 accesses match, then two interrupts arrive together instead of apart. No
    access occurs only in ours. The reference also rewrites HcFmInterval about every 3 vblanks: the
    title steers USB frames by the audio sample counter, which drifts in xemu and not in ours.
  - SMBus: 2,202 accesses in both, in a different order; one status read differs. ACPI, APU and NV2A
    differ in timing and polling counts; they were not matched value for value.
- No-disc boot (700 M instructions): IDE 1,336, PCI 2,190, RTC 482, AC97 107 and the "other"
  groups match `reference.trace` fully; 48 flips.
- Read-ahead (G-E), 111 disc reads up to the title's start, modelled host latency:

  | Host fetch | Cached | Guest delay p50 / p95 / max (ms) | Total (ms) |
  |---|---|---|---|
  | 1 ms | 103 | 0.20 / 0.79 / 1.00 | 27.6 |
  | 7 ms | 100 | 0.20 / 6.79 / 7.00 | 85.1 |
  | 31 ms | 100 | 0.20 / 30.79 / 31.00 | 314.6 |

- Checks: `cargo test --release --workspace` 79 passed; `cargo clippy --workspace --all-targets` no
  warnings; `cargo fmt --check` ok; wasm32 library build
  ok; `npm test` 4/4; `tsc --noEmit` ok; `diff.py --cases 10000 --seed 22` 0 mismatches;
  `diff.py --float --cases 15000 --length 25 --seed 21` 1 mismatch: both SSE operands are NaN, where
  Unicorn applies the x87 rule and we return the first operand.
- Found by the float tests and fixed: x87 single precision also cut the exponent range; the NaN
  returned for two NaN operands; condition bits after FSCALE with a NaN.
- **Not covered:** the WASM build has not been run, and no browser code drives the disks yet, so
  browser latency is unmeasured. Not compared with Unicorn: transcendental functions, 64-bit
  precision, directed rounding of arithmetic, exception flags (x87 arithmetic is done in `f64` and
  exceptions are never delivered). Not modelled: isochronous USB, memory units, APU DSPs, network.
- **Speed:** about 36 MIPS native; Spike A measured 123.

## 2027-01-01 — Milestone 1c: userland

- Commit: `ec9096a`.
- Added: serial test program (`test/serial/`), XBE header parser (`crates/xbe`), and in `xbox-boot`
  title reporting, `--press <button>@<ms>`, `--serial <file>` and `--dump-ram <file>`.
- **Criterion: PASS in the native runner.** All runs use `--cpi 8`, chosen so that they get past the
  boot animation in about a minute. "Slices" are 256-instruction slices that end inside the title's image.
  - **HDD dashboard** (no disc, 1.4 G instructions): `xboxdash.xbe` is loaded from C: and runs
    (232,125 slices), 312 flips.
  - **CDX launches Forza** (retail disc, A pressed every second from 3 s, 1.9 G instructions): CDX
    loads at 0.3 s, `Forza.xbe` (title `4d53006e`) at 11.1 s virtual; then 2,163,475 slices in Forza
    code, 635 disc reads, no FIFO error, 58 s host. Start works too. Presses from 12 s launch
    it at 12.1 s. Control: with no press CDX was still running at 15.3 s.
  - **Forza against xemu** (`make_forza_direct.py` copy, no CDX): all 1,123 ATA/ATAPI commands we
    issued equal the first 1,123 of xemu's 2,754, in order, with the same LBAs. Ours ended on its
    instruction budget. PCI config, RTC and the "other" groups match fully; OHCI, SMBus, NV2A
    and the audio devices differ as described for 1b.
  - **Serial program**: 251 bytes, identical to xemu with `-device lpc47m157`. It also reads
    C:, and writes, flushes, rereads and deletes a 40,000-byte file on E: through the kernel's FATX
    code; 0 failures.
- Checks: `cargo test --release --workspace` 81 passed; clippy no warnings; `cargo fmt --check` ok;
  wasm32 library build ok; `npm test` 4/4; `tsc --noEmit` ok.
- **Not covered:** the WASM build has still not been run. Forza was followed for about 10 s of
  virtual time after launch, while it was loading; nothing is drawn, so what it would show is unknown.
  The retail CDX path was not compared with xemu, which has no scripted input. Guest disk writes
  are lost at exit. There is no FATX/XDVDFS parser of our own: the kernel reads both.
- To repeat: `test/serial/build.sh`, then `xbox-boot … --dvd artifacts/serial/xbox-emu-serial.iso
  --cpi 8 --max 1200000000 --serial <file>`.

## 2027-01-01 — The core runs in Chrome

- Commit: `9549b01`.
- Added: `crates/xbox/src/console.rs` (the run loop, shared by both builds), `crates/web` (WASM interface,
  no generated glue), a machine worker and a start page in `web/`, and
  `web/scripts/boot-in-chrome.mjs`, which boots real files in Chrome. The worker runs slices of about
  1 ms, reads the disc with async `File.slice()` and the hard disk image with `FileReaderSync`.
- **Same machine in both builds:** without a disc, after 300,000,255 instructions the registers and
  all of RAM hash to `4a1b03ab38c2f6d0` in Chrome 159 and natively.
- **Forza in Chrome** (retail disc, A pressed from 3 s, 1.7 G instructions, 58 s): CDX launches
  `Forza.xbe` at instruction 1,015,283,710, as natively; then 1,382,799 slices in its code.
- **Serial program in Chrome:** 251 bytes, identical to xemu.
- **Speed in Chrome:** 11.5 MIPS at first; 23 to 29 after fetching code 16 bytes at a time and saving
  segment registers only when an instruction changes them. Native went from 27 to 37 MIPS on a 500 M
  instruction disc boot. State hashes did not change. The time left is spread over decoding, x87 and
  dispatch, so more needs cached decoding or the JIT. At `--cpi 8` real time is about 92 MIPS, so Chrome
  runs at 25 to 30 % of it. `+simd128` and `-bulk-memory` made no measurable difference.
- **Disc latency (G-E):** 617 guest reads, 600 cached. Chrome's fetches took p50 2.18, p95 3.58, max
  5.84 ms of real time; the guest saw p50 0.20, p95 0.20, max 2.80 ms of virtual time. Virtual time
  runs at about a third of real time here, which hides latency, and the file may have been in the
  system's cache. So this does not close the gate.
- Checks: `cargo test --release --workspace` 83 passed; clippy (native and wasm32) no warnings;
  `cargo fmt --check` ok; `npm test` 4/4; `tsc --noEmit` ok; `diff.py --cases 10000 --seed 31` 0
  mismatches; `diff.py --float --cases 8000 --length 25 --seed 32` 1, the known case of two NaN operands.
- **Not covered:** headed Chrome, other browsers, OPFS storage (hard disk writes are lost when the
  tab closes), input from a real gamepad or keyboard, sound and picture.

## 2027-01-01 — G-GEOM passed

- Commit: none yet (work is uncommitted in the working tree).
- Command: `spikes/g-geom/run.sh`. Raw results: `spikes/g-geom/results/{scenes,perf}.json`.
- **Scenes:** 268 (112 fill, 156 line and point). Fill: 17,984,324 pixels, 105 depths off by 1 step, none by
  more; flat colour identical; 173 smooth pixels off by 1/255. Line and point: 793,698 pixels, 18 depths
  off by 1. The `EQUAL` pass missed 0 pixels.
- **GPU time** (100,000 vertices, 200 draws, 640x480, ten runs of 200 frames, pooled): indexed meshes p50
  2.27, p95 3.47 ms; strips p50 2.24, p95 3.25; with polygon offset p50 2.43, p95 3.47. Without the
  assembly step: p50 2.47, p95 2.64 (meshes). With almost no pixels: 1.52 against 0.39 ms.
- Earlier attempts, the rules they led to, and what is not covered: `decisions.md`, same date.
