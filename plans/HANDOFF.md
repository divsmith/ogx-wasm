# Handoff

State on 2027-01-01. Read this first, then `decisions.md` (why) and `progress.md` (evidence).
The plan is `2026-12-29_xbox-emulator_glm-5.4.md` (rev 5).

## Where things stand

- **Phases 0 and 1 are done.** The real boot ROM, BIOS and kernel run on emulated hardware. The HDD dashboard
  runs, and the Forza disc's menu (CDX) launches `Forza.xbe` when A or Start is pressed
  (from about 11 s of virtual time).
- **The same core runs in Chrome** and launches Forza at the same instruction as the native build.
- **Nothing is drawn yet.** NV2A commands go to a null renderer. There is no sound and no real controller
  input (presses are scripted), and hard disk writes are lost at exit.
- **The Phase 2 entry gate, G-GEOM, has passed.** The renderer itself has not been started.

## Next: Phase 2, the WebGPU renderer

1. Name the two `nxdk_pgraph_tests` suites the exit criterion needs, in `decisions.md`.
2. Port xemu's shader generators (`pgraph/glsl/`) to Rust, with the source rewrites from
   `spikes/c/web/rewrite.mjs` and the three G-GEOM rules in `decisions.md`:
   protect `precise`, batch vertex programs into few dispatches, remove unread pixel shader inputs.
   `spikes/g-geom/web/shaders.mjs` is the working reference for the geometry part.
3. Build the renderer worker and backend. First target: the boot animation, compared with xemu.
4. Re-measure readback (gate G-D) headed, with real frames and CPU load.

## Open problems

| Problem | State |
|---|---|
| Speed | Chrome runs at 23 to 29 MIPS, 25 to 30 % of real time at `--cpi 8`. Native is about 37. Needs cached decoding or the JIT (planned for Phase 3). |
| G-D, WebGPU readback | FAILED in Phase 0; accepted as a documented risk. |
| G-E, disc latency | FAILED; the Chrome figures look good, but slow emulation hides latency. Measure again near real time. |
| G-GEOM margin | GPU time p95 is 3.47 ms against 4 ms, and two of ten runs were over. Tested on one GPU only. |
| CPU accuracy | One known mismatch with Unicorn (SSE with two NaN operands). x87 arithmetic uses `f64`, and its exceptions are never delivered. |
| Timing | OHCI, SMBus, APU and NV2A accesses differ from xemu in order or count (see 1b in `progress.md`). |

## Layout

| Path | What |
|---|---|
| `crates/x86` | interpreter |
| `crates/xbox` (package `xbox-xbox`) | machine, devices, `console.rs` (the run loop both builds share), `xbox-boot` runner |
| `crates/nv2a`, `apu`, `xbe` | NV2A registers and FIFO, audio front end, XBE header parser |
| `crates/web` (package `xbox-web`) | WASM interface |
| `web/` | start page, machine worker, `scripts/boot-in-chrome.mjs` |
| `spikes/` | gate experiments with raw results |
| `test/serial/` | our nxdk test program for UART and FATX |
| `tools/` | CPU comparison with Unicorn, xemu patches, trace capture and comparison |

## What you need outside the repo

- `Xbox-Emulator-Files/` (gitignored): `mcpx/mcpx_1.0.bin`, `bios/Complex_4627.bin`, `hdd/xbox_hdd.qcow2`. Treat
  these as read-only.
- A Forza disc image (xiso). `tools/oracles/make_forza_direct.py` makes a copy that skips CDX.
- `../xbox-emu-ref/` with `xemu` (commit `aebf218`) and `nxdk`.
- `artifacts/` (gitignored): reference traces and `trace/eeprom.bin`; `tools/oracles/README.md` and
  `tools/trace/` make them.

## Commands

```sh
# Native. This launches Forza at 12.1 s of virtual time; the menu ignores a press at 3 s.
# Short runs only show the boot animation: use about 1.1 billion instructions or more.
cargo build --release
./target/release/xbox-boot --mcpx Xbox-Emulator-Files/mcpx/mcpx_1.0.bin \
  --bios Xbox-Emulator-Files/bios/Complex_4627.bin --hdd Xbox-Emulator-Files/hdd/xbox_hdd.qcow2 \
  --eeprom artifacts/trace/eeprom.bin --time 1798641529 --cpi 8 --max 1900000000 \
  --gamepad 1 --dvd <disc.iso> --press a@12000

# Chrome (build first)
npm run build
node web/scripts/boot-in-chrome.mjs --mcpx <f> --bios <f> --hdd <f> --eeprom <f> --disc <f> \
  --query 'time=1798641529&cpi=8&limit=300000000'

# Checks before a commit
cargo test --release --workspace
cargo clippy --workspace --all-targets
cargo clippy -p xbox-web --target wasm32-unknown-unknown
cargo fmt --check
npm test && npm run typecheck
python3 tools/cpu-diff/diff.py --cases 10000 --seed 31          # needs tools/oracles/requirements.txt
python3 tools/cpu-diff/diff.py --float --cases 8000 --seed 32

# The geometry gate (needs spikes/c/run.sh once)
spikes/g-geom/run.sh
```

Without a disc, both builds must give state hash `4a1b03ab38c2f6d0` after 300 million instructions.
An intended timing or device change alters it; native and Chrome must still agree.

## Rules that are easy to break

- Nothing taken from ROMs or games goes in the repo, which is public.
- Write a gate's limits down before measuring, and never skip a failed gate silently.
- Device state stays plain serializable data. DMA goes through `Ram`. Pending I/O completes in a later slice.
- In `crates/x86`, call `touch_segs()` before changing `segs` or `cpl` (debug builds check this).
- The CPU has x87, MMX and SSE1 only.
- Log milestones in `progress.md` with the commit, commands and raw results; decisions go in `decisions.md`.
