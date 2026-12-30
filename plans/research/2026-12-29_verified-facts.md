# Verified facts for the Xbox-emulator plan (2026-12-29)

Everything here was checked against primary sources today: the user's own disc, a fresh
xemu checkout, and web sources. Confidence: ✅ verified, ⚠ inferred, ❓ still open.
The six broader research notes (NV2A→WebGPU matrix, browser APIs, CPU JIT state of the
art, disc/storage, kernel HLE, full hardware inventory) did **not** get written — the
research subagents hit a provider usage limit. They are re-listed as Phase 0 tasks in the
plan's Appendix C.

## 1. The test disc (plain XISO, 3,572,629,504 bytes, 1,234 files)

| Fact | Value | Source |
|---|---|---|
| Volume descriptor | `MICROSOFT*XBOX*MEDIA` at sector 32, partition at file offset 0 | `forza-explorer/extractor/fm1/xdvdfs.py` run today |
| Root entries | `default.xbe`, `Forza.xbe`, `update.xbe`, `dashupdate.xbe`, `XBLA/`, `Images/`, `media/`, `cdxmedia/` | same |
| `default.xbe` | **"CDX"** bonus-content launcher, title id `584C8014`, 1,388,544 B, XDK **5849** (XAPILIB 1.0.5849), built from `d:\xboxfre-dec03\private\ui\dl\epix\obj\i386\CDX.exe`, 42 sections, 122 kernel thunks, init flags `0x14` | parsed today |
| `Forza.xbe` | **Forza Motorsport**, title id `4D53006E`, 6,008,832 B, base `0x10000`, image `0x620480`, entry `0x2693D1`, 39 sections, 5,857,720 B flagged executable, built from `c:\sd\Racing\Forza\Dev\src\xbox\Game\Rtx\ForzaRTX.exe`, XAPILIB 1.0.5849, **159 distinct kernel ordinals (1..360)**, TLS present, init flags `0x80000004` | parsed today |
| `XBLA/Default.xbe` | **Xbox Live Arcade**, `4D5300C8`, 55 MB (23 MB Arial Unicode + WMV videos), 69 sections, 149 kernel ordinals | parsed today |
| Forza certificate | media flags `0x202`, region `0x7` (all regions), version 0.70 | parsed today |
| Forza libs | XAPILIB, D3D8, D3DX8, XGRAP(H), DSOUND, XACTENG, WMADEC, XONLINE, XNET, XPP, DOLBY, Bink (several Bink* sections) | section names |

**XBE header (verified against Forza/default/XBLA; cross-checked with
`Cxbx-Reloaded/src/common/xbe/Xbe.h` lines 96–146):** the header is `0x178` bytes
(Forza reports `0x184` in *Size of Image Header*, i.e. a few extra bytes). Field order after
the 256-byte signature (0x04): BaseAddr 0x104, SizeOfHeaders 0x108, SizeOfImage 0x10C,
SizeOfImageHeader 0x110, TimeDate 0x114, CertAddr 0x118, CountSections 0x11C,
SectionHeadersAddr 0x120, **InitFlags 0x124 (plain)**, **EntryPoint 0x128 (XOR 0xA8FC57AB)**,
TLS 0x12C, PE stack/heap commit+reserve 0x130–0x138, PE base 0x13C, PE size 0x140,
PE checksum 0x144, PE time 0x148, Debug path/filename/unicode-filename pointers 0x14C–0x154,
**KernelImageThunkAddr 0x158 (XOR 0x5B6D40B6)**, NonKernelImportDir 0x15C, CountLibs 0x160,
LibVersionsAddr 0x164, KernelLibVersion 0x168, XAPILibVersion 0x16C, LogoBitmap 0x170/0x174.
Kernel thunk table = u32 ordinals with **bit 31 set**, 0-terminated; certificate: size,
timedate, title id, title wchar[40] at 0x0C, 16 alternate title ids (fixed array) at 0x5C,
AllowedMedia 0x9C, GameRegion 0xA0, Ratings 0xA4, DiscNumber 0xA8, Version 0xAC.
Section header (56 B): flags, VA, VSize, RawAddr, RawSize, name ptr, refcount, head/tail
page refs, 20-byte digest; flag bits 1=W 2=Preload 4=X 8=File 0x10=HeadRO 0x20=TailRO.

## 2. xemu (read-only checkout, commit `aebf218`, 2026-12-28)

* **License** GPL-2.0 (QEMU fork; full QEMU tree in-repo; top-level `os-wasm.c` exists —
  QEMU can be built for WASM with the TCG *interpreter*, too slow for games).
* **CPU model** `pentium3` (`hw/xbox/xbox.c:457`); 8259 PIC + 8254 PIT at 0x40
  (`xbox.c:272,285`); flash at `0xFF000000` (`xbox.c:66`); `bios_size = 256*1024` unless the
  supplied BIOS file is larger (`xbox.c:74-80`); **MCPX boot ROM must be exactly 512 bytes**
  and is mapped at the top of the flash (`xbox.c:143-162`). The user supplies both.
* **Size:** ~49,600 lines of Xbox-specific C. Largest files: `nv2a/pgraph/pgraph.c` 3,273,
  `pgraph/vk/draw.c` 2,197, `pgraph/glsl/psh.c` 1,849, `mcpx/apu/vp/vp.c` 1,881,
  `pgraph/vk/surface.c` 1,776, `pgraph/gl/surface.c` 1,513, `nv2a_regs.h` 1,538,
  `pgraph/vk/texture.c` 1,587, `mcpx/nvnet/nvnet.c` 1,093, `pgraph/vk/display.c` 1,095,
  `pgraph/gl/texture.c` 833, `pgraph/glsl/vsh-prog.c` 810, `pgraph/glsl/vsh-ff.c` 692,
  `pgraph/glsl/vsh.c` 616, `pgraph/glsl/geom.c` 469, `pgraph/glsl/` total ≈ 4,400 lines of
  GLSL generators shared by the GL and Vulkan backends (Vulkan translates GLSL→SPIR-V with
  glslang at runtime; `pgraph/vk/glsl.c`). Shader cache writeback exists (`vk/renderer.c`).
* **Devices present in tree:** NV2A (`hw/xbox/nv2a/*`), MCPX APU (`mcpx/apu`: `vp.c`,
  `dsp/interp/dsp_cpu.c` 1,359-line DSP microcode interpreter, `dsp/dsp_jit.c`, `gp_ep.c`,
  `dsp_dma.c`, AC97 codec interface `mcpx/aci.c`), nForce NIC `mcpx/nvnet`, OHCI USB + XID
  (`xid.c`, `xid-gamepad.c`), IDE (QEMU `hw/ide`), SMBus stack (`amd_smbus.c`,
  `smbus_xbox_smc.c`, `smbus_adm1032.c` temperature sensor, `smbus_cx25871.c` composite
  encoder, `smbus_fs454.c` HDTV encoder, `smbus_xcalibur.c` clock chip,
  `smbus_storage.c`), `lpc47m157.c` Super-I/O (serial ports), `acpi_xbox.c`, `xbox_pci.c`,
  `eeprom_generation.c` (default EEPROM), `xblc.c`. Chihiro (arcade) variant ignored.
* **Quirks:** only 2 matches for "quirk" in `hw/xbox` — xemu has no sizeable per-title
  workaround table; compatibility comes from faithful hardware behaviour.
* **Config keys** (`config_spec.yml`): peripherals/bindings, vibration, gamepad mappings,
  renderer (backend, quality, filtering, window), audio (`vp`, `use_dsp_jit`, `hrtf`,
  volume), network (backend pcap/udp/nat), xbox (`mem_limit`, `avpack`, `files`,
  `hard_fpu`, `cache_shaders`).
* **WebGPU gap seen in source:** the Vulkan backend sets a **dynamic line width**
  (`vk/draw.c:1400,1482`); WebGPU has no line-width control → lines must be emulated
  (quad expansion) or drawn 1 px.

## 3. Browser platform (late 2026)

| Capability | Status | Source |
|---|---|---|
| WebGPU | Chrome/Edge 113+, Safari 26 (macOS Tahoe 26), Firefox 141 (Win) / 145–147 (Apple-silicon macOS); Baseline 2026 "Newly available"; ≈89 % of users (Can I use, Oct 2026) | caniwebview / GPU for the Web status page; utsubo.com & wizuslabs 2026 posts |
| WASM threads/atomics, bulk memory, SIMD | Baseline | general 2026 platform status |
| WASM tail calls, memory64, multi-memory | Stable (Wasm 3.0) | alldevtoolshub 2026 post |
| WASM relaxed SIMD | Chrome/Firefox native; Safari phased | same |
| JSPI | Chrome 137 (May 2025), Firefox 153 (Jul 2026), Safari 27 (Sep 2026); Baseline Sep 2026 | MDN BCD via timetostable / openreplay |
| SharedArrayBuffer | requires cross-origin isolation (COOP/COEP) | CheerpX docs pattern |
| x86→WASM JIT performance | CheerpX: two-tier interpreter + JIT-to-WASM; "as low as 2×/3× slowdown" for well-behaved binaries; independent benchmark: shell tools 3.6–8.9× slower than native | labs.leaningtech.com cx-1.0 post; practicaldev benchmark article |
| Precedent for big disc images | CheerpX streams disk images over HTTP ranges and caches in IndexedDB | cheerpx.io |

## 4. Local environment

Apple M1 Pro (8 cores), 16 GB RAM, macOS 26.6.2, 78 GB free. Node 26.15.1, Rust 1.90 (no
wasm32 target installed yet), emcc present, Chrome/Safari/Firefox installed,
QEMU 8.2.1 (Homebrew), xemu 0.8.141 available as a Homebrew **cask** (not installed; user
approved installing it and Unicorn). The user also has `~/code/wasm-c` ("c2wasm", a
self-hosting C→WASM compiler) — relevant WASM expertise in-house.

## 5. Still open (Phase 0 research)

Exact IRQ map; what the real kernel does at boot (IDE identify strings, USB enumeration,
EEPROM checksum, boot-animation ownership); XDVDFS mount details for a plain XISO vs raw
XGD (layer break); FATX partition sizes/cluster sizes and how xemu creates a default HDD
image; EEPROM field layout; AV-pack detection; the NV2A→WebGPU feature matrix (point
sprites, user clip planes, logic ops, separate stencil refs, dest-color combiner inputs,
depth formats, MSAA, YUV/palette formats); how xemu's Vulkan path handles point sprites
and clip planes (`pgraph/glsl/geom.c`, `pgraph/vk/draw.c`); glslang→naga feasibility;
per-instruction JIT performance numbers on this machine; exact ROM file requirements
(512-byte boot ROM + a 256 KB–1 MB BIOS image, per `hw/xbox/xbox.c`).

## 6. Corrections from Phase 0 research (added 2026-12-30; these override the text above)

- §2: any non-empty BIOS file whose size is a multiple of 64 KiB sets `bios_size` (also below
  256 KiB); other sizes fall back to reading 256 KiB. No range is enforced. The supplied 1 MiB
  file is four identical 256 KiB copies.
- §2: the MCPX mapping is a writable, BIOS-sized RAM overlay at the top of 4 GiB with the 512
  bytes at its end, removed by LPC config 0x80 bit 1.
- §2: the Vulkan dynamic line width is the surface upscale factor, so 1 px lines are parity.
- §3: the 3.6-8.9x figure is not independent; TabBench is maintained by CheerpX's vendor and
  shows 32-58x on Node.js workloads.

Sources: `hardware-inventory.md` §13, `nv2a-webgpu-matrix.md` §1, `cpu-wasm.md` §2.1.
