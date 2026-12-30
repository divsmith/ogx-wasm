# Spike D — WebGPU in a worker: uploads and synchronous readback

Run: `./run.sh` (needs the root `node_modules` and Google Chrome). Raw samples go to
`results/<config>.json`, the printed summary to `results/summary.txt`. Exit code 0 only
if both gates pass in the primary config. `HEADED=0` skips the headed window;
`ONLY=<config>` runs one config.

## Configs

| config | headless | flags | role |
|---|---|---|---|
| `headless-metal` | yes | `--enable-unsafe-webgpu --use-angle=metal` | **gate** |
| `headless-default` | yes | none | cross-check |
| `headless-metal-mapsync` | yes | above + `--enable-features=WebGPUMapSyncOnWorkers` | informational (experimental API) |
| `headed-metal` | no | as `headless-metal` | cross-check |

The run records the adapter and fails the content check on a fallback (software) adapter.

## Method

- Source data lives in a shared `WebAssembly.Memory`, standing in for guest RAM.
- **Upload:** 16 MiB per batch in `writeBuffer` chunks of 4 KiB to 16 MiB, or
  `writeTexture` of bc1/bc2/bc3 at 64², 256², 1024², timed until `onSubmittedWorkDone`
  after a submit that reads the destination. Also one write + fence latency. Buffer
  contents are compared word for word; BC textures are sampled with `textureLoad` and
  every texel compared with the expected decode (±1).
- **Readback:** the machine worker stores a request in shared memory, notifies, and
  blocks in `Atomics.wait`. The renderer (only ever `Atomics.waitAsync`) draws a clear +
  triangle at 640x480, copies it to a `MAP_READ` buffer, maps it, copies 1,228,800 bytes
  into shared memory and notifies. Every pixel of every frame is checked, the colours
  encode the frame number, and a negative control confirms a stale frame is rejected.

## Gate interpretation

- Upload: the slowest shared-source case, at its p95 batch time, is >= 300 MB/s
  (10^6 bytes). Stricter reading also printed: the single worst batch.
- Readback: p95 <= 4 ms for render+readback, both back-to-back and paced at 16 ms.
  Stricter readings printed: p99 and max. "Copy-only" (frame already drawn) is reported
  but does not satisfy the gate on its own.

## Limits

- The frame is trivial; a real frame adds its own GPU time on top.
- Readback latency is sensitive to other load on the CPU and GPU. Check the load average
  printed at the top of `summary.txt` before quoting numbers.
- One machine (M1 Pro), one browser.
- The submit-every-macrotask mitigation tried during development made latency much
  worse (p50 14 ms, p95 52 ms, on a loaded host) and was removed; the 0.5 ms tick
  variant that replaced it is in the informational series.
