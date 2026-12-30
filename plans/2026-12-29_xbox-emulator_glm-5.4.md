# Plan — xbox-emu: the original Xbox in the browser

**Status:** draft for review · 2026-12-29 · glm-5.4 · nothing implemented yet.
**Companion facts:** `plans/research/2026-12-29_verified-facts.md` (disc, xemu tree,
browser platform — all checked today against primary sources).

---

## 0. Decisions already made (your answers)

| Topic | Decision |
|---|---|
| Boot path | **Hardware-level emulation with the real kernel.** You supply the ROM files xemu uses (a 512-byte MCPX boot ROM + a BIOS image); they are never bundled or downloaded. |
| License | **GPL-2.0**; port device models from xemu/QEMU rather than rewriting from specs. |
| Core language | **Rust → WebAssembly** for the CPU, devices, NV2A and APU; **TypeScript** for everything browser-side. |
| Browsers | **Chrome/Edge first**; Safari and Firefox afterwards. (WebGPU is Baseline in 2026, so the later gap is small.) |
| No disc inserted | Boot the **real dashboard** if the HDD image contains `xboxdash.xbe`; otherwise a built-in web launcher styled like the Xbox dashboard. |
| Test corpus | Forza Motorsport xiso, your other ISOs, and **nxdk** open-source demo XBEs. |
| Reference tools | Install **xemu** (Homebrew cask) and **Unicorn** (pip) as test oracles. |

## 1. Goal

A faithful, hardware-level emulator of the original Xbox (2001) that runs in a browser tab:
power on → real boot ROM → real kernel → boot animation → dashboard or game, with games
reading a real XISO from your disk, saving to a virtual hard drive, and reacting to a
gamepad — as closely as a console port allows. The first test title is Forza Motorsport
(2005); the design must work for retail titles generally.

**"Feature complete" means:**

- Boots exactly like the console (1BL → 2BL → kernel → animation → dashboard/game), including
  the console's own error screens when something is missing.
- Runs retail XISOs (plain `.xiso` first; raw XGD dumps later) from a user-picked file.
- NV2A graphics at xemu's level of fidelity (fixed function, vertex programs, register
  combiners, texture shaders, all surface/texture formats it supports).
- Audio through the real APU model; gamepad + keyboard with rumble; memory units.
- Persistent HDD (FATX saves), EEPROM settings (region, video modes, language, AV pack).
- Save states, screenshots, input remapping, a debugger/inspector, and a compatibility list.

**Out of scope for v1:** Xbox Live / Insignia networking, System-Link over the internet,
DVD-movie playback kit, the Chihiro arcade variant, a WebGL2 fallback, and any BIOS-less
"reimplemented kernel" mode (unnecessary since you supply ROMs).

## 2. Why this architecture

1. **QEMU's JIT (TCG) cannot exist in a browser** — WebAssembly has no runtime code
   generation. Compiling xemu to WASM with its TCG interpreter is possible but an order of
   magnitude too slow for games. So the CPU core is new: an interpreter plus a translator
   from x86 to WebAssembly modules that the browser compiles for us (the CheerpX
   technique; independently measured at 3.6–8.9× slower than native on real code).
2. **xemu's hardware models are the compatibility asset** (~49,600 lines of C, almost no
   per-title hacks). Porting them keeps fidelity; only the CPU core and the WebGPU
   renderer are genuinely new.
3. **WebGPU is close to Vulkan**, which xemu already targets; its shader generator emits
   GLSL shared by both backends, which gives us a cheap bridge to WGSL (§4.3).
4. **The real kernel delivers the "port" for free**: boot animation, dashboard, FATX
   saves, DVD handling, error screens, video modes — all come from running Microsoft's
   code on faithful hardware, instead of us re-implementing it.
5. **Threads + shared memory** let the CPU, GPU and audio run in parallel exactly like
   xemu's CPU/renderer/audio threads, using one `SharedArrayBuffer` for guest RAM.

## 3. Architecture

```
┌──────────────────────────── main thread (TypeScript) ─────────────────────────────┐
│ shell UI (boot-first flow, menus, settings, first-run wizard, inspector)          │
│ Gamepad API + keyboard · File System Access (discs) · OPFS (HDD/MU/EEPROM/ROMs)   │
└──────────────┬─────────────────────────────┬─────────────────────────────────────┘
     input state (SAB)              async disc/HDD reads
┌──────────────▼─────────────┐   ┌────────────▼──────────────┐   ┌─────────────────┐
│ machine worker             │   │ renderer worker           │   │ compile workers │
│ Rust/WASM:                 │cmd│ nv2a → WebGPU backend (TS)│   │ JIT modules ·   │
│  x86 core (interp + JIT)   │──▶│ OffscreenCanvas present   │   │ glslang → naga  │
│  devices (IDE/OHCI/SMBus/  │ring│                           │   └─────────────────┘
│  PIC/PIT/APU/PCI/flash)    │   └───────────────────────────┘
└──────────────┬─────────────┘
        PCM ring (SAB)
┌──────────────▼─────────────┐
│ AudioWorklet (48 kHz)      │
└────────────────────────────┘
Shared WebAssembly.Memory: [guest RAM 64 MB][page-attr table][rings][state blocks]
```

**Threads.** The *machine worker* runs the CPU and all devices in one WASM instance
(single-threaded core, like xemu's CPU thread). The *renderer worker* owns the WebGPU
device and the canvas (an `OffscreenCanvas` transferred from the main thread) and consumes
render commands from a ring in shared memory — the same seam xemu uses between `pgraph.c`
and its renderer. *Compile workers* turn hot x86 blocks into WASM modules and GLSL into
WGSL off the hot path. *AudioWorklet* consumes PCM. Cross-origin isolation (COOP/COEP
headers) is required; a single-worker fallback is Phase 5.

**Timing.** A virtual clock driven by host time paces PIT/TSC/vblank/audio. The CPU runs
in ≈1 ms slices, then services device events (disc completions, USB frames, timers,
flips). If the guest cannot keep up, time dilates (slow motion, correct behaviour) rather
than skipping work. Audio is never sped up.

**I/O is asynchronous on the host, synchronous to the guest.** Disc/HDD requests return
"pending" to the guest and complete later with an IRQ — real drives have latency anyway.
GPU readbacks (games that read the framebuffer) block the machine worker with
`Atomics.wait` until the renderer fills a readback buffer; the main thread never blocks.
JSPI (Baseline since Sep 2026) is an option if a device ever needs a true blocking read.

**Shared memory layout** (offsets generated by one header shared with TypeScript):
guest physical RAM at offset 0 so translated code can `i32.load` directly; a per-4 KB page
attribute table (RAM-identity / needs-translation / MMIO) selects fast vs slow path; then
the GPU command ring, PCM ring, input/state blocks, and the JIT dispatch table state.

## 4. Components

### 4.1 CPU core (`crates/x86`) — new

- **Coverage:** full i386 protected mode plus Pentium III Coppermine extensions — x87, MMX,
  **SSE1 only (no SSE2)**, CMOV/FCMOV, CMPXCHG8B, CPUID (what xemu's `pentium3` reports),
  the MSRs the kernel touches, RDTSC at a constant 733 MHz tied to the virtual clock,
  IN/OUT, CLI/STI/HLT, INT/IRET, SYSENTER/SYSEXIT, LOCK atomics (plain RMW on a single
  CPU). Paging with 4 KB and 4 MB pages; segmentation with a "flat segments" fast path
  (all translated blocks are flushed if the kernel ever loads a non-flat segment).
- **Two engines, one decoder and one semantics layer:**
  1. *Interpreter* (tier 0) — the correctness reference and bootstrap path. Rust `match`
     dispatch compiles to a WASM `br_table`.
  2. *JIT-to-WASM translator* (tier 1) — hot basic blocks become WASM functions in a
     shared `WebAssembly.Table`; each returns the next block id and a small dispatcher loop
     does `call_indirect` (tail calls are evaluated in the Phase 0 spike as an
     optimisation). x86 registers are WASM locals; flags are computed lazily with
     flag-liveness inside a block and materialised at block exits; SSE maps to WASM SIMD;
     the x87 stack is an array of `f64` (80-bit exact mode optional, mirroring xemu's
     `hard_fpu` setting). Interrupts are checked at block boundaries; STI shadowing and
     the kernel's `hlt` idle loop are honoured. Self-modifying code: each block checks its
     page's version counter on entry; stores and IDE-DMA into code pages bump the counter
     (a bitmap marks pages that contain code, so the cost is one branch per store).
     One WASM module per 4 KB guest page keeps compiles small (compiled in a worker,
     streamed). Translated bytes may be cached in OPFS per title (optional).
- **MMIO:** pages that are not RAM-identity go through a slow path that calls the bus;
  the Xbox maps RAM identity and the kernel at `0x80000000+` via a handful of large pages,
  so the software TLB is tiny.
- **Correctness first:** differential testing against Unicorn (§7) before any speed work.

### 4.2 Machine and devices (`crates/xbox`) — ported from xemu

| Device | xemu source | Notes / port order |
|---|---|---|
| Machine, RAM, flash, PCI config | `hw/xbox/xbox.c` (534), `xbox_pci.c` (591) | First: memory map, ROM loading, CPU type |
| Interrupts & timers | QEMU i8259 ×2, i8254 PIT (`xbox.c:272,285`) | IRQ routing copied verbatim |
| NV2A | `hw/xbox/nv2a/*` + `pgraph/*` | see §4.3; `null` renderer first (Phase 1) |
| IDE: DVD (ATAPI) + HDD (ATA) | QEMU `hw/ide/{core,atapi,dma}.c` | Async host I/O; XISO/XGD mapping in Rust |
| USB OHCI + XID gamepad + MU | QEMU `hcd-ohci.c`, `xid.c`, `xid-gamepad.c` | 4 ports; interrupt URBs at 4 ms SOF cadence |
| SMBus: SMC, EEPROM, temp, encoders, clock | `amd_smbus.c`, `smbus_*.c`, `eeprom_generation.c` | EEPROM generation gives settings/AV pack |
| Super-I/O (serial) | `lpc47m157.c` (316) | Kernel `DbgPrint`/nxdk debug output → inspector |
| ACPI / power | `acpi_xbox.c` | Power button = reset/power UI |
| APU + AC97 codec I/F | `mcpx/apu/{vp.c, gp_ep.c, dsp/*}`, `mcpx/aci.c` | see §4.4 |
| NIC | `mcpx/nvnet/nvnet.c` (1,093) | Stub with link-down in v1; port later |
| Chihiro | `chihiro*.c` | not ported |

### 4.3 NV2A and the WebGPU renderer (`crates/nv2a` + `web/gpu`)

- **Core (Rust, machine worker):** port PFIFO/pushbuffer parsing (old/new commands,
  jump/call/return, subchannels, DMA objects, notifiers, semaphores), PGRAPH state and
  method dispatch (`methods.h.inc`), texture/surface/swizzle logic (`texture.c`,
  `swizzle.c`, `s3tc.c`), vertex-buffer handling incl. inline buffers and the vertex
  cache (`vertex.c`). Output is a stream of *renderer commands* — the same interface as
  xemu's `renderer.h` — so a null renderer (Phase 1) and the WebGPU backend (Phase 2) are
  interchangeable, and so command streams can be diffed against xemu's (§7).
- **Shaders:** xemu's GLSL generators (`pgraph/glsl/`: `vsh.c`, `vsh-ff.c`, `vsh-prog.c`,
  `psh.c`, `geom.c` ≈ 4,400 lines) are ported *verbatim* to Rust string builders. GLSL →
  SPIR-V with **glslang** compiled to WASM (xemu already vendors it for Vulkan), then
  SPIR-V → WGSL with **naga** (pure Rust) in a compile worker, cached in IndexedDB per
  title. This keeps our shaders byte-for-byte xemu's logic instead of re-deriving 1,800
  lines of register-combiner GLSL in a new syntax. Fallback if the Phase 0 spike fails:
  port the emitters to WGSL directly (more work, same fidelity).
- **Backend (TypeScript, renderer worker):** modelled on xemu's `pgraph/vk/` backend
  (`renderer.c`, `draw.c` 2,197, `surface.c` 1,776, `texture.c` 1,587,
  `surface-compute.c` 605, `display.c` 1,095): render-pass and pipeline management with
  `createRenderPipelineAsync` and a disk cache, vertex uploads via a staging pool from the
  shared guest memory, textures straight from guest RAM as `bc1/bc2/bc3` (DXT1/3/5 are
  linear on Xbox — the forza-explorer work already confirmed this), swizzled/palette/YUV
  formats converted by compute shaders or on the CPU, depth/stencil surface formats,
  blending, scissors, and flip → present.
- **Known WebGPU gaps** (each gets a strategy in the Phase 0 matrix): point size / point
  sprites (no `gl_PointSize` → instanced-quad expansion), thick lines (xemu's Vulkan
  backend sets a dynamic line width; WebGPU has none → quad expansion or 1 px), user
  clip planes (fragment discard with vertex-computed distances), logic ops on float
  targets, separate front/back stencil reference values, "dest color" register-combiner
  inputs (needs the framebuffer as a texture), MSAA layouts, depth/shadow textures.
- **Display:** 480i/p as rendered, 720p/1080i when the EEPROM/AV-pack request it; optional
  scanline/CRT filter and 4:3 / 16:9 framing in the shell.

### 4.4 Audio

Port xemu's APU: the voice processor (`vp.c`, 64 voices with HRTF options), the GP/DSP
engine (`gp_ep.c`) running the kernel-loaded microcode on the DSP interpreter
(`dsp/interp/dsp_cpu.c`; xemu's host-side DSP JIT is optional and later), and the AC97
codec interface (`aci.c`) with its buffer descriptors. Mixed stereo PCM goes to a shared
ring consumed by an AudioWorklet at 48 kHz. Autoplay policy: audio starts on the first
user gesture (the power-on click).

### 4.5 Input

XID gamepad over the emulated OHCI controller, fed by the Gamepad API (standard mapping)
and a keyboard map; four ports; rumble through `GamepadHapticActuator` where the browser
supports it (Chrome does). Memory units appear as USB mass storage backed by FATX images.

### 4.6 Storage and files

| Data | Where it lives | Notes |
|---|---|---|
| Disc images | User's files via File System Access API (handles persisted in IndexedDB; `<input type=file>` fallback) | Never loaded whole; `File.slice()` random reads with an LBA read-ahead cache. XISO vs raw XGD detected by the volume-descriptor scan already proven in `forza-explorer/extractor/fm1/xdvdfs.py` (re-implemented in Rust). |
| ROMs (boot ROM + BIOS) | Picked by the user, copied into OPFS | Validated by size (512 B; 256 KB–1 MB) and against the xemu docs; never committed. |
| HDD | OPFS chunked sparse image (8 GB default; FATX-formatted on first boot by a Rust port of xemu's formatter) | Import a real dump for the dashboard; export/import saves. |
| Memory units | OPFS | FATX formatted. |
| EEPROM | OPFS blob | Generated like xemu's `eeprom_generation.c`; edited by the settings UI (region, video modes, language, AV pack). |
| Settings, shader cache, JIT cache, save states | IndexedDB / OPFS | |

### 4.7 User experience ("port" feel)

The app opens as a console: a power-on gesture, then the real boot sequence in a
full-screen canvas. With no disc, the real dashboard boots if present, else the built-in
launcher (Xbox green/orange visual language) lists disc images and recent titles. A host
overlay (gamepad- or keyboard-driven, opens paused) offers: change disc, settings (video,
audio, controllers, storage, EEPROM), save states, screenshots, and the inspector. A
first-run wizard asks for the two ROM files and a disc folder. Error screens produced by
the real kernel (missing dashboard/HDD: errors 5, 7, 13, 16, 21 …) get a plain-language
caption from the shell.

### 4.8 Debugger / inspector

Memory and register viewers, instruction trace, the live pushbuffer and the generated
shader for each draw, texture viewer, frame advance, performance overlay (guest MIPS, JIT
coverage, GPU frame time). Besides development, this is the tool that can capture the exact
vertex programs Forza uses for its instanced trees — the open question in
`forza-explorer/HANDOFF.md`. REA (the reverse-engineering MCP server) is used when we need
to decompile user-supplied binaries (kernel, XBE) to answer such questions.

## 5. Fidelity checklist

Boot sequence (1BL, 2BL, kernel init, animation) · dashboard from HDD dump · console error
screens · XDVDFS from plain XISO and raw XGD · FATX on HDD/MU with real save layouts ·
EEPROM settings incl. AV pack, HDTV modes, PAL/NTSC, widescreen, language · DVD tray
(eject, media-change notification, multi-disc) · 4 controller ports with XID reports,
expansion slots, rumble · APU with DSP microcode · NV2A feature set at xemu parity ·
video output modes with optional CRT filter · region/media checks performed by the real
kernel (no bypass) · deterministic time (TSC/PIT/vblank relationships) · save states.

## 6. Roadmap with gates

Each phase ends with something you can see and a go/no-go gate. Progress is logged in
`plans/progress.md` after every milestone (your forza-explorer convention).

### Phase 0 — Foundations and spikes (kill the unknowns first)
- Repo scaffold: Cargo workspace + Vite/TypeScript + vitest + puppeteer; COOP/COEP dev
  server; add the `wasm32-unknown-unknown` target (and `wasm32-wasip1-threads` if atomics
  are needed); GPL-2.0 `LICENSE`, `NOTICE` crediting xemu/QEMU, `.gitignore` for ROMs,
  ISOs, HDD images and game-derived traces.
- Install xemu and Unicorn; you provide the ROM files; xemu boots Forza once so we capture
  reference screenshots and serial output.
- Spike A — interpreter speed on a kernel-like microbenchmark (Node and Chrome). **Gate: ≥ 60 MIPS.**
- Spike B — JIT-to-WASM microbenchmark: `call_indirect` dispatcher vs tail calls, compile
  latency for 4 KB-page modules in a worker. **Gate: ≥ 250 MIPS and ≤ 50 ms per module.**
- Spike C — GLSL → glslang(WASM) → SPIR-V → naga(WASM) → WGSL on real xemu shader text.
  **Gate: every sample translates in ≤ 50 ms in a worker.**
- Spike D — WebGPU in a worker: `writeBuffer` from shared-memory views, `bc1–3` uploads,
  synchronous readback via `Atomics.wait`. **Gate: ≥ 300 MB/s upload, ≤ 4 ms readback at 640×480.**
- Spike E — disc streaming throughput and latency on the 3.5 GB xiso. **Gate: ≥ 50 MB/s, ≤ 5 ms for 2 MB reads.**
- Finish the open research items (Appendix C) and the NV2A → WebGPU feature matrix.

### Phase 1 — The kernel boots (interpreter only, null renderer)
Complete x86 interpreter (Unicorn-diff tested) · machine skeleton (RAM, flash, PCI, PIC,
PIT, serial) · SMBus + generated EEPROM · ACPI stubs · OHCI + XID · IDE with ATAPI DVD
serving the XISO and a FATX HDD, both with async host I/O · NV2A register file + pushbuffer
parser + null renderer (notifiers, semaphores, flips → black frames) · boot diagnostics
(serial log, MMIO trace, unhandled-register report, crash dumps).
**Exit:** with your ROMs and the Forza xiso, the real 1BL → 2BL → kernel runs, CDX
launches `Forza.xbe`, and Forza executes game code — even if it takes minutes of
wall-clock. An nxdk "hello" demo prints over serial.

### Phase 2 — It renders (WebGPU backend)
Renderer worker and WebGPU backend (render passes, async pipelines + cache, vertex
staging, DXT textures, depth/stencil, blending) · shader pipeline from Spike C · flips →
present · frame-diff tool against xemu in headless Chrome.
**Exit:** boot animation, CDX menu and Forza's legal/title/menu screens match xemu
screenshots within a perceptual tolerance; ten nxdk graphics demos render.

### Phase 3 — It plays (JIT, audio, input, saves)
JIT tier for hot blocks with invalidation and interrupt points · APU port → AudioWorklet ·
Gamepad/keyboard → XID, rumble, four ports · FATX saves (E:\UDATA) and MUs persisted in
OPFS, with export/import.
**Exit:** a Forza race at Tsukuba loads, is drivable with a gamepad, with audio, at
≥ 30 fps in real time (or, if the JIT misses full speed, at a documented fraction with
correct timing); a save survives a page reload; 25 nxdk demos pass.

### Phase 4 — Most games (compatibility and completeness)
Compatibility runs over your ISOs and nxdk with fixes in fidelity order · remaining NV2A
features (MSAA, cube/3D textures, depth textures, point sprites, thick lines, clip
planes, logic ops, two-sided stencil, border colour, anisotropic) · dashboard from an HDD
dump · video modes · EEPROM settings UI · multi-disc swap · NIC link state.
**Exit:** every title you own that xemu rates "playable" reaches at least "ingame" here
(target: playable), the dashboard boots, and all nxdk samples pass.

### Phase 5 — Port polish
Save states · screenshots/video · remapping · settings persistence · UI styling ·
performance passes (block linking, caches) · Safari/Firefox (feature detection,
single-worker fallback) · packaging and hosting notes (COOP/COEP) · docs and legal.
**Exit:** a new user goes from zero to driving Forza with only their ROMs and an xiso.

## 7. Testing and verification

- **CPU:** decoder vectors from open x86 test data; random-program differential testing
  against Unicorn (constrained generator: no privileged or I/O instructions; compare
  registers, flags, memory); targeted sequences per instruction class; known pitfall: QEMU/
  Unicorn leave some flags undefined — the harness masks those.
- **Devices:** unit tests against recorded xemu behaviour (ATAPI responses, FATX, SMBus/
  EEPROM, OHCI enumeration).
- **Graphics:** differential replay — run xemu from source with a small patch that dumps
  the renderer command stream plus the guest bytes it read; replay the same pushbuffer
  bytes through our `nv2a` crate in Node and diff the command streams. Then perceptual
  screenshot diffs against xemu at fixed frames in headless Chrome (WebGPU via
  `--enable-unsafe-webgpu --use-angle=metal`).
- **Audio:** WAV dumps from both emulators compared by correlation.
- **Compatibility database:** `compat/<titleid>.json` (boots / ingame / playable, notes,
  last tested commit), regenerated by the test runner.
- **Performance:** MIPS, JIT coverage, frame time and upload throughput tracked in a
  `perf/` log so regressions are visible per milestone.

## 8. Risks and mitigations

| Risk | Severity | Mitigation |
|---|---|---|
| Browser x86 emulation lands well below full speed | High | Phase 0 spikes A/B decide early; interpreter kept as reference; CheerpX shows 2–9× of native is attainable; slow-motion fallback preserves correct timing. |
| xemu port is large (~50k lines of C) | High | Phase order puts the smallest path to a boot first; every device is independent; the renderer seam allows a null renderer early. |
| WebGPU lacks features xemu's Vulkan path uses | Medium | Feature matrix in Phase 0; per-feature shader/geometry workarounds; measure on real titles before polishing. |
| GLSL→WGSL bridge (glslang + naga) hits unsupported constructs | Medium | Spike C before depending on it; fallback is a direct WGSL port of the generators. |
| The real kernel stresses untested corners at boot (IDE identify strings, USB enumeration, EEPROM checksum) | Medium | Port xemu exactly; serial/`DbgPrint` output and MMIO traces; compare against xemu's boot trace. |
| Cross-origin isolation not available when hosted plainly | Low (Chrome-first) | Dev server and docs ship the headers; single-worker fallback later. |
| Scope creep toward "everything" | Medium | Phased gates; non-goals listed; compatibility list makes progress measurable. |
| Legal | Low | GPL-2.0 compliance; ROMs/ISOs/dumps user-supplied and never committed; same policy as forza-explorer. |

## 9. Repository layout and conventions

```
xbox-emu/
  plans/                 this plan, research notes, progress log
  crates/
    x86/                 decoder, interpreter, JIT translator (WASM encoder), tests
    xbox/                machine, bus, PCI, PIC/PIT, IDE, OHCI+XID, SMBus/EEPROM, ACPI, serial
    nv2a/                pfifo, pgraph, pbus..pvideo, texture/swizzle, GLSL generators
    apu/                 vp, gp_ep, DSP interpreter, ACI
    xbe/                 XBE/XDVDFS/FATX parsers for tools and tests
  web/
    src/                 shell UI, settings, storage, input
    workers/             machine, renderer, compile
    worklets/            audio
    gpu/                 WebGPU backend (renderer, draw, surface, texture, display)
  tools/                 xbe-info, trace/diff tools, compat runner
  test/                  vectors, nxdk list, golden traces (no game data committed)
```

Conventions: GPL-2.0 `LICENSE` + `NOTICE`; plans and progress in `plans/`; normal prose;
nothing derived from game data or ROMs in the repository; WebGPU/WASM features detected at
runtime, never assumed.

## 10. Sizing and critical path

Rough new-code estimate: Rust ≈ 30k lines (x86 incl. JIT 12k, machine 8k, NV2A core 8k,
APU 2–3k), TypeScript ≈ 12k (WebGPU backend 7k, UI 3k, storage/input/audio 2k). The
critical path is **CPU JIT performance** (Phase 3 gate) and the **WebGPU backend** (Phase
2); the device ports are voluminous but mechanical. Phases are sized by their exit
criteria rather than dates; Phase 1–2 is the long pole before anything is playable.

## 11. Questions for your review

1. **ROMs:** please have the two files xemu documents (512-byte MCPX boot ROM and a BIOS
   image) ready for Phase 0, so xemu can validate them before we depend on them.
2. **HDD dump:** do you have (or can you make) one containing `xboxdash.xbe`? If not, the
   web launcher covers the no-disc case until you do.
3. **Performance framing:** full speed is the target but not guaranteed; is "correct but
   slower" acceptable as a Phase 3 outcome while optimisation continues?
4. **Shader bridge:** approve the spike-first approach (glslang + naga) with a direct WGSL
   port as fallback?
5. **Inspector in Phase 1–2** (as a debugging aid) rather than waiting for Phase 5?
6. **Deployment:** local dev server only for now, or prepare for static hosting with
   COOP/COEP headers from the start?
7. **Naming:** keep `xbox-emu` as the repo and product name?

## Appendix A — Host interface sketch

Imports (machine → host): `disc_read(lba, count, req_id)`, `hdd_read/write`, `gpu_kick`,
`audio_push`, `time_now_ns`, `rumble(port, l, r)`, `eeprom_save`, `log`.
Exports (host → machine): `reset`, `load_rom(kind, ptr, len)`, `run_slice(budget_ns)`,
`set_input(state)`, `io_complete(req_id)`, `jit_register(page, table_index)`.
Rings: GPU commands (machine → renderer), readbacks (renderer → machine, completion via
`Atomics.notify`), PCM (machine → worklet), input snapshot (main → machine).

## Appendix B — Guest-memory layout sketch

```
0x0000_0000 … 0x03FF_FFFF  guest RAM (64 MB)            — linear offset 0 in WASM memory
0x8000_0000 …              kernel virtual space (mapped by guest page tables)
0xFD00_0000 …              NV2A MMIO                   — page-attr = MMIO → slow path
0xFE80_0000 / 0xFED0_0000 … MCPX: APU/ACI, OHCI, NIC   — exact bases copied from xemu
0xFF00_0000 …              flash (BIOS) + 1BL at top
port I/O                   PIC 0x20/0xA0, PIT 0x40, IDE 0x1F0/0x170, serial, SMBus, PCI 0xCF8
```
(Exact MMIO bases and IRQ numbers are copied from `hw/xbox/xbox.c` in Phase 1.)

## Appendix C — Open research (Phase 0, inline)

1. Full xemu hardware inventory: devices, MMIO bases, IRQs, DMA, memory map, boot flow,
   what the kernel needs at each boot step, error codes.
2. NV2A → WebGPU feature matrix with xemu locations and strategies (incl. how xemu's
   Vulkan path handles point sprites and clip planes).
3. Browser API details for 2026 (WebGPU limits, OPFS/File access performance, audio
   latency, Gamepad haptics, headless-Chrome WebGPU flags).
4. CPU-in-WASM state of the art (CheerpX, v86, QEMU-TCI) and expected MIPS on this machine.
5. Disc/storage: XGD layouts and layer breaks, ATPI/ATA command sets the kernel issues,
   FATX partition/cluster sizes, EEPROM layout, AV-pack detection, save-image header.
6. Kernel-HLE landscape — no longer needed for the architecture; only the "real kernel's
   boot expectations" half survives, merged into item 1.
