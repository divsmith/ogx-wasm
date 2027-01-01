# Plan — xbox-emu: the original Xbox in the browser

**Status:** rev 5 (Phase 0 decisions and research corrections applied, 2026-12-30; see `plans/decisions.md`) · Phase 0 complete with two gates recorded as failed (D readback, E latency) · Phase 1 in progress: 1a, 1b and 1c met in the native runner (see `plans/progress.md`); Phase 2 entry gate G-GEOM next.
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
| No disc inserted | If the HDD image contains `xboxdash.xbe`, the **real kernel boots it** (the prebuilt xemu HDD contains xemu's open-source dashboard; a Microsoft dashboard is optional and needs a user dump). Otherwise the **host shell launcher** is shown; choosing a disc resets the machine with that disc as boot media, and the real kernel boots the disc. See §4.7. |
| Test corpus | Forza Motorsport xiso + **nxdk** open-source demo XBEs (explicit list and pass criteria in `test/nxdk.md`). Additional retail XISOs can be added as supplied; none are required for phase gates. |
| Reference tools | Install **xemu** (Homebrew cask) and **Unicorn** (pip) as test oracles; also **build xemu from source** at a pinned commit for the renderer-command stream patch. |
| Assets on hand | The workspace already has `Xbox-Emulator-Files/mcpx/mcpx_1.0.bin` (512 B), `bios/Complex_4627.bin` (1 MiB) and `hdd/xbox_hdd.qcow2` (8 GiB virtual qcow2); all gitignored. Validate them with xemu before depending on them. |
| Shader bridge | Spike **glslang(WASM) → SPIR-V → naga(WASM) → WGSL** on real xemu shader output; direct WGSL port of xemu's generators is the fallback if the spike misses its gate. |
| Diagnostics | Minimal inspector (serial log, MMIO trace, unhandled-register report, register/memory view, crash dump) is **Phase 1**. Full inspector is Phase 5. |
| Save states | Deferred to **post-v1** (not a v1 gate), but serializability/quiescing requirements (§4.9) constrain designs from Phase 1 onward so they remain cheap to add. |
| Dashboard | Supplied `xbox_hdd.qcow2` (xemu's open-source dashboard) is the dashboard test image; a Microsoft dashboard dump is optional and not required for v1. |
| Performance | Correct-but-slower is accepted as a Phase 3 outcome with a logged measured fraction and optimization plan; full speed (≥30 fps on the reference machine) remains the v1 target and is re-checked at each later gate. |
| Hosting | COOP/COEP-ready **dev server and static-host config from Phase 0**, not only local dev. |
| Naming | Keep `xbox-emu` as repo and product name. |

## 1. Goal

A faithful, hardware-level emulator of the original Xbox (2001) that runs in a browser tab:
power on → boot ROM → kernel → boot animation → dashboard or game, with games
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
- Screenshots, input remapping, a debugger/inspector, and a compatibility list.

**Post-v1:** save states (§4.9), video recording, single-worker Safari/Firefox fallback.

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
Shared WebAssembly.Memory: [guest RAM 64 MB][page-attr/TLB data][code-page versions][rings][state blocks]
```

**Threads.** The *machine worker* runs the CPU and all devices in one WASM instance
(single-threaded core, like xemu's CPU thread). The *renderer worker* owns the WebGPU
device and the canvas (an `OffscreenCanvas` transferred from the main thread) and consumes
render commands from a ring in shared memory — the same seam xemu uses between `pgraph.c`
and its renderer. *Compile workers* turn hot x86 blocks into WASM modules and GLSL into
WGSL off the hot path. `WebAssembly.Module` is structured-cloneable, so a compile worker
posts a `Module` to the machine worker, which instantiates it against shared memory and
inserts its exports into the machine worker's **own (worker-local)** `WebAssembly.Table`.
Tables and instances cannot be shared across workers; only the `SharedArrayBuffer`-backed
memory and rings are shared. *AudioWorklet* consumes PCM. Cross-origin isolation
(COOP/COEP) is required; a single-worker fallback is Phase 5.

**Timing and host scheduling.** The machine worker calls the WASM export
`run_slice(budget_ns)` for ≈1 ms slices and returns to the JS event loop between slices.
Host work (I/O completions, renderer signals, input) is serviced there and delivered to the
guest on the next slice. Yielding uses `MessageChannel` / `scheduler.postTask` rather than
clamped timers; per-slice return/yield overhead is measured in Spikes A/B. A virtual clock
driven by host time paces PIT/TSC/vblank/audio. If the guest cannot keep up, time dilates
(slow motion, correct behaviour) rather than skipping work. Audio is never sped up; when
virtual time falls behind host audio, the ring underruns and the worklet outputs silence or
holds the last frame until resync (§4.4).

**I/O is asynchronous on the host, synchronous to the guest.** Disc/HDD requests return
"pending" to the guest and complete later with an IRQ — real drives have latency anyway.
Host I/O happens in JS/main or worker async tasks and completions enter the machine worker
as events (`io_complete`), never by blocking the WASM call. HDD/MU files in OPFS can use
synchronous access handles inside workers where available; user-picked disc files use
async `File.slice()` reads. GPU readbacks (games that read the framebuffer) block the
machine worker with `Atomics.wait` until the renderer fills a readback buffer; the renderer
must never wait on the machine worker while servicing that readback. Flip/present
completion from the renderer is a timing input to the virtual vblank, so slow GPU work
dilates virtual time rather than desynchronising PIT/TSC/vblank. The main thread never
blocks. JSPI (Baseline since Sep 2026) is an option if a device ever needs a true blocking
read.

**Shared memory layout** (offsets generated by one header shared with TypeScript):
guest physical RAM at offset 0 so translated code can `i32.load` directly; a per-4 KB page
attribute table (RAM / MMIO / device) and software-TLB data selecting fast vs slow paths;
per-physical-page code version counters for SMC; then the GPU command ring, PCM ring,
input/state blocks, and renderer/audio completion state. The JIT dispatch table lives in
the machine worker, not in shared memory.

## 4. Components

### 4.1 CPU core (`crates/x86`) — new

- **Coverage:** starts from CPU reset in **16-bit real mode** at the reset vector
  (`CS.base = 0xFFFF0000`, `EIP = 0xFFF0`), which lies in the **MCPX ROM overlay**, not in
  flash. 1BL leaves real mode almost immediately; real and big-real mode must still be
  correct before the switch to **protected mode**; segment bases/limits;
  GDT/LDT/IDT, ring transitions/TSS, paging with 4 KB and 4 MB pages; full i386 plus
  Pentium III Coppermine extensions — x87, MMX, **SSE1 only (no SSE2)**, CMOV/FCMOV,
  CMPXCHG8B, CPUID (what xemu's `pentium3` reports), the MSRs the kernel touches, RDTSC at
  a constant 733 MHz tied to the virtual clock, IN/OUT, CLI/STI/HLT, INT/IRET,
  SYSENTER/SYSEXIT, LOCK atomics (plain RMW on a single CPU).
- **Exceptions must be precise:** #DE, #UD, #GP, #PF, #DB, #NM, faults vs traps, correct
  error codes, state restored to the faulting instruction. Interrupts are sampled at block
  boundaries; STI shadowing and the kernel's `hlt` idle loop are honoured. Lazy flags are
  materialised before any faulting or helper-call exit as well as block exits.
- **Two engines, one decoder and one semantics layer:**
  1. *Interpreter* (tier 0) — the correctness reference and bootstrap path. Rust `match`
     dispatch compiles to a WASM `br_table`.
  2. *JIT-to-WASM translator* (tier 1) — hot basic blocks become WASM functions placed in
     the machine worker's `WebAssembly.Table`; each block has a fixed ABI: GPRs/EIP/flags
     (and x86 state pointer) in via parameters/shared scratch, updated state plus next
     block id out (multi-value or state block). Rare/privileged instructions and fault
     paths call interpreter helper functions through a fixed helper table. Each block
     prologue checks interrupt-pending, the software TLB entry, and the code-page version
     counter. SSE maps to WASM SIMD; the x87 stack is an array of `f64` (80-bit exact mode
     optional, mirroring xemu's `hard_fpu` setting). Tail calls are evaluated in Spike B as
     an optimisation.
- **Self-modifying code and translation caching:** each physical page has a version
  counter; CPU stores **and every device/DMA writer** (IDE, OHCI, APU/DSP DMA, any other
  bus master) into a code page bump it. Blocks check on entry and on cross-page jumps;
  translations are keyed by physical page + version, and TLB is flushed on CR3/page-table
  writes. Translated bytes may be cached in OPFS per title keyed by content hash (optional).
- **Memory path:** translated code accesses guest memory via a software TLB mapping guest
  linear page → physical page/host offset + permissions, populated on miss; non-RAM pages
  (MMIO) go through the slow path that calls the bus. The Xbox maps RAM and the kernel at
  `0x80000000+` via a handful of large pages, so the TLB is tiny.
- **Correctness first:** differential testing against Unicorn (§7) before any speed work;
  real-mode and exception-precision tests come before kernel bring-up.

### 4.2 Machine and devices (`crates/xbox`) — ported from xemu

| Device | xemu source | Notes / port order |
|---|---|---|
| Machine, RAM, flash, PCI config | `hw/xbox/xbox.c` (534), `xbox_pci.c` (591) | First: memory map, ROM loading, CPU type/reset state. Device MMIO/I/O bases are guest-programmed PCI BARs. TSC 733,333,333 Hz. The MCPX overlay is a writable, BIOS-sized window at the top of 4 GiB with the 512-byte ROM at its end, removed via LPC config 0x80 bit 1 |
| Interrupts & timers | QEMU i8259 ×2, i8254 PIT (`xbox.c:272,285`) | Routing is guest-programmed (LPC 0x64/0x68/0x6C): port the mechanism, not a table. PIT clock 1.125 MHz. Include ELCR and the Xbox i8259 deviations |
| NV2A | `hw/xbox/nv2a/*` + `pgraph/*` | see §4.3; `null` renderer first (Phase 1); include register files needed by kernel/boot (PFIFO, PGRAPH, PFB/PRAMIN, PTIMER, PCRTC, PBUS/PVIDEO as inventory shows) |
| IDE: DVD (ATAPI) + HDD (ATA) | QEMU `hw/ide/{core,atapi,dma}.c` | Async host I/O; XISO/XGD mapping in Rust (raw XGD1 adds 0x18300000 to guest reads); ATA SECURITY UNLOCK; ATAPI MODE SENSE page 0x3E fails as in xemu; HDD backing supports imported qcow2 or raw chunk store (§4.6) |
| USB OHCI + XID gamepad + MU | QEMU `hcd-ohci.c`, `dev-hub.c`, `dev-storage.c`, `xid.c`, `xid-gamepad.c` | 4 ports; controller internal USB hub; interrupt URBs at 4 ms SOF cadence; XMU is `usb-storage` behind the hub, unpartitioned FATX (4096-byte FATX sectors over 512-byte USB blocks). Fixed hub topology (inventory §9.1) |
| SMBus: SMC, EEPROM, temp, encoders, clock | `amd_smbus.c`, `smbus_*.c`, `eeprom_generation.c` | EEPROM generation gives settings/AV pack |
| Super-I/O (serial) | `lpc47m157.c` (316) | Not instantiated by default in xemu; retail-derived kernels print nothing. Used by our own UART test program → inspector |
| ACPI / power | `acpi_xbox.c` | Power button = reset/power UI. PM timer 3.375 MHz |
| RTC, DMA controller | QEMU `mc146818rtc.c`, `i8257.c` | RTC at 0x70 (IRQ 8, pre-seeded CMOS); 8237 |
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
  `psh.c`; with `geom.c` ≈ 4,400 lines) are ported to Rust string builders, with the Spike C
  source rewrites built in. `geom.c` cannot be used as it is: WebGPU has no geometry stage and xemu
  uses one for every non-point primitive. Instead vertex programs run in compute passes and the
  vertex shader assembles primitives (gate G-GEOM, passed; rules in `decisions.md`, 2027-01-01). GLSL →
  SPIR-V with **glslang** compiled to WASM (xemu already vendors it for Vulkan), then
  SPIR-V → WGSL with **naga** (pure Rust) in a compile worker, cached in IndexedDB per
  title. This keeps our shaders close to xemu's logic instead of re-deriving 1,800 lines of
  register-combiner GLSL in a new syntax. WGSL may assume no NaN/Inf and has no `precise`,
  so those paths need executed differential tests. Fallback if rendered output does not
  match xemu: port the emitters to WGSL directly.
- **Backend (TypeScript, renderer worker):** modelled on xemu's `pgraph/vk/` backend
  (`renderer.c`, `draw.c` 2,197, `surface.c` 1,776, `texture.c` 1,587,
  `surface-compute.c` 605, `display.c` 1,095): render-pass and pipeline management with
  `createRenderPipelineAsync` and a disk cache, vertex uploads via a staging pool from the
  shared guest memory, DXT textures decoded to RGBA8 as xemu does (native `bc1/bc2/bc3` is a
  later optimisation, compared against that decoder; it cannot express border textures),
  swizzled/palette/YUV
  formats converted by compute shaders or on the CPU, depth/stencil surface formats,
  blending, scissors, and flip → present.
- **Known WebGPU gaps** (strategies in `plans/research/nv2a-webgpu-matrix.md`): no geometry
  shader (the largest: depth/W, flat shading, quads, fill modes); occlusion queries give no
  pixel counts; WGSL NaN/Inf and `precise`; no clamp-to-border or sampler LOD bias; no packed
  16-bit render targets; depth copy restrictions; no logic ops; no fans, quads or loops;
  8 vertex buffers; point size (xemu uses native `gl_PointSize`, so quad expansion is new
  code). **Not gaps:** NV2A clipping is a pixel-shader discard texture mode; anti-aliasing is
  supersampled surfaces, not MSAA; one stencil reference suffices; combiners have no
  destination-colour input; line width only scales with xemu's upscale factor.
- **Display:** 480i/p as rendered, 720p/1080i when the EEPROM/AV-pack request it; optional
  scanline/CRT filter and 4:3 / 16:9 framing in the shell.

### 4.4 Audio

Port xemu's APU: the voice processor (`vp.c`, 64 voices with HRTF options), the GP/DSP
engine (`gp_ep.c`) running the kernel-loaded microcode on the DSP interpreter
(`dsp/interp/dsp_cpu.c`; xemu's host-side DSP JIT is optional and later), and the AC97
codec interface (`aci.c`) with its buffer descriptors. Mixed stereo PCM goes to a shared
ring consumed by an AudioWorklet at 48 kHz. Autoplay policy: audio starts on the first
user gesture (the power-on click). On guest time dilation/underrun the worklet emits
silence or holds the previous sample until the ring refills (no pitch shift, no speed-up);
resync is recorded for the performance overlay.

### 4.5 Input

XID gamepad over the emulated OHCI controller, fed by the Gamepad API (standard mapping)
and a keyboard map; four ports; rumble through `GamepadHapticActuator` where the browser
supports it (Chrome does). Memory units are `usb-storage` devices on each controller's
internal USB hub, backed by unpartitioned FATX images (4096-byte FATX sectors; the USB
device reports 512-byte blocks).

### 4.6 Storage and files

| Data | Where it lives | Notes |
|---|---|---|
| Disc images | User's files via File System Access API (handles persisted in IndexedDB; `<input type=file>` fallback) | Never loaded whole; `File.slice()` random reads with an LBA read-ahead cache. XISO vs raw XGD detected by the volume-descriptor scan already proven in `forza-explorer/extractor/fm1/xdvdfs.py` (re-implemented in Rust). |
| ROMs (boot ROM + BIOS) | Picked by the user (the workspace already has `Xbox-Emulator-Files/mcpx/mcpx_1.0.bin` 512 B and `bios/Complex_4627.bin` 1 MiB), copied into OPFS | Validate with xemu; gitignored; never committed. |
| HDD | One OPFS file of appended chunks plus a chunk map (8 GB virtual; unwritten chunks read as zero; a truncated 8 GiB file is charged in full) | Import existing `Xbox-Emulator-Files/hdd/xbox_hdd.qcow2` (8 GiB virtual qcow2) via a browser-side qcow2 reader or pre-convert offline with `qemu-img`; request persistent storage and check quota. If a blank image is needed, create partitions + FATX in Rust — xemu itself does not format the HDD at first boot (its prebuilt image was generated out-of-tree with pyfatx from `xemu-dashboard`). Cluster size varies by partition, so read it from each superblock. Import/export saves. Note: the prebuilt image's `xboxdash.xbe` is xemu's open-source dashboard, not Microsoft's. |
| Memory units | OPFS | Unpartitioned FATX images with 4096-byte FATX sectors, exposed as `usb-storage` (512-byte blocks) behind the controller USB hub; format/init in Rust. The sector figure rests on a public report, not yet tested. |
| EEPROM | OPFS blob | Generated like xemu's `eeprom_generation.c`; edited by the settings UI (region, video modes, language, AV pack). |
| Settings, shader cache, JIT cache | IndexedDB / OPFS | Save states (post-v1) will use the same stores per §4.9. |

### 4.7 User experience ("port" feel)

The app opens as a console: a power-on gesture, then the real boot sequence in a
full-screen canvas. With no disc, the real kernel boots `xboxdash.xbe` from the HDD if
present (the prebuilt image satisfies this with the open-source dashboard; a Microsoft
dashboard is optional and requires a user dump, not a v1 requirement). If there is no
dashboard on the HDD, the shell shows the
built-in launcher (Xbox green/orange visual language, host UI, not guest code) listing
disc images and recent titles; choosing a disc requests a machine **reset with that image
as boot media**, so the real kernel boots the disc. A host overlay (gamepad- or
keyboard-driven, opens paused) offers: change disc, settings (video, audio, controllers,
storage, EEPROM), screenshots, and the inspector. Opening the overlay pauses
the machine at a slice boundary and quiesces renderer/audio. A first-run wizard asks for
the two ROM files and a disc folder. Error screens produced by the real kernel (missing
dashboard/HDD: errors 5, 7, 13, 16, 21 …) get a plain-language caption from the shell.

### 4.8 Debugger / inspector

**Phase 1 baseline:** serial log (our UART program), hardware-access trace, MMIO trace with unhandled-register report,
register/memory viewer, crash dumps at bad jumps/unhandled MMIO. **Phase 5 full inspector:**
instruction trace, live pushbuffer and the generated shader for each draw, texture viewer,
frame advance, performance overlay (guest MIPS, JIT coverage, GPU frame time). Besides
development, this is the tool that can capture the exact vertex programs Forza uses for its
instanced trees — the open question in `forza-explorer/HANDOFF.md`. REA (the
reverse-engineering MCP server) is used when we need to decompile user-supplied binaries
(kernel, XBE) to answer such questions.

### 4.9 Save states and quiescence (post-v1; design constraints from Phase 1)

Save states are deferred to post-v1 and are not part of any v1 phase gate, but the
architecture must support them from the start so they can be added without reworking the
workers or devices:

- All device/CPU state is plain serializable data owned by the machine worker; no host
  pointers or JS objects. GPU logical state (NV2A registers, surfaces/textures, queues) is
  serialized; compiled WebGPU pipelines are recreated from disk cache on restore.
- Snapshot creation happens at a machine-slice boundary. The shell asks machine, renderer
  and audio to quiesce; machine waits for renderer/audio acknowledgements (no new GPU
  commands dispatched, PCM ring position captured), serializes CPU/devices/EEPROM and a
  consistent HDD view (flush or snapshot dirty chunks), then resumes. Restore reverses the
  order and resets the AudioWorklet ring.
- JIT-translated code is not serialized; it is recompiled/cached by physical page content
  hash and validated by the serialized page-version counters and TLB state.
- Tests: round-trip snapshot/restore at fixed frames compares CPU state, RAM hash and
  rendered frame hash; restore after page reload; snapshot during pending IDE/DMA.

## 5. Fidelity checklist

Boot sequence (reset in the MCPX overlay, 1BL, 2BL, kernel init, animation) · dashboard from HDD dump ·
console error screens · XDVDFS from plain XISO and raw XGD · FATX on HDD/MU with real save
layouts · EEPROM settings incl. AV pack, HDTV modes, PAL/NTSC, widescreen, language · DVD
tray (eject, media-change notification, multi-disc) · 4 controller ports with XID reports,
expansion slots, rumble, memory units · APU with DSP microcode · NV2A feature set at xemu
parity · video output modes with optional CRT filter · region/media checks performed by the
kernel in the BIOS you supply (we add no bypass of our own; the current BIOS, Complex 4627, is a modified retail image) · deterministic time (TSC/PIT/vblank relationships).

## 6. Roadmap with gates

Each phase ends with something you can see and a go/no-go gate. Progress is logged in
`plans/progress.md` after every milestone; any missed gate and the resulting decision
(fallback, re-scope, or proceed with documented risk) is logged in `plans/decisions.md`.
A gate is not bypassed silently.

### Phase 0 — Foundations and spikes (kill the unknowns first)
- Repo scaffold: Cargo workspace + Vite/TypeScript + vitest + puppeteer; COOP/COEP dev
  server **and static-host config/headers**; add `wasm32-unknown-unknown` target (and
  `wasm32-wasip1-threads` if atomics are needed); GPL-2.0 `LICENSE`, `NOTICE` crediting
  xemu/QEMU, `.gitignore` for ROMs, ISOs, HDD images and game-derived traces.
- Oracles and corpus: install xemu cask + pin Unicorn; **checkout and build xemu from
  source** at commit `aebf218` (with the small renderer-command-stream dump patch in
  `tools/xemu-patch/`); validate the existing ROM/HDD assets in `Xbox-Emulator-Files/` by
  booting Forza once in xemu and capturing reference screenshots/serial log; build the
  nxdk toolchain and record the exact demo list + pass criteria in `test/nxdk.md`.
- Spike A — interpreter speed on a kernel-like microbenchmark (Node and Chrome). **Gate:
  ≥ 60 MIPS.** Also measure per-slice JS return/yield overhead.
- Spike B — JIT-to-WASM microbenchmark: `call_indirect` dispatcher vs tail calls, compile
  latency for 4 KB-page modules in a worker, posting `WebAssembly.Module` to the machine
  worker. **Gate: ≥ 250 MIPS and ≤ 50 ms per module.**
- Spike C — GLSL → glslang(WASM) → SPIR-V → naga(WASM) → WGSL on real xemu shader text.
  **Gate: every vertex and pixel sample translates, with source rewrites, and is accepted by
  Chrome in ≤ 50 ms in a pre-warmed worker** (restated 2026-12-29; geometry shaders are
  covered by G-GEOM).
- Spike D — WebGPU in a worker: `writeBuffer` from shared-memory views, `bc1–3` uploads,
  synchronous readback via `Atomics.wait`. **Gate: ≥ 300 MB/s upload, ≤ 4 ms readback at
  640×480.**
- Spike E — disc streaming throughput and latency on the 3.5 GB xiso. **Gate: ≥ 50 MB/s,
  ≤ 5 ms for 2 MB reads.**
- Finish Appendix C research as written deliverables in `plans/research/` (Phase 1 does not
  start until items 1–5 exist) and the NV2A → WebGPU feature matrix.
- **Gate failure policy:** on any red gate, record in `plans/decisions.md` whether to
  apply the stated fallback (e.g. start the JIT earlier, relax interpreter-only Phase 1,
  direct WGSL port, adjust timing model) or stop; record measured numbers.

### Phase 1 — The kernel boots (interpreter only, null renderer)
Spike E's latency gate failed: add a read-ahead cache to the disc layer in 1b and measure
the delay the guest sees.

- **Boot milestones signal** (Phase 1): a hardware-access trace (I/O ports, SMC/LED writes)
  compared against xemu. The supplied BIOS printed nothing on serial in xemu.
- **1a — boot ROM:** CPU interpreter with real/protected mode + exceptions; machine
  skeleton (RAM, flash, PCI, PIC, PIT, serial); 1BL and 2BL reached, shown by the access trace matching xemu's.
- **1b — kernel init:** SMBus + generated EEPROM + SMC, ACPI stubs, IDE with ATAPI DVD
  serving the XISO and HDD (qcow2/raw chunk store, async host I/O), OHCI + internal hub +
  XID, NV2A register file + pushbuffer parser + null renderer (notifiers, semaphores,
  flips → black frames). Kernel init reaches storage/USB enumeration.
- **1c — userland:** FATX HDD (open-source dashboard from prebuilt image or kernel error
  screens), CDX launches `Forza.xbe`, Forza executes game code; our own nxdk test program
  writes to the serial port and the output appears.
- Phase 1 baseline diagnostics: serial log, MMIO trace, unhandled-register report,
  register/memory view, crash dumps.
- **Exit:** with the ROMs and Forza xiso, the real 1BL → 2BL → kernel runs, CDX launches
  `Forza.xbe`, and Forza executes game code — even if it takes minutes of wall-clock. Our own
  nxdk test program, which drives the UART itself, prints over serial.

### Phase 2 — It renders (WebGPU backend)
**Entry gate G-GEOM:** before renderer work, a design and prototype replacing the geometry
shader (depth/W, flat shading, quads, fill modes), executed and compared with xemu, against
thresholds written down before measuring (**passed 2027-01-01**). Re-measure the failed Spike D readback gate here,
headed, with real frames and CPU load; read back only dirty surfaces.

Renderer worker and WebGPU backend (render passes, async pipelines + cache, vertex
staging, DXT textures, depth/stencil, blending) · shader pipeline from Spike C · flips →
present · frame-diff tool against xemu in headless Chrome.
**Exit:** boot animation, CDX menu and Forza's legal/title/menu screens match xemu
screenshots within a recorded perceptual threshold (metric + threshold fixed in test
config, e.g. per-pixel ΔE/SSIM), and 10 named graphics tests render correctly: the 8 visual nxdk
samples in `test/nxdk.md` plus at least 2 suites from `abaire/nxdk_pgraph_tests`.

### Phase 3 — It plays (JIT, audio, input, saves)
JIT tier for hot blocks with the §4.1 ABI, invalidation and interrupt points · APU port →
AudioWorklet · Gamepad/keyboard → XID, rumble, four ports · FATX saves (E:\UDATA) and MUs
persisted in OPFS, with export/import.
**Exit:** a Forza race at Tsukuba loads, is drivable with a gamepad, with audio, with
correct timing; the target is ≥ 30 fps in real time. Correct-but-slower is accepted as a
Phase 3 outcome if the measured fraction and optimization plan are logged in
`plans/decisions.md` (full speed remains the v1 target and is re-checked at each later
gate). A FATX game save survives a page reload; 25 named tests pass: the 17 nxdk samples in `test/nxdk.md` plus 8
`nxdk_pgraph_tests` suites (suites named once built, before Phase 2 starts).

### Phase 4 — Most games (compatibility and completeness)
Compatibility runs over the corpus (Forza, any additional retail ISOs supplied, and nxdk) with fixes in fidelity order · remaining NV2A
features (supersampled anti-aliasing modes, cube/3D textures, depth textures, point sprites, clip-plane
texture mode, logic ops, occlusion counts, border colour, anisotropic) · Microsoft dashboard
from an HDD dump (optional, if supplied; open-source dashboard already covered in Phase 1) ·
video modes · EEPROM settings UI · multi-disc swap · NIC link state · performance passes
toward the v1 real-time target.
**Exit:** every title in the corpus that xemu rates "playable" reaches at least "ingame"
here (target: playable), the open-source dashboard boots, and all named nxdk samples in
`test/nxdk.md` pass.

### Phase 5 — Port polish
Screenshots/video · remapping · settings persistence · UI styling · full inspector
(beyond Phase 1 baseline) · performance passes (block linking, caches) toward the v1
real-time target (or a recorded decision accepting the shortfall) · Safari/Firefox
(feature detection, single-worker fallback) · packaging and hosting notes (COOP/COEP) ·
docs and legal.
**Exit:** a new user goes from zero to driving Forza at the target performance (or with a
logged decision) using only their ROMs and an xiso.

### Post-v1 — Save states and extras
Save states per §4.9 (quiescing, logical GPU state serialization, HDD snapshot, round-trip
tests) · any deferred Safari/Firefox polish beyond the single-worker fallback.

## 7. Testing and verification

- **CPU:** decoder vectors from open x86 test data; real-mode/reset and protected-mode
  boot tests; exception-precision tests (faulting instruction leaves exact state);
  random-program differential testing against Unicorn (constrained generator: no
  privileged or I/O instructions; compare registers, flags, memory); targeted sequences
  per instruction class; known pitfall: QEMU/Unicorn leave some flags undefined — the
  harness masks those.
- **Devices:** unit tests against recorded xemu behaviour (ATAPI responses, qcow2 import,
  FATX HDD/MU including the 4096-byte-FATX-sector XMU, SMBus/EEPROM, OHCI hub/enumeration);
  scheduler/event-order tests (pending I/O completes on a later slice only);
  state-serialization checks for the §4.9 constraints (full save-state round-trip tests
  arrive with the post-v1 feature).
- **Graphics:** differential replay — run xemu from source with a small patch that dumps
  the renderer command stream plus the guest bytes it read; replay the same pushbuffer
  bytes through our `nv2a` crate in Node and diff the command streams. Then perceptual
  screenshot diffs against xemu at fixed frames in headless Chrome (WebGPU via
  `--enable-unsafe-webgpu --use-angle=metal`), using the recorded metric/threshold and
  screen list.
- **Audio:** WAV dumps from both emulators compared by correlation; underrun/time-dilation
  behavior checked (no speed-up/pitch shift).
- **Compatibility database:** `compat/<titleid>.json` (boots / ingame / playable, notes,
  last tested commit), regenerated by the test runner over the corpus defined in
  `test/nxdk.md` and your disc list.
- **Performance:** MIPS, JIT coverage, frame time and upload throughput tracked in a
  `perf/` log so regressions are visible per milestone.

## 8. Risks and mitigations

| Risk | Severity | Mitigation |
|---|---|---|
| Browser x86 emulation lands well below full speed | High | Phase 0 spikes A/B decide early; interpreter kept as reference; CheerpX shows 2–9× of native is attainable; slow-motion fallback preserves correct timing; missed gates trigger written decision in `plans/decisions.md`. |
| CPU boot modes and exceptions (real mode, precise faults, SMC/TLB invalidation) | High | Real-mode reset/1BL tests and Unicorn differential suite before kernel bring-up; interpreter correctness reference first; device/DMA writers all bump page versions. |
| Async host I/O and worker event loop stalls | Medium | Slice-and-yield contract measured in Spikes A/B; OPFS sync handles for HDD; disc via async `File.slice()`; never block machine worker on JS promises; readback-atomics protocol tested. |
| xemu port is large (~50k lines of C) | High | Phase order puts the smallest path to a boot first; every device is independent; the renderer seam allows a null renderer early; re-estimate after Phase 0. |
| WebGPU lacks features xemu's Vulkan path uses | Medium | Feature matrix (done); per-feature workarounds; measure on real titles before polishing. |
| No WebGPU geometry stage | High | Gate G-GEOM before renderer work; main risk is depth invariance for EQUAL multipass. |
| GLSL→WGSL bridge (glslang + naga) hits unsupported constructs | Medium | Spike C before depending on it; fallback is a direct WGSL port of the generators. |
| Save states span workers/GPU/HDD (post-v1) | Medium | Out of v1 gates; serializable state and quiescence contract enforced from Phase 1; renderer rebuilds caches from logical state; round-trip tests before the post-v1 feature ships. |
| Storage assets don't match app assumptions (qcow2 HDD, xemu-dashboard vs MS dashboard, XMU sector/block sizes) | Low | qcow2 import path in Phase 1; open-source dashboard for boot tests; XMU modeled as usb-storage behind hub; MS dashboard explicitly a user-supplied dump. |
| The real kernel stresses untested corners at boot (IDE identify strings, USB enumeration, EEPROM checksum) | Medium | Port xemu exactly; hardware-access and MMIO traces; compare against xemu's boot trace; Phase 1 sub-milestones. |
| Cross-origin isolation not available when hosted plainly | Low (Chrome-first) | Dev server and static-host configs ship headers from Phase 0; single-worker fallback later. |
| Scope creep toward "everything" | Medium | Phased gates; non-goals listed; compatibility list makes progress measurable. |
| Legal | Low | GPL-2.0 compliance; ROMs/ISOs/dumps user-supplied and never committed; same policy as forza-explorer. |

## 9. Repository layout and conventions

```
xbox-emu/
  plans/                 this plan, research notes, progress/decision logs
  crates/
    x86/                 decoder, interpreter, JIT translator (WASM encoder), tests
    xbox/                machine, bus, PCI, PIC/PIT, IDE, OHCI+XID+hub, SMBus/EEPROM, ACPI, serial
    nv2a/                pfifo, pgraph, pbus..pvideo, texture/swizzle, GLSL generators
    apu/                 vp, gp_ep, DSP interpreter, ACI
    xbe/                 XBE/XDVDFS/FATX/qcow2 helpers for tools and tests
  web/
    src/                 shell UI, settings, storage, input
    workers/             machine, renderer, compile
    worklets/            audio
    gpu/                 WebGPU backend (renderer, draw, surface, texture, display)
  tools/                 xbe-info, trace/diff tools, compat runner
    xemu-patch/          pinned xemu renderer-command-stream dump patch
  test/                  vectors, `nxdk.md` (demo list + pass criteria), golden traces (no game data committed)
```

Conventions: GPL-2.0 `LICENSE` + `NOTICE`; plans and progress in `plans/`; normal prose;
nothing derived from game data or ROMs in the repository; WebGPU/WASM features detected at
runtime, never assumed.

## 10. Sizing and critical path

Rough new-code estimate (deliberately directional — re-estimate at the end of Phase 0
from spike results and the hardware inventory; these are likely low for the CPU JIT,
NV2A core and APU relative to the ~50k lines of C being ported): Rust ≈ 30k lines (x86
incl. JIT 12k, machine 8k, NV2A core 8k, APU 2–3k), TypeScript ≈ 12k (WebGPU backend 7k,
UI 3k, storage/input/audio 2k). The critical path is **CPU JIT performance** (Phase 3
gate) and the **WebGPU backend** (Phase 2); the device ports are voluminous but
mechanical. Phases are sized by their exit criteria rather than dates; Phase 1–2 is the
long pole before anything is playable.

## 11. Decisions (all review questions resolved)

**Resolved in rev 3:**

1. **ROMs:** already present in `Xbox-Emulator-Files/`; validate with xemu and use them.
2. **HDD/dashboard:** use the supplied `xbox_hdd.qcow2` (xemu's open-source dashboard)
   as the dashboard test image. A Microsoft dashboard dump is optional and not required
   for v1; if supplied later it can replace the open-source dashboard for Phase 4 checks.
3. **Shader bridge:** spike glslang + naga first, direct WGSL port as fallback.
4. **Diagnostics:** baseline diagnostics in Phase 1; full inspector in Phase 5.
5. **Deployment:** COOP/COEP-ready dev and static hosting from Phase 0.
6. **Naming:** keep `xbox-emu`.
7. **Performance framing:** correct-but-slower is accepted at Phase 3 exit with a logged
   measured fraction and optimization plan; full speed (≥30 fps on the reference machine)
   remains the v1 target, is re-checked at later gates, and Phase 5 exits on target
   performance or a recorded decision accepting the shortfall.
8. **Save states:** deferred to post-v1 (v1.1); not a v1 gate. §4.9 design constraints
   apply from Phase 1 so the feature remains cheap to add.
9. **Compatibility corpus:** Forza Motorsport xiso + the named nxdk demos and `nxdk_pgraph_tests` suites in
   `test/nxdk.md`; additional retail XISOs can be added whenever available and are not
   required for any phase gate.

No open questions remain in this plan.

## Appendix A — Host interface sketch

```
Imports (machine → host):
  disc_read(lba, count, req_id) · hdd_read/write(chunk, req_id)
  gpu_submit / flip · audio_push · time_now_ns · rumble(port, l, r)
  eeprom_save · log · request_shutdown

Exports (host → machine):
  reset(boot_media) · load_rom(kind, ptr, len) · run_slice(budget_ns) -> state
  io_complete(req_id, status) · set_input(state) · gpu_present_done(frame)

Compile-worker protocol:
  compile_x86(page_id, bytes, options) -> WebAssembly.Module   (posted to machine worker;
    machine worker instantiates against shared memory and inserts exports into its own Table)
  compile_shader(glsl) -> WGSL (cached)

Scheduling contract:
  machine worker JS calls run_slice for ~1 ms; between slices it drains host events,
    dispatches I/O completions as IRQ on the next slice, and yields via
    MessageChannel/scheduler.postTask. Atomics.wait is used only for GPU readbacks, and
    the renderer must fill readbacks without waiting on the machine worker.

Rings:
  GPU commands (machine → renderer), readbacks (renderer → machine, completion via
  Atomics.notify), PCM (machine → worklet), input snapshot (main → machine),
  renderer present/flip completion (renderer → machine), quiesce/ack (shell ↔ workers).
```

## Appendix B — Guest-memory layout sketch

```
0x0000_0000 … 0x03FF_FFFF  guest RAM (64 MB)            — linear offset 0 in WASM memory
0x8000_0000 …              kernel virtual space (mapped by guest page tables)
0xFD00_0000 …              NV2A MMIO                   — page-attr = MMIO → slow path
0xFEC0_0000 ACI · 0xFEF0_0000 NIC · APU, OHCI          — guest-programmed PCI BARs
0xFF00_0000 …              flash (BIOS, mirrored); MCPX overlay at the top of 4 GiB
port I/O                   PIC 0x20/0xA0, PIT 0x40, RTC 0x70, IDE 0x1F0/0x170, serial, PCI 0xCF8
guest-assigned I/O         SMBus 0xC000, ACPI 0x8000, NIC 0xE000, IDE bus master 0xFF60
```

WASM memory also holds the page-attribute table, software-TLB entries (guest linear
page → physical/host offset + permissions), per-physical-page code version counters,
rings and state blocks. BARs and IRQ routing are programmed by the guest, so implement the
mechanisms; observed values and reset state are in `plans/research/hardware-inventory.md`,
which also lists where xemu differs from real hardware (§13 #11).

## Appendix C — Phase 0 research deliverables (written, with acceptance criteria)

These are required artifacts, not optional reading; Phase 1 does not start until items 1–5
are merged in `plans/research/`.

| # | Deliverable | Must contain |
|---|---|---|
| 1 | `hardware-inventory.md` | Full xemu hardware inventory: devices, MMIO bases, IRQ map, DMA, memory map, CPU reset/real-mode entry and boot flow (1BL, 2BL, kernel steps), SMC/EEPROM handshake, kernel error codes, serial paths |
| 2 | `nv2a-webgpu-matrix.md` | Every NV2A feature × WebGPU support × xemu source location × strategy/fallback (point sprites, clip planes, thick lines, logic ops, separate stencil refs, dest-color inputs, depth formats, MSAA, YUV/palette, etc.); how xemu's Vulkan path handles point sprites and clip planes (`pgraph/glsl/geom.c`, `pgraph/vk/draw.c`) |
| 3 | `browser-apis.md` | Measured/verified 2026 details: WebGPU limits and headless-Chrome flags, `writeBuffer` from shared views, OPFS quotas/persistence and qcow2 import performance, File System Access, AudioWorklet latency, Gamepad haptics |
| 4 | `cpu-wasm.md` | State of the art (CheerpX, v86, QEMU-TCI) plus local Spike A/B numbers, slice/yield overhead, module compile latency on this M1 Pro |
| 5 | `storage.md` | XDVDFS/raw XGD layouts and layer breaks, ATAPI/ATA command sets kernel issues, FATX partition/cluster sizes, XMU format (4096-byte sectors, unpartitioned), qcow2 import, EEPROM layout, AV-pack detection, save-image header |
| 6 | (dropped) | Kernel-HLE landscape — not needed for the architecture; the real kernel's boot expectations are covered by item 1 |
