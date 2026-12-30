# nxdk demo corpus and pass criteria

Source: <https://github.com/XboxDev/nxdk> at commit
`112f0f4a52076a6db1f8f67c6ca7b118cc9341e9`, directory `samples/`.
Build and boot all: `tools/oracles/run_nxdk.sh`.

## Count: the plan's gates cannot be met with these samples

| Plan gate | Asked | What exists at this commit |
|---|---|---|
| Phase 2 "10 named nxdk graphics demos" | 10 | **8** samples whose purpose is visual output (G1–G8). Only **3** of them draw with the NV2A 3D engine (G1–G3). |
| Phase 3 "25 named nxdk demos" | 25 | **17** samples in total. |

The lists below are the real ones and are not padded. **A decision is needed** before the
Phase 2 gate can be evaluated (see "Options").

## Status in xemu (2026-12-29)

All 17 built with clang/lld 23.1.8 and booted from their XISO in xemu `aebf218` plus the
patches in `tools/xemu-patch/`; each showed the output described below. One launch of
`hello++` crashed the host process (SIGSEGV in Apple's `libGLImage.dylib`); the rerun
worked. xemu is the reference here; nothing was checked on real hardware.

## Common pass criteria

* The XBE boots from its XISO through the real kernel, with no unimplemented-device or
  unimplemented-method report, and stays running for 30 s.
* **Static screen (S):** at 30 s, at least 99.5 % of 640×480 pixels are within 8/255 per
  channel of the xemu reference.
* **Animated (A):** compare a capture at the same guest frame number with the same metric.
  Until frame-indexed capture exists, apply the listed checks by inspection.

The thresholds are a proposal; Phase 2 fixes the metric in test config.

## Graphics demos (G1–G8)

| ID | Sample | Draws with | Type | Demo-specific pass criteria |
|---|---|---|---|---|
| G1 | `triangle` | NV2A 3D (pbkit, vertex + register-combiner shaders) | A (static image, live FPS text) | RGB-interpolated triangle (green apex, red bottom-left, blue bottom-right) over a black-to-blue gradient; "Triangle Demo" text; frame counter advances. Mask the counter/FPS rows. |
| G2 | `mesh` | NV2A 3D (textured, lit, transformed mesh) | A | Lit textured "nxdk" lettering rotates on a dark grey background; frame counter advances. |
| G3 | `sdl_gamecontroller` | pbkit fills and text | S | "Testing Controller 1" page with all axes and buttons 0, VID `045e` PID `0202`, given an idle pad in port 1. |
| G4 | `gamma` | DAC gamma ramp over a CPU framebuffer | A (1 s steps) | Each labelled ramp ("Green only", …) visibly changes the same gradient bars as in the reference. |
| G5 | `gamma-fade` | DAC gamma ramp | A | Labelled mix/cinematic fades (linear and smooth) animate and return to the unfaded image. |
| G6 | `sdl` | SDL software renderer to framebuffer | A (random motion) | Ten yellow smiley sprites move and bounce on black with no trails. |
| G7 | `sdl_image` | SDL software renderer, JPEG decode | S | The sky/landscape photograph fills the screen. |
| G8 | `sdl_ttf` | SDL software renderer, FreeType | S | Green "nxdk" centred on black. |

## Other demos (N1–N9)

| ID | Sample | Type | Pass criteria |
|---|---|---|---|
| N1 | `hello` | A | "Hello nxdk!" lines appear, one more every 2 s. |
| N2 | `hello++` | A | Same output, from C++ (static constructors and `std::string` work). |
| N3 | `httpd` | S | IP/mask/gateway lines are printed (`0.0.0.0` with no network). HTTP serving is not tested. |
| N4 | `httpd_bsd` | S | As N3, via BSD sockets. |
| N5 | `led` | — | Draws nothing (the boot logo stays on screen). Pass = the SMC LED-override writes are observed in the emulator's SMBus trace. A screenshot cannot judge it. |
| N6 | `usb` | S | Reports the hub and gamepad connections (VID `0409` PID `55aa`, VID `045e` PID `0202`). |
| N7 | `winapi_drivelist` | S | Drive bitmask `0x1c`; drives `C:\`, `D:\`, `E:\`; "done". |
| N8 | `winapi_filefind` | S | Lists the content of `C:\` (the prebuilt HDD shows `xboxdash.xbe`); "Done!". |
| N9 | `xaudio` | A | "Playing voice..." and audible playback. **The reference is suspect:** in xemu the screen stayed at "Number of callbacks: 2", so callback progress cannot be used as a criterion until this is explained. |

## Serial output

The Phase 1 exit criterion says the nxdk "hello" demo "prints over serial". The stock
sample prints with `debugPrint`, which draws to the screen; its serial log in xemu was
empty. That criterion needs either a small project-owned demo that writes to the UART, or
rewording.

## Options for the missing demos (not adopted)

1. [abaire/nxdk_pgraph_tests](https://github.com/abaire/nxdk_pgraph_tests): NV2A test
   suites (123 `*_tests.cpp` files at `b7f2e38907b00eec92986fb4e27a291b3fe1382f`) that run
   without input and have
   [golden images from real hardware](https://github.com/abaire/nxdk_pgraph_tests_golden_results).
   A much stronger graphics gate than the SDK samples. Cloned to
   `../xbox-emu-ref/candidates/` for counting only; **not built or run**, and whether it
   builds against the pinned nxdk is unverified.
2. Write project-owned demos (synthetic, committable).
3. Reduce the gates to the 8 graphics / 17 total samples. This weakens the plan's gates
   and must be recorded in `plans/decisions.md`.
