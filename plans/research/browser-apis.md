# Browser APIs for xbox-emu (Appendix C item 3)

Date: 2026-12-29. Machine: M1 Pro, 16 GB, macOS 26.6.2, Chrome 159.0.8154.113.

Tags: **[M]** measured here, **[D]** documented (URL), **[I]** inferred, **[?]** open.

Raw data: `spikes/d/results/`, `spikes/research-browser/results/`. Probe code:
`spikes/research-browser/` (synthetic data only). Timings were taken while other Phase 0
work shared the machine (load average about 3 to 20 for the figures quoted), so treat
them as provisional.

> **Official gate result (lead, idle machine, commit `b572c0b`): Spike D readback FAILS.**
> Primary config (headless, `--use-angle=metal`) paced p95 7.50 ms, repeat 6.10 ms, against
> <= 4 ms. Headed Chrome measured 2.91 and 2.42 ms. Upload passes (682 MB/s). The readback
> figures in section 4 are the agent's earlier run and did not reproduce. See
> `plans/decisions.md` G-D.

## 1. Headless Chrome and the WebGPU adapter

- [M] Headless Chrome on macOS gets a hardware adapter with **no flags**:
  `vendor=apple`, `architecture=metal-3`, `isFallbackAdapter=false`. `device` and
  `description` are empty strings.
- [M] `--enable-unsafe-webgpu` adds only `chromium-experimental-*` features; limits are
  unchanged. `--use-angle=metal` and `--ignore-gpu-blocklist` made no further difference.
  The plan §7 flags (`--enable-unsafe-webgpu --use-angle=metal`) are harmless and the gate
  run uses them.
- [D] Linux headless needs much more (`--headless=new --use-angle=vulkan
  --enable-features=Vulkan --disable-vulkan-surface --enable-unsafe-webgpu`), or it can
  fall back to SwiftShader: https://developer.chrome.com/blog/supercharge-web-ai-testing
  CI must assert `isFallbackAdapter === false`.

## 2. WebGPU features and limits

[M] Features include `texture-compression-bc`, `depth-clip-control`,
`depth32float-stencil8`, `clip-distances`, `dual-source-blending`, `float32-blendable`,
`float32-filterable`, `primitive-index`, `bgra8unorm-storage`,
`rg11b10ufloat-renderable`, `texture-formats-tier1`/`tier2`, `timestamp-query`,
`shader-f16`, `subgroups`, `texture-component-swizzle`, `texture-compression-unaligned`,
and ETC2 and ASTC. Full list: `results/webgpu-capability-default.json`.

[M] Adapter limits (a device gets the lower spec defaults unless `requiredLimits` asks):

| limit | adapter | limit | adapter |
|---|---|---|---|
| maxTextureDimension2D / 3D | 16384 / 2048 | maxBindGroups | 4 |
| maxBufferSize | 4294967292 | maxSampledTexturesPerShaderStage | 48 |
| maxStorageBufferBindingSize | 4294967292 | maxSamplersPerShaderStage | 16 |
| maxUniformBufferBindingSize | 65536 | maxStorageBuffersPerShaderStage | 10 |
| minUniformBufferOffsetAlignment | 256 | maxVertexBuffers / Attributes | 8 / 30 |
| maxColorAttachmentBytesPerSample | 128 | maxInterStageShaderVariables | 28 |
| maxComputeInvocationsPerWorkgroup | 1024 | maxVertexBufferArrayStride | 2048 |

[D] Spec defaults: https://gpuweb.github.io/gpuweb/#limits . [I] The renderer should
request what it needs explicitly (vertex attributes and inter-stage variables above all)
and fail clearly when an adapter cannot provide it.

[M] bc1 to bc5 and bc7 textures are sampleable and filterable, not renderable.
`depth32float-stencil8` works as a depth target when the feature is requested. The format
probe cannot judge integer formats or `stencil8` (see the probe README).

## 3. Uploads from shared memory

- [D] Chrome declares `writeBuffer` and `writeTexture` data as `[AllowShared]`:
  https://chromium.googlesource.com/chromium/src/+/main/third_party/blink/renderer/modules/webgpu/gpu_queue.idl
- [M] Both accept views of a shared `WebAssembly.Memory`, with correct contents
  (word-for-word for buffers, every texel for bc1/2/3). No intermediate `ArrayBuffer` copy
  is needed in JS. [I] Chrome still copies into its own transfer memory.
- [M] Throughput, 16 MiB batches timed to `onSubmittedWorkDone`, headless with the §7
  flags (`spikes/d/results/headless-metal.json`): `writeBuffer` p50 2.1 to 5.2 GB/s across
  4 KiB to 16 MiB chunks; `writeTexture` bc1/2/3 p50 0.66 to 2.1 GB/s. Slowest p95 case
  594 MB/s (bc1, 64² to 256² textures, where per-call overhead dominates). Shared and
  non-shared sources perform the same within noise.
- [D] `writeBuffer` offsets and sizes must be multiples of 4; `bytesPerRow` must be a
  multiple of 256 for texture-to-buffer copies but not for `writeTexture`:
  https://gpuweb.github.io/gpuweb/

Other host APIs and views of shared memory [M]:

| accepts shared views | rejects them (`TypeError`) |
|---|---|
| `writeBuffer`, `writeTexture` | `Blob`, `TextDecoder.decode` |
| OPFS `SyncAccessHandle.read` and `write` | `ImageData`, `AudioBuffer.copyToChannel` |
| `WebAssembly.compile`, `structuredClone` | `crypto.getRandomValues`, `crypto.subtle.digest` |

[I] Disk DMA can go straight between OPFS and guest RAM. Log strings, hashing and
screenshots need a copy out first.

## 4. Synchronous readback

- [M] Protocol: machine worker blocks in `Atomics.wait`; renderer uses only
  `Atomics.waitAsync`, submits, `mapAsync`, copies into shared memory, notifies. 640x480
  with a freshly drawn frame, headless: p50 0.50 ms, p95 1.42 ms back-to-back; p50 0.97,
  p95 2.16, p99 5.69, max 6.06 ms paced at 16 ms. Wake and notify cost about 0.1 ms; the
  rest is submit to map-resolved.
- [M] **Load sensitive.** With a load average of 40 to 75 the same harness gave p95 8 to
  11 ms and max up to 43 ms (`spikes/d/results/summary-loaded-host.txt`). [I] A busy
  emulator (machine and compile workers) is itself load, so the 4 ms budget needs
  rechecking in Phase 2 with real CPU load and real frames.
- [M] `GPUBuffer.mapSync()` exists behind
  `--enable-features=WebGPUMapSyncOnWorkers`; it was not measurably better than
  `mapAsync` here. [D] Experimental, workers only:
  https://developer.chrome.com/blog/new-in-webgpu-145
- [M] Submitting empty command buffers every macrotask while waiting made latency far
  worse. Do not do that.

## 5. OPFS: quota, persistence, throughput

Quota and persistence:

- [D] Chrome allows an origin up to 60% of total disk; eviction is per origin, LRU, and
  skips persistent origins; `persist()` is granted or denied silently by heuristics:
  https://developer.mozilla.org/en-US/docs/Web/API/Storage_API/Storage_quotas_and_eviction_criteria
  and https://web.dev/articles/persistent-storage
- [D] Since Chrome 133 `estimate().quota` reports usage + 10 GiB for ordinary sites;
  enforcement is unchanged:
  https://groups.google.com/a/chromium.org/g/blink-dev/c/7q0YGQNVkjs
- [M] Fresh profile: quota 10737420138 = usage + 10 GiB, so `estimate()` cannot tell
  how much space is really available. `persist()` returned `false` headless and headed.
  A 64 MiB file survived a browser restart with the same profile.
- [I] The app must handle `persist()` being refused and `QuotaExceededError` on write,
  and offer export of saves.

Sync access handles (dedicated workers only, exclusive lock) [D]
https://developer.mozilla.org/en-US/docs/Web/API/FileSystemSyncAccessHandle

[M] 1 GiB synthetic data, chunk index in memory, chunks appended on first write (8 GiB
virtual), headless / headed:

| | 64 KiB chunks | 1 MiB chunks |
|---|---|---|
| sequential allocate-write | 4.0 / 3.4 GB/s | 6.2 / 6.1 GB/s |
| random 4 KiB read, write p99 | ≤ 0.015 ms | ≤ 0.02 ms |
| flush p50 / p99 | 1.7 / 2.7 ms | 1.8 / 3.5 ms |

Sequential reads were 14 to 18 GB/s on a quiet run and are page-cache hits, not disk
speed. An earlier run at load average 40 to 80 showed 2 to 10 times lower throughput and
p99 flush up to 10 ms.

[M] One file per 1 MiB chunk: create + write p50 0.65 ms, open + read + close p50 0.46 ms
(p95 up to 35 ms and 24 ms on a loaded host). A single chunked file avoids that cost.

[M] `truncate(8 GiB)` takes under 1 ms and holes read as zero, but **usage is charged
the full 8 GiB**. So do not represent the HDD as a truncated 8 GiB file; append chunks and
keep a map. [?] Whether OPFS holes are physically sparse on disk was not checked.

### qcow2 import

[M] Synthetic qcow2 v3, 64 KiB clusters, 1 GiB allocated of 8 GiB virtual, imported to
1 MiB chunks, source already in OPFS. The reader was checked against `qemu-img check` and
`qemu-img convert` (`scripts/validate-qcow2.mjs`).

| layout | via sync handle | via `File.slice` (4 MiB read-ahead) | 1 MiB chunks used |
|---|---|---|---|
| 16 contiguous runs | 1.6 to 1.9 GB/s (0.6 s) | 1.1 GB/s (1.0 s) | 1024 |
| every 8th cluster (worst case) | 0.28 GB/s (3.8 s) | 0.25 GB/s (4.3 s) | 8192 (8 GiB store) |

[M] The supplied `xbox_hdd.qcow2` (metadata only): 8 GiB virtual, 985 MiB file, 64 KiB
clusters, 15754 allocated clusters in 25 data extents, no compressed clusters. It would
occupy 989 MiB in 1 MiB chunks or 985 MiB in 64 KiB chunks. [I] A browser-side import
should take seconds, so offline `qemu-img` pre-conversion is unnecessary. The probe reader
handles no compression, encryption or backing files; a product importer must reject or
support those. The time to first copy the user's file from disk was not measured.

## 6. File System Access (disc images)

- [M] `showOpenFilePicker`, `showSaveFilePicker`, `showDirectoryPicker`,
  `queryPermission`, `requestPermission` and `getAsFileSystemHandle` are present, headless
  and headed. A file handle survives a round trip through IndexedDB (tested with an OPFS
  handle).
- [D] Picker calls need a secure context and a user gesture; handles are serializable;
  permission may need re-requesting in a later session:
  https://developer.chrome.com/docs/capabilities/web-apis/file-system-access
- [D] Chrome 122+ offers "Allow on every visit" when `requestPermission()` is called on a
  stored handle: https://developer.chrome.com/blog/persistent-permissions-for-the-file-system-access-api
- [?] The real pick, store, reload, re-grant flow needs a person at the machine and was
  not tested. Streaming throughput is Spike E.

## 7. Audio latency

[D] `baseLatency` is the graph's own latency, `outputLatency` the path to the device:
https://developer.mozilla.org/en-US/docs/Web/API/AudioContext/outputLatency

[M] 48 kHz context, default output device of this Mac, headless and headed identical:

| latencyHint | baseLatency | outputLatency |
|---|---|---|
| 0 | 2.67 ms | 8 ms |
| `interactive` | 5.33 ms | 16 ms |
| `balanced` | 10 ms | 24 ms |
| `playback` | 21.33 ms | 40 ms |

- [M] With `interactive`, the render quantum is 128 frames but callbacks arrive in pairs
  every 5.33 ms (256 frames). Largest single gap seen was about 47 ms in 5 s.
- [M] A shared-memory ring topped up by a worker on each callback: a 128-frame fill
  underruns constantly (700 to 900 of 1876 callbacks); 256 frames and above had 0
  underruns over 5 s on the quieter run, a few underruns at 256 and 512 under heavy load.
- [I] That producer is ideal. An emulator producing in 1 ms slices should target at least
  1024 to 2048 frames (21 to 43 ms) and count underruns.
- [?] Acoustic end-to-end latency, Bluetooth outputs and long-run drift are unmeasured.
- [D] `renderSizeHint` / `renderQuantumSize` allow other quantum sizes (Chrome 153+):
  https://developer.mozilla.org/en-US/docs/Web/API/BaseAudioContext/renderQuantumSize
  [M] `renderQuantumSize` reports 128 by default. Other hints were not tried.

## 8. Gamepad and haptics

- [M] `getGamepads`, `GamepadHapticActuator` (`playEffect`, `reset`) and
  `Gamepad.prototype.vibrationActuator` exist; `hapticActuators` does not. No pad was
  connected.
- [D] Effects `dual-rumble` (`strongMagnitude`, `weakMagnitude`, 0 to 1) and
  `trigger-rumble`; recommended duration cap 5 s; a new effect preempts the old one;
  a hidden page stops the actuator; `getGamepads` exposure depends on a user gesture:
  https://w3c.github.io/gamepad/
- [I] The Xbox motors map to `strongMagnitude` (left, low frequency) and `weakMagnitude`
  (right, high frequency). Re-issue the effect before it expires while the guest holds a
  non-zero value.
- **Cannot be measured without a physical pad:** whether a given controller actually
  rumbles, motor latency and strength, report rate, axis and trigger ranges, button
  mapping, multiple pads, hot-plug.

## 9. Decisions this suggests

1. Readback protocol: the gate failed (note at top); budget for 6-10 ms p99 in headless and
   retest under emulator load.
2. HDD and memory units: one OPFS file of appended chunks plus a persisted chunk map;
   1 MiB chunks are adequate for the supplied image, 64 KiB avoids worst-case waste.
3. Request persistence, expect refusal, handle quota errors, provide export.
4. Audio ring target of at least 1024 frames, adjustable.

## Open questions

- [?] Readback latency with realistic frames and a CPU-saturating emulator.
- [?] Other GPUs and Windows/Linux Chrome.
- [?] OPFS behaviour near the real quota, and physical sparseness.
- [?] Gamepad and File System Access flows with real hardware and a real user.
