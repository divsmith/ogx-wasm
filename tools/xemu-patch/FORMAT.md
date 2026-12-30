# NV2A renderer command-stream dump, version 1

Produced by `0001-nv2a-renderer-command-stream-dump.patch`; parsed by `read_dump.py`.
The files contain game-derived data: keep them under `artifacts/`, never commit them.

## Enabling

| Variable | Default | Meaning |
|---|---|---|
| `XEMU_NV2A_DUMP` | unset (off) | Output directory; writes `nv2a_dump.bin` (overwritten). |
| `XEMU_NV2A_DUMP_START` | 0 | Frames (flip stalls) to skip before recording. |
| `XEMU_NV2A_DUMP_FRAMES` | 3 | Frames to record, then the file is closed. |
| `XEMU_NV2A_DUMP_MAX_MB` | 512 | Stop after the file exceeds this size. |

With the variable unset the renderer vtable is not wrapped.

## Layout

Little-endian. `"NV2ADUMP"`, `u32 version`, then records `u32 type, u32 length, payload`.
State and memory records **precede** the `OP` record that consumes them.

| Type | Name | Payload |
|---|---|---|
| 1 | INFO | text `key=value` lines: renderer, start_frame, frames |
| 2 | OP | `u32 op, u32 seq, u32 frame, u32 param` |
| 3 | REGS | `{u32 reg, u32 value}[]`: PGRAPH registers changed since the previous REGS (initial shadow is all zero) |
| 4 | STATE | `u32 id`, data; emitted only when it differs from the last one with that id |
| 5 | MEM | packed `u32 kind, u64 vram_addr, u32 len, u64 fnv1a64, u8 has_data`, then `len` bytes if `has_data`; otherwise identical bytes (same address, length, hash) were stored earlier |
| 6 | END | text reason: `frame limit`, `size limit`, `process exit` (absent after a crash/kill) |

OP ids (`PGRAPHRenderer.ops` members) and `param`: 1 clear_report_value; 2 clear_surface
(method parameter); 3 draw_begin (primitive); 4 draw_end (primitive); 5 flip_stall;
6 flush_draw (primitive); 7 get_report (parameter); 8 image_blit; 9 surface_update
(bit0 upload, bit1 color_write, bit2 zeta_write); 10 flush_pending_reports.

STATE ids: 1 vertex program `u32[136][4]`; 2 vertex constants `u32[192][4]`; 3 ltctxa;
4 ltctxb; 5 ltc1; 6 pipeline: `u32` primitive_mode, surface_type, z_format, color_format,
zeta_format, log_width, log_height, clip_x, clip_y, clip_width, clip_height,
anti_aliasing, color_pitch, color_offset, zeta_pitch, zeta_offset, dma_color, dma_zeta,
dma_a, dma_b, dma_vertex_a, dma_vertex_b; 7 vertex attributes, 16 x {`u32` dma_select,
offset, format, size, count, stride, inline_array_offset; `f32[4]` inline_value};
8 inline array `u32[]`; 9 inline elements `u32[]`; 10 inline buffer: `u32 slot`,
`f32[n][4]`, one record per populated slot, emitted every draw; 11 draw arrays
`{s32 start, s32 count}[]`; 12 blit: `u32` operation, in_x, in_y, out_x, out_y, width,
height, color_format, source_pitch, dest_pitch, source_offset, dest_offset,
dma_image_source, dma_image_dest. Array sizes are those of xemu at the pinned commit.

MEM kinds: 1 vertex, 2 texture, 3 palette, 4 color surface, 5 zeta surface, 6 blit
source, 7 blit destination.

## What "guest bytes read" means here (limits)

* Ranges are computed by the wrapper from PGRAPH state, mirroring the renderer; they are
  not traced from the backend's actual loads. They can be larger than what is read
  (whole surfaces; vertex span min..max element).
* Bytes are guest VRAM **at the time of the command**. Where a render target has not
  been written back to VRAM, a texture or surface range holds stale bytes; replay must
  take those from the earlier draws, matching by address.
* Vertex ranges are recorded for enabled attributes of indexed and array draws only.
  Inline array/buffer draws carry their data in STATE records.
* Only guest-initiated ops are recorded. `process_pending`, savevm, shutdown, scale and
  display hooks are passed through, so scan-out (PCRTC) reads are not captured.
* RAMHT/RAMFC/pushbuffer contents are not included; this is the stream below PGRAPH.
