# Test oracles and corpus (plan §6, Phase 0)

Recorded on 2026-12-29: MacBook M1 Pro, macOS 26.6.2.

## Versions

| Item | Version / commit |
|---|---|
| xemu source | `aebf21894f2b7260e736827943f7e1d8d9b041bd` (reports `0.8.141-8-gaebf21894f`) |
| xemu release app (Homebrew cask) | 0.8.141, commit `9896f073e739a46102d8f4b97c7eaa3bac54c1aa` |
| Unicorn | 2.1.4 (`requirements.txt`), Python 3.15.3 |
| nxdk | `112f0f4a52076a6db1f8f67c6ca7b118cc9341e9` with its submodules |
| nxdk toolchain | Homebrew clang / lld 23.1.8, plus bison, flex |
| xemu toolchain | Apple clang 21.0.0, ninja 1.11.1, Python 3.12, PyYAML 6.0.5, dylibbundler |

## Commands

```sh
# 1. ROM / HDD / XISO validation (read-only); exit 0 = pass
python3 tools/oracles/validate_assets.py > artifacts/xemu/asset-validation.txt

# 2. Unicorn
pip install --user --break-system-packages -r tools/oracles/requirements.txt
python3 tools/oracles/unicorn_smoke.py

# 3. xemu with the oracle patches (build.sh copies the pinned checkout, never edits it)
brew install ninja pkg-config python@3.12 dylibbundler
tools/xemu-patch/build.sh

# 4. Forza in xemu with renderer dump and screenshots
tools/xemu-patch/run_dump.sh forza-boot "<forza.xiso.iso>"     # retail boot: animation + CDX menu
python3 tools/oracles/make_forza_direct.py                     # CDX-bypass copy under artifacts/
XEMU_SHOT_INTERVAL=5 python3 tools/oracles/run_xemu.py --xemu <patched xemu> \
    --run-dir artifacts/xemu/forza-direct/run --shots-dir reference/forza-direct \
    --dvd artifacts/xemu/forza-direct/forza-direct.xiso.iso --at 100

# 5. nxdk samples: build all 17 and boot each
brew install llvm lld bison flex cmake
tools/oracles/run_nxdk.sh
```

## Asset identities

| File | Check |
|---|---|
| `mcpx_1.0.bin` | 512 B, MD5 `d49c52a4102f6df7bcf8d0617ac475ed` |
| `Complex_4627.bin` | 1 MiB, MD5 `ec00e31e746de2473acfe7903c5a4cb7` |
| HDD / XISO | SHA-256 in the validation output |

## Isolation

`run_xemu.py` copies MCPX, BIOS and HDD into the run directory, uses its own config and
EEPROM there, disables the shader cache, and stops only the process it started. After the
Phase 0 runs the three originals matched their earlier SHA-256 and the XISO kept its size
and mtime.

## Capture limits (measured)

* **Serial log is empty** (0 bytes) for every run: the retail kernel and titles print
  nothing on the Super-I/O UART, even with `-device lpc47m157 -serial file:`. It cannot
  serve as a boot oracle; Phase 1 boot tracing needs MMIO/port traces or gdbstub instead.
* **No QMP `screendump`** in xemu ("command not found"), and macOS `screencapture` of the
  window failed ("could not create image from window", consistent with a missing Screen
  Recording permission). Screenshots therefore come from patch `0002`
  (`XEMU_SHOT_INTERVAL=<s>`), which uses xemu's own guest-framebuffer screenshot code.
  The release cask cannot capture unattended.
* The retail disc boots the CDX launcher, which waits for a button press. Keyboard input
  is not injected. Forza itself was reached with `make_forza_direct.py`, a modified copy
  in which `default.xbe` points at `Forza.xbe`; its references are **not** the retail boot
  path. Only unattended screens (intro videos) were reached, not the menus.
* Screenshot times are wall-clock and not frame-exact; a frame-diff gate needs a
  frame-indexed capture.

## Verified results

* Asset validation: PASS, 0 failures (`artifacts/xemu/asset-validation.txt`).
* Unicorn smoke test: PASS (`artifacts/xemu/unicorn-smoke.txt`).
* Forza boot dump (`artifacts/xemu/forza-boot-dump.txt`): 7,298 ops (3,535 draws),
  268 MB, stopped by the 256 MB cap; `read_dump.py` hash-checked the first 64 MiB of
  payload. About 96 % of the payload is colour-surface snapshots. Only `OpenGL`, xemu's
  default renderer on macOS, was exercised; no dump has `image_blit`, `flush_draw`,
  report or palette records, so those paths are untested.
* nxdk: 17/17 samples built and ran (`test/nxdk.md`).
* One host-process crash in about 25 launches (SIGSEGV in Apple's `libGLImage.dylib`).

## Outputs (all gitignored, game-derived)

| Path | Contents |
|---|---|
| `reference/forza-boot/` | boot animation, CDX menu |
| `reference/forza-direct/` | Forza intro sequence |
| `reference/nxdk/<sample>/` | one set per nxdk sample |
| `artifacts/xemu/<run>/` | config, xemu output, serial log, `dump/nv2a_dump.bin` |

Dump format: `tools/xemu-patch/FORMAT.md`.

`build.sh` was run on a working copy that had already been built once unpatched; a run
from a fresh copy has not been timed or verified end to end.
