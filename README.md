# xbox-emu

A hardware-level original Xbox (2001) emulator for the browser. The real MCPX
boot ROM, BIOS/kernel and user-supplied disc/HDD images run on emulated Xbox
hardware; x86 code is interpreted and JIT-translated to WebAssembly, and NV2A
graphics render through WebGPU.

**Status:** Phase 1 is done. The boot ROM, BIOS, dashboard and a retail disc's first title run natively and
in Chrome, at about a quarter of real speed. Nothing is drawn yet: the WebGPU renderer (Phase 2) is next.
Start with `plans/HANDOFF.md`.

## Repository layout

- `crates/` — Rust workspace (`x86`, `xbox`, `nv2a`, `apu`, `xbe`, `web`).
- `web/` — Vite + TypeScript shell, worker layout, tests; COOP/COEP dev and preview servers.
- `deploy/` — static-host header configurations (nginx; Vercel/Cloudflare via `web/`).
- `spikes/` — Phase 0 benchmark spikes A–E and the G-GEOM prototype, with raw measured output.
- `tools/` — oracle/patch/tooling scripts.
- `test/` — test plans and synthetic fixtures (no game data).
- `plans/` — plan, handoff, progress/decision logs and Phase 0 research deliverables.

## Commands

```sh
# Rust workspace
cargo check --workspace
rustup target list --installed

# Web scaffold (installs Vite, TypeScript, vitest, Puppeteer)
npm install
npm test
npm run typecheck
npm run build
npm run dev          # http://127.0.0.1:5173 with COOP/COEP
```

## Data policy

ROMs, BIOS images, HDD/disc images and game-derived traces are never committed.
Supply your own files locally (for example under `Xbox-Emulator-Files/`, which is
gitignored). Reference captures and oracle output go to gitignored `artifacts/`.

## License

GPL-2.0-only. See `LICENSE` and `NOTICE` for xemu/QEMU attribution. Portions are
derived from xemu and QEMU; all upstream notices remain in their source files.
