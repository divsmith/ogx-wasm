# NV2A × WebGPU feature matrix (plan Appendix C, item 2)

Date: 2026-12-29. xemu pinned at `aebf218`.

**Conventions**

- xemu paths are relative to `xemu/hw/xbox/nv2a/pgraph/` unless they start with `../` (then relative to `pgraph/`'s parent). `file:line` is at `aebf218`.
- **[V]** verified by reading the source or the spec text. **[I]** inferred or proposed design, not yet built or tested.
- WebGPU spec: <https://www.w3.org/TR/webgpu/> (CR Draft dated 16 November 2026, fetched today). WGSL: <https://www.w3.org/TR/WGSL/> (fetched today). `GPU#x` and `WGSL#x` below mean anchor `#x` in those documents.
- Severity: **Blocker** = cannot render typical titles without solving it; **High** = visible errors or large work; **Med** = some titles or effects; **Low** = rare or cosmetic; **None** = direct mapping.
- "Parity" means matching xemu, which is the plan's stated fidelity target. Where xemu itself is incomplete, that is noted.
- Which of these features Forza actually uses is **not known** (nothing has been traced). Severity is a general judgement.

## 1. Corrections to the plan and the facts file

| # | Plan / facts claim | What the source and spec say | Conf. |
|---|---|---|---|
| C1 | "point size / point sprites (no `gl_PointSize` → instanced-quad expansion)" (§4.3) | Correct about WebGPU. But xemu does **not** handle points in `geom.c`: it returns no geometry shader for `PRIM_TYPE_POINTS` (`glsl/geom.c:90-91,131`). The Vulkan path uses a native point list (`vk/draw.c:59-60`), `gl_PointSize` from the vertex shader (`glsl/vsh.c:437`) and `gl_PointCoord` in the pixel shader (`glsl/psh.c:1127-1131`). There is no expansion code to port; ours is new. | V |
| C2 | "user clip planes (fragment discard with vertex-computed distances)" | xemu has **no** vertex-distance clip planes. There is no `gl_ClipDistance` anywhere in `pgraph/`; `shaderClipDistance` is required at `vk/instance.c:600` but unused. NV2A user clipping is the texture-stage mode `PS_TEXTUREMODES_CLIPPLANE`: the pixel shader discards on the sign of the four texture-coordinate components (`glsl/psh.c:1217-1227`). It ports to WGSL `discard` directly. `geom.c` and `vk/draw.c` contain no clip-plane logic. | V |
| C3 | "thick lines (xemu's Vulkan backend sets a dynamic line width…)" (§4.3; facts §2) | The dynamic width is **the surface upscale factor**, not a guest register (`vk/draw.c:1481-1485`); `wideLines` is optional (`vk/instance.c:602`). `nv2a_regs.h` defines no line-width method. At 1× scale xemu draws 1 px lines, which WebGPU does natively. There is no parity gap at 1×. | V |
| C4 | "separate front/back stencil reference values" | NV2A state holds one stencil func/ref/mask/op set and xemu copies front to back (`vk/draw.c:834-865`, esp. `:864`). WebGPU's single `setStencilReference` is sufficient. Not a gap. | V |
| C5 | "'dest color' register-combiner inputs (needs the framebuffer as a texture)" | No such input exists. The combiner registers are ZERO, C0, C1, FOG, V0, V1, T0–T3, R0, R1, V1R0_SUM, EF_PROD (`psh_regs.h`, `enum PS_REGISTER`; `glsl/psh.c:327-398`). Destination colour is used only by fixed blend factors (native) and logic ops. | V |
| C6 | "logic ops on float targets" | WebGPU has no logic op on **any** target format (no such member in GPU#blend-state). NV2A colour surfaces are all integer/unorm (`vk/constants.h:356-435`), so floats are not involved. | V |
| C7 | "MSAA layouts" | xemu renders NV2A anti-aliasing modes as **larger single-sampled surfaces** (2× width, or 2×2), with `VK_SAMPLE_COUNT_1_BIT` everywhere (`pgraph.h:377-397`, `vk/draw.c:815-819`). WebGPU MSAA is not needed for parity. | V |
| C8 | "textures straight from guest RAM as `bc1/bc2/bc3`" | xemu's Vulkan path **decompresses DXT to RGBA8 on the CPU** (`vk/texture.c:251,342`). Native BC is an optimisation that must be compared against that decoder, and it cannot express the border-texture cases. | V |
| C9 | The shader bridge covers "`vsh.c`, `vsh-ff.c`, `vsh-prog.c`, `psh.c`, `geom.c`" | **WebGPU has no geometry shader**, and xemu uses one for every non-point primitive, including plain filled triangles (`glsl/geom.c:83-110`). `geom.c` cannot be translated; its job must be redesigned (§3). This is the largest gap and the plan does not list it. | V |
| C10 | Plan gap list omits | Occlusion counts (§4 row V1), 16-bit render targets, clamp-to-border, sampler LOD bias, WGSL's NaN/Inf rules, fans/quads/loops, 8 vertex buffers. | V |

## 2. Highest-severity gaps (summary)

| Gap | Severity | Strategy [I] |
|---|---|---|
| No geometry shader (depth/W computation, flat shading, quads, fill modes) | Blocker | Hardware interpolation plus CPU index rewriting; vertex pulling where needed (§3) |
| Occlusion query gives only zero/non-zero | High | Separate atomic counting pass, or documented approximation |
| WGSL may assume no NaN/Inf; no `precise`; `fma` may be unfused | High | Bit-pattern tests in emitted WGSL; differential tests |
| `textureProj`, combined samplers, `isnan`/`isinf`, `gl_FragDepth`, `gl_PointCoord` in xemu GLSL | High | Depends on Spike C; rewrite in the emitters, or use a direct WGSL port |
| No clamp-to-border | Med–High | Shader emulation |
| No packed 16-bit render targets (R5G6B5, X1R5G5B5) | Med–High | Render in 8888, convert on download/upload |
| D24 depth cannot be copied; `depth32float` cannot be copied **into** | Med–High | Render/compute passes for upload and download |
| No logic ops | Med (rare use assumed) | Framebuffer copy plus shader |
| Quad expansion needed for points | Med | Instanced quads via vertex pulling |

## 3. The geometry-shader problem

### 3.1 What `geom.c` does (all [V])

| Job | Where |
|---|---|
| Turns QUADS / QUAD_STRIP (drawn as `lines_adjacency`) into triangles | `glsl/geom.c:179-251`; topology `vk/draw.c:74-77` |
| Polygon LINE / POINT fill modes (emits edges or corners) | `geom.c:160-177,190-212,227-250` |
| Flat shading with NV2A provoking vertex, and fixed quad provoking vertex 3 | `geom.c:135,144-152,180,215,324-336` |
| Passes each fragment the three screen-space vertex positions (`vtxPos0..2`) and the polygon depth slope `triMZ`, using Kahan/`fma` | `geom.c:327-349,353-403` |
| Reorders input vertices per host GPU winding behaviour | `geom.c:49-69,303-322` |
| Drops triangles/lines with coincident screen positions | `geom.c:407-448` |

The pixel shader then recomputes depth (or W) per pixel from `vtxPos*`, applies polygon offset and depth clip/clamp, and writes `gl_FragDepth` (`glsl/psh.c:1044-1107,1549-1576`).

### 3.2 Proposed WebGPU replacement [I]

1. **Depth without three-vertex data.** Z-buffer mode is screen-linear: pass `z` as `@interpolate(linear)`. W-buffer mode is perspective-correct: pass `w` as a default (perspective) varying. Obtain `triMZ` as `max(abs(dpdx(z)), abs(dpdy(z)))` before any non-uniform branch (WGSL#interpolation, WGSL#derivatives).
2. **Risk:** results will not be bit-identical to xemu's barycentric recomputation. Multipass `EQUAL` depth tests rely on two pipelines producing identical depth. Test this early. The exact fallback is vertex pulling in which each invocation runs the vertex program for all three corners (about 3× vertex cost).
3. **Primitive conversion** by CPU index rewriting (table §5.1).
4. **Flat shading.** WGSL offers `@interpolate(flat, first)` or `either`; there is no `last` (WGSL#interpolation). For triangles, strips and fans, rotate each triangle so the NV2A provoking vertex is first, keeping winding. For **quads**, provoking vertex 3 is absent from triangle (1,2,0) (`geom.c:188`), and changing the diagonal changes smooth interpolation. So flat-shaded quads need vertex pulling: the vertex shader also evaluates the provoking vertex and outputs its colours.
5. **Degenerate discard:** NV2A draws nothing for coincident screen positions; WebGPU rasterisers also produce no fragments for zero-area triangles with same-sign `w`. The opposite-sign-`w` case in `geom.c:410-414` needs vertex pulling if a title depends on it.
6. **Y axis.** xemu's Vulkan shaders target y-down clip space (`glsl/vsh.c:459-466`, `vsh-prog.c:797`); WebGPU is y-up, so negate `position.y` and verify front-face/cull mapping with a test.

`@builtin(primitive_index)` (feature `primitive-index`) exists but the design above does not need it.

## 4. Feature matrix

### 4.1 Rasteriser and primitive state

| # | Feature | xemu (file:line) | WebGPU (spec) | Strategy / fallback [I] | Sev. |
|---|---|---|---|---|---|
| R1 | Point size (max 63.875 px; point-parameter attenuation) | `glsl/vsh.c:157,332-337,437`; `glsl/vsh-ff.c:677-690`; FIXME `vk/draw.c:961` | Point = 1 pixel (GPU#point-rasterization); no point-size builtin | Instanced quad, size read from `oPts.x`; vertex pulling from a storage buffer. NV2A size clamp applied in shader. Size 1 → native `point-list` | Med |
| R2 | Point sprites (texcoord replace on T3) | `glsl/psh.c:61-81,1127-1131` | No point-coord builtin | Emit UV from the quad corner into `pT3`. Note xemu enables this only with `POINTSMOOTHENABLE` | Med |
| R3 | Line width | `vk/draw.c:942-950,1400-1413,1481-1485` | 1 px only | Parity at 1×: native. Upscaled rendering: quad expansion, else accept thinner lines | Low |
| R4 | Line smoothing / polygon smoothing | Not implemented, `vk/draw.c:963-973` | None (only MSAA 4×) | Omit (parity) | Low |
| R5 | Polygon mode LINE | `glsl/geom.c:160-166,190-198`; `vk/draw.c:795` | No polygon mode | Index rewrite to `line-list` of edges (no internal quad diagonal). Culling must then be done on CPU or in the vertex shader; xemu also lacks it (`geom.c:127-129`) | Med |
| R6 | Polygon mode POINT | `geom.c:167-177,199-212` | No polygon mode | Index rewrite to points / point quads | Low |
| R7 | Different front and back polygon modes | Unsupported: `assert`, `geom.c:85-87,114-115` | — | Parity: unsupported; log it | Low |
| R8 | Flat shading / provoking vertex first or last | `glsl/geom.c:41-44,135-152`; qualifiers `glsl/common.c:28-66` | `flat, first` / `flat, either` (WGSL#interpolation) | §3.2 item 4. Only colours D0/D1/B0/B1 are flat | High (part of geometry gap) |
| R9 | Cull none/front/back/front-and-back; front face | `vk/draw.c:798-813`; `vk/constants.h:103-108` | `cullMode` none/front/back; `frontFace` (GPU#primitive-state) | Front-and-back: skip triangle draws (points and lines still draw) | Low |
| R10 | Polygon offset (fill/line/point enables, bias, slope factor) | In the pixel shader, not hardware bias: `glsl/psh.c:1069-1095,1772-1815`. W-buffer slope is only partial (FIXME there) | `depthBias*` exists but is irrelevant once `frag_depth` is written (GPU#depth-stencil-state) | Same uniforms in WGSL; slope from derivatives (§3.2) | Med |
| R11 | W-buffering (`Z_PERSPECTIVE`) | `glsl/psh.c:1044-1077`; `geom.c:371-387` | `frag_depth` available | Perspective-interpolated `w`; keep the `w<=0` → FLT_MAX guard using bit tests | Med |
| R12 | Depth clip vs clamp (`ZCLAMP_EN`), Z clip range | `glsl/psh.c:113-116,1098-1107`; `vk/draw.c:793` (depthClamp) | `unclippedDepth` needs `depth-clip-control`; clip volume is `0≤z≤w` (GPU#primitive-clipping) | Use `unclippedDepth`. Fallback: output `position.z = 0` and rely on the shader-written depth | Low |
| R13 | Window clip, 8 rects, inclusive/exclusive | `glsl/psh.c:1018-1042,1825-1848` | `discard` | Direct port | None |
| R14 | Surface clip | scissor, `vk/draw.c:1459-1479` | `setScissorRect` | Direct (clamp to attachment size) | None |
| R15 | User clip planes (texture mode CLIPPLANE) | `glsl/psh.c:1217-1227` | `discard` (WGSL#discard-statement) | Direct port. `clip-distances` not needed | None |
| R16 | Guest screen-space rounding to 1/16 px | `glsl/vsh.c:252-257` | plain arithmetic | Direct port | Low |
| R17 | Dithering | Not implemented, `vk/draw.c:958-960` | none | Omit (parity) | Low |

### 4.2 Fragment operations and output merger

| # | Feature | xemu | WebGPU | Strategy / fallback | Sev. |
|---|---|---|---|---|---|
| F1 | Depth test, 8 funcs, write mask | `vk/draw.c:821-832`; `constants.h:110-119` | all 8 `GPUCompareFunction` | Direct | None |
| F2 | Stencil test, 8 funcs, 8 ops, read/write masks, one ref | `vk/draw.c:834-865`; `constants.h:121-142` | all present; one dynamic ref | Direct; masks are pipeline state (affects cache key) | None |
| F3 | Alpha test | shader discard, `glsl/psh.c:1514-1536` | `discard` | Direct | None |
| F4 | Alpha kill, colour key (discard / kill alpha / kill colour) | `glsl/psh.c:39-59,831-842,1435-1474` | shader | Direct | None |
| F5 | Colour write mask | `vk/draw.c:867-879` | `writeMask` | Direct | None |
| F6 | Logic ops (16) | `vk/draw.c:914-924`; `constants.h:84-101` | **None** (GPU#blend-state) | COPY/NOOP trivially; CLEAR/SET/COPY_INVERTED in shader without reading the destination. Others: end pass, copy target to a texture, apply `u8` op in shader; per-primitive ordering is lost unless split per draw | Med |
| F7 | Blending | see §5.3 | see §5.3 | see §5.3 | Low–Med |
| F8 | Fog (linear/exp/exp2, abs; 5 generation modes) | `glsl/vsh.c:340-423`; `vsh-ff.c:633-658`; `psh.c:1123` | shader | Port with bit-level `isinf`/NaN handling (§6) | Med |
| F9 | Two-sided lighting | `glsl/psh.c:1110-1116` | `front_facing` | Direct; same xemu limitation for line/point fill modes | None |
| F10 | Shader depth write with D16/D24 floor emulation | `glsl/psh.c:1549-1576` | `frag_depth`, clamped to viewport depth range (WGSL#builtin-inputs-outputs) | Direct with `bitcast` on `depth32float*`. On `depth24plus` the exact stored value is implementation-defined. Writing depth defeats early-Z (performance) | Low |

### 4.3 Queries, clears, copies, presentation

| # | Feature | xemu | WebGPU | Strategy / fallback | Sev. |
|---|---|---|---|---|---|
| V1 | ZPASS pixel count (`GET_REPORT`, visibility tests) | precise query `vk/draw.c:1069-1086,1433-1439`; sum ÷ scale² `vk/reports.c:86-135`; written to guest memory `pgraph.c:3156-3177` | GPU#occlusion: only zero vs non-zero is guaranteed. Dawn uses `MTLVisibilityResultModeBoolean` on Metal and `BINARY_OCCLUSION` on D3D12 (dawn `src/dawn/native/{metal/CommandBufferMTL.mm,d3d12/CommandBufferD3D12.cpp}`, `main`, fetched today) and begins Vulkan queries without `PRECISE` | **Counts are not obtainable from queries.** Option A: redraw the query geometry with a fragment shader that compares against a sampled copy of depth and `atomicAdd`s into a storage buffer (WGSL has no forced early-depth-test in the current TR, so plain side effects would count occluded fragments). Stencil-tested queries need more work. Option B: report 0 or an estimate (e.g. bounding area). Results are async (`mapAsync`); write the report when it resolves | **High** |
| V2 | Partial clears (rect; individual colour channels; Z or stencil only) | `vk/draw.c:424-520,1646-1774` | only whole-attachment `loadOp` clear | Full clear → `loadOp`; else draw a scissored quad with write masks, stencil `replace`, depth via `frag_depth` or viewport depth | Low |
| V3 | 2D image blit (SRCCOPY, BLEND_AND) | CPU on guest RAM, `vk/blit.c` (`perform_blit`, `pgraph_vk_image_blit`) | — | Port; needs surface download first | Low |
| V4 | Render-to-texture and overlapping surfaces | `vk/texture.c:889-911,1126-1148`; `vk/surface.c` | texture copies; no format-compatible aliasing across sizes | Port the surface cache; convert with a render/compute pass when formats differ | High (volume of work) |
| V5 | CPU read/write of surface memory | page callbacks `vk/surface.c:604-623`; downloads `:640-650` | `mapAsync` only | Our software TLB must trap surface pages; CPU blocks on `Atomics.wait` while the renderer awaits `mapAsync` (Spike D). Copies need `bytesPerRow` multiple of 256 | High |
| V6 | Swizzled surfaces and textures | `swizzle.c`; `vk/surface.c:209-216,484-489` | — | CPU (Rust/WASM SIMD) or compute | Low |
| V7 | Display scan-out, interlace/line offset, PVIDEO YUY2 overlay with colour key | `vk/display.c` (shader near `:210-240`, upload `:135-160`, line offset `:875`) | render pass to canvas | Port the shader; overlay is used for video playback | Med |
| V8 | Surface upscaling (xemu setting) | `vk/surface.c:35-76` | — | Optional; affects R1, R3, V1 | None |

## 5. Type coverage

### 5.1 Primitive types (`NV097_SET_BEGIN_END`)

WebGPU topologies are only point-list, line-list, line-strip, triangle-list, triangle-strip (GPU#enumdef-gpuprimitivetopology) [V]. xemu mapping: `vk/draw.c:50-90`.

| NV2A | xemu Vulkan | WebGPU conversion [I] | Sev. |
|---|---|---|---|
| POINTS (1) | point list | native or quads (R1) | Med |
| LINES (2) | line list | native | None |
| LINE_LOOP (3) | line strip, **closing segment missing** (FIXME `vk/draw.c:64`) | line-list with closing segment (better than xemu; note in diffs) | Low |
| LINE_STRIP (4) | line strip | line-list or strip | None |
| TRIANGLES (5) | triangle list | native | None |
| TRIANGLE_STRIP (6) | triangle strip | list rewrite (handles provoking vertex) | None |
| TRIANGLE_FAN (7) | triangle fan | index rewrite to list | Low |
| QUADS (8) | lines-adjacency + GS, split (1,2,0),(2,3,0) | index rewrite, same split | Low (flat: §3.2) |
| QUAD_STRIP (9) | line-strip-adjacency + GS, split (0,1,2),(2,1,3) | index rewrite, same split | Low |
| POLYGON (10) | fan; LINE mode → line strip (FIXME `vk/draw.c:80`); POINT mode asserts (`geom.c:102-105`) | fan → list; outline → line-list with closure | Low |

In strip topologies WebGPU always treats `0xFFFF`/`0xFFFFFFFF` as restart (GPU#primitive-state). Rewriting to lists avoids an unwanted restart. [V spec, I design]

All four submission paths (DRAW_ARRAYS, inline elements, inline buffer, inline array: `vk/draw.c:2025-2197`) must go through the rewrite.

### 5.2 Vertex attribute types (16 attributes, `../nv2a_regs.h:1523`)

Format choice: `vk/vertex.c:160-190`; values for constant/inline attributes: `vertex.c` (`pgraph_update_inline_value`). WebGPU formats: GPU#enumdef-gpuvertexformat.

| NV2A type | Count | xemu VkFormat | WebGPU format [I] |
|---|---|---|---|
| UB_D3D (0), BGRA | 4 | R8G8B8A8_UNORM + `.bgra` in shader | `unorm8x4-bgra` |
| UB_OGL (4) | 1,2,3,4 | R8…R8G8B8A8_UNORM | `unorm8`, `unorm8x2`, —, `unorm8x4`; 3 → pad or pull |
| S1 (1) | 1–4 | R16…_SNORM | `snorm16`, `x2`, —, `x4`; 3 → pad or pull |
| F (2) | 1–4 | R32…_SFLOAT | `float32` … `float32x4` |
| S32K (5) | 1–4 | R16…_**SSCALED** | no scaled formats: `sint16*` (or `uint32` unpack) and convert to f32 in shader |
| CMP (6), 11-11-10 signed | 1 | R32_SINT, decoded in shader (`glsl/vsh.c:228-233`) | `sint32` + `extractBits` |
| count 0, or stride 0 | — | constant (uniform/push constant) `vk/vertex.c:226-236` | uniform buffer |

Constraints [V] (GPU#vertex-state, GPU#limits): `maxVertexBuffers` 8 (16 attributes may live in 16 arrays), `arrayStride` multiple of 4 and ≤2048, attribute offset multiple of min(4, size). xemu already repacks misaligned attributes (`vk/draw.c:1913-2023`).

**Recommendation [I]:** use vertex pulling for everything: mirror the guest RAM vertex range in a `read-only-storage` buffer and unpack each type in WGSL (xemu already keeps a full RAM mirror buffer, `vk/vertex.c` `pgraph_vk_update_vertex_ram_buffer`). This removes the buffer-count, alignment, 3-component and scaled-format limits and is needed anyway for R1 and flat quads. Fallback: CPU-convert to one interleaved buffer of `float32x4`.

Vertex programs and fixed-function T&L (`glsl/vsh-prog.c`, `vsh-ff.c`; up to 136 instructions, 8 lights: `../nv2a_regs.h:1526-1528`) run in the vertex stage; the 192-constant file fits a uniform binding (64 KiB limit). Sev: Low for limits, High for NaN semantics (§6).

### 5.3 Blend modes (`vk/draw.c:883-912`, `vk/constants.h:55-82`, methods `pgraph.c:1388-1500`)

| NV2A factor | WebGPU `GPUBlendFactor` |
|---|---|
| ZERO, ONE | `zero`, `one` |
| SRC_COLOR, ONE_MINUS_SRC_COLOR | `src`, `one-minus-src` |
| SRC_ALPHA, ONE_MINUS_SRC_ALPHA | `src-alpha`, `one-minus-src-alpha` |
| DST_ALPHA, ONE_MINUS_DST_ALPHA | `dst-alpha`, `one-minus-dst-alpha` |
| DST_COLOR, ONE_MINUS_DST_COLOR | `dst`, `one-minus-dst` |
| SRC_ALPHA_SATURATE | `src-alpha-saturated` |
| CONSTANT_COLOR, ONE_MINUS_CONSTANT_COLOR | `constant`, `one-minus-constant` |
| CONSTANT_ALPHA, ONE_MINUS_CONSTANT_ALPHA | **none** (GPU#enumdef-gpublendfactor) |

- Constant alpha [I]: set the blend constant to (A,A,A,A). If the other factor needs constant **colour** in the same state, premultiply that term in the shader when it is the source factor; otherwise dual-source blending (`dual-source-blending`) or framebuffer read. Sev. Low.

| NV2A equation | xemu | WebGPU |
|---|---|---|
| ADD, SUBTRACT, REVERSE_SUBTRACT | same | `add`, `subtract`, `reverse-subtract` |
| MIN, MAX | same | `min`, `max`; **both factors must be `one`** or validation fails (GPU#blend-state). Vulkan ignores factors, so force them |
| ADD_SIGNED, REVERSE_SUBTRACT_SIGNED | approximated as ADD / REVERSE_SUBTRACT | same approximation (parity) |

xemu uses one factor/equation pair for colour and alpha (no separate blend). Logic-op enable overrides blending (`vk/draw.c:923`).

### 5.4 Colour surface formats (`vk/constants.h:356-435`)

WebGPU has no 5-6-5, 5-5-5-1 or 4-4-4-4 texture format at all (GPU#enumdef-gputextureformat) [V]. Strategies are [I].

| NV2A colour surface | xemu host format | WebGPU | Note |
|---|---|---|---|
| X1R5G5B5_Z1R5G5B5 | A1R5G5B5 (FIXME alpha→0) | `bgra8unorm`, convert on download/upload | blend precision differs from 5-bit |
| X1R5G5B5_O1R5G5B5 | A1R5G5B5 (FIXME alpha→1) | same | for O, replace `dst-alpha` factor with `one` (better than xemu) |
| R5G6B5 | R5G6B5 | same | most likely 16-bit format in games; Med–High |
| X8R8G8B8_Z8R8G8B8 / _O8R8G8B8 | BGRA8 | `bgra8unorm` | same alpha note |
| X1A7R8G8B8_Z1A7R8G8B8 / _O1A7R8G8B8 | BGRA8 (FIXME high bit) | `bgra8unorm` | same |
| A8R8G8B8 | BGRA8 | `bgra8unorm` | direct |
| B8 | R8 | `r8unorm` | direct |
| G8B8 | R8G8 | `rg8unorm` | direct |

Surface types pitch and swizzle (`../nv2a_regs.h:893-895`); AA CENTER_1 / CENTER_CORNER_2 / SQUARE_OFFSET_4 → 1×1, 2×1, 2×2 supersampled surfaces (C7).

### 5.5 Depth/stencil formats (`vk/constants.h:437-463`, selection `vk/surface.c:1717-1734`)

| NV2A zeta | xemu host | WebGPU [I] | Copy rules (GPU#depth-formats, GPU#copying-depth-stencil) [V] |
|---|---|---|---|
| Z16 fixed | D16_UNORM | `depth16unorm` | buffer copy both ways |
| Z16 float | same buffer, value ÷ max (TODO `glsl/psh.c:1573`) | `depth32float` or parity `depth16unorm` | `depth32float`: copy **from** only |
| Z24S8 fixed | D24_UNORM_S8, else D32F_S8 | `depth32float-stencil8` (feature) | depth: copy **from** only; stencil: both ways |
| Z24S8 float | same as fixed | same | same |
| fallback when feature absent | — | `depth24plus-stencil8` | depth aspect **not copyable**; read via shader sampling, write via `frag_depth` |

- Upload of Z24 depth therefore needs a render pass writing `frag_depth`; download needs pack shaders (xemu already does D24/D32F ↔ Z24S8 in compute: `vk/surface-compute.c`). Spec note confirms the emulation route. Sev. Med–High.
- Sampled depth binds as `texture_depth_2d` or unfilterable float; stencil as `uint`.

### 5.6 Texture formats (`vk/constants.h:155-330`; conversion `texture.c:331-407`)

"Swizzle" = component remap. `texture-component-swizzle` is in the spec and was reported by local Chrome 159; fallback is a swizzle in WGSL. All WebGPU mappings are [I].

| NV2A codes | Formats | xemu | WebGPU |
|---|---|---|---|
| 00,13 / 01,1B | Y8 / AY8 (sz, linear) | R8 + swizzle | `r8unorm` + swizzle |
| 19,1F | A8 | R8 + swizzle (1,1,1,R) | same |
| 1A,20 | A8Y8 | R8G8 + swizzle | `rg8unorm` + swizzle |
| 28,29,17 | G8B8, R8B8, LU G8B8 | R8G8 + swizzle | same |
| 02,03,10,1C | A1R5G5B5 / X1R5G5B5 | A1R5G5B5 | CPU/compute to `bgra8unorm` |
| 05,11 | R5G6B5 | R5G6B5 | CPU/compute to 8888 |
| 04,1D | A4R4G4B4 | B4G4R4A4 + swizzle | CPU/compute to 8888 |
| 27 | R6G5B5 | CPU → RGBA8 | same |
| 06,07,12,1E | A8R8G8B8 / X8R8G8B8 | BGRA8 (+ alpha=1) | `bgra8unorm` |
| 3A,3F | A8B8G8R8 | RGBA8 | `rgba8unorm` |
| 3B,40 / 3C,41 | B8G8R8A8 / R8G8B8A8 | RGBA8 + swizzle | same |
| 0B | I8 palette (32–256 entries of A8R8G8B8, `texture.c` `pgraph_get_texture_palette_phys_addr_length`) | CPU → 8888 | CPU/compute; cache key includes palette |
| 24,25 | YUV422 (CR8YB8CB8YA8, YB8CR8YA8CB8), linear | CPU → RGBA8 | same |
| 0C,0E,0F | DXT1, DXT2/3, DXT4/5 (2D, 3D, cube) | CPU → RGBA8 | parity: CPU decode. Optional `bc1/2/3-rgba-unorm` (`texture-compression-bc`; 3D needs `-sliced-3d`; non-multiple-of-4 sizes need `texture-compression-unaligned`, GPU#texture-creation) |
| 2C,30 | DEPTH_Y16_FIXED | R16_UNORM (FIXME) | `r16unorm` needs `texture-formats-tier1`; else `rg8unorm`/`r32float` + shader |
| 31 | DEPTH_Y16_FLOAT | R16_UNORM (FIXME) | same |
| 2E,2F | DEPTH_X8_Y24 fixed/float | R32_UINT, `usampler2D` | `r32uint` with `textureLoad` (no sampler filtering) |
| 32,35 | Y16 | R8G8 + swizzle (high byte) | same |
| 33,36 | YB16YA16 | R16G16_UNORM, unpacked in shader (`glsl/psh.c:936-941`) | `rg16unorm` (tier1) or `r32uint` unpack |

Other formats hit `abort()` in xemu (`texture.c`, `pgraph_get_texture_shape`), so are out of parity scope.

### 5.7 Texture types, sampling and texture-shader stages

| Feature | xemu | WebGPU | Strategy [I] | Sev. |
|---|---|---|---|---|
| 1D/2D/3D/cube; 4 stages | `vk/texture.c:1211-1264` | 2D, 3D (≤2048), cube; NV2A sizes are within limits | direct | None |
| Linear ("LU_IMAGE") with pitch and unnormalised coords | `glsl/psh.c:1476-1491` | normalised only for samplers | divide by size, as xemu does | None |
| Projective lookup | `textureProj`, `psh.c:1179-1200` | no `textureProj` | explicit divide | None |
| Wrap / mirror / clamp-to-edge | `constants.h:46-53` | `repeat`, `mirror-repeat`, `clamp-to-edge` (GPU#enumdef-gpuaddressmode) | direct; CLAMP_OGL → edge as xemu | None |
| **Clamp-to-border + border colour** | `constants.h:51`; `vk/texture.c:1269-1309` (custom border ext; without it approximates) | **absent** | shader: compute coverage of the border per axis and mix with a border-colour uniform; with linear filtering use gradient-aware blend or manual 4-tap `textureLoad`. Fallback: pad the texture with a border texel ring | Med–High |
| Border *texels* in texture data (4-texel border) | `glsl/psh.c:166-212,794-812` | — | port coordinate adjustment; cubemap borders are dropped by xemu (`vk/texture.c` FIXME in the cube path) | Low |
| Cylindrical wrap bits | no use found in `glsl/` (unimplemented) | — | parity | Low |
| Min/mag filters, mip filters | `constants.h:27-44`; `vk/texture.c:1320-1343` | nearest/linear/mipmap (GPU#GPUSamplerDescriptor) | direct | None |
| LOD min/max clamp | `vk/texture.c:1374-1375` | `lodMinClamp/lodMaxClamp` | direct | None |
| **LOD bias** (signed 13-bit /256, `texture.h:67-74`) | `vk/texture.c:1345-1351,1376` | no sampler bias | `textureSampleBias`, clamped to [-16, 15.99] (WGSL#texturesamplebias), which covers the NV2A range. Requires uniform control flow; pass bias in a uniform | Low |
| Anisotropy (1/2/4/8) | `vk/texture.c:1098-1100,1352-1368` | `maxAnisotropy`; >1 requires mag/min/mipmap all `linear` | set only when all linear; else drop | Low |
| Convolution filters (quincunx/gaussian, approximated) | `glsl/psh.c:236-243,814-829` | shader | port | None |
| Signed-channel filter bits | unimplemented, `vk/texture.c:1311-1318` | `snorm` formats exist | parity | Low |
| Shadow-map compare | manual in shader, `glsl/psh.c:729-792` | sample/load depth | port; `textureSampleCompare` not needed | Low |
| Modes PROJECT2D/3D, CUBEMAP, PASSTHRU, CLIPPLANE, BUMPENVMAP(_LUM), DOT_ST, DOT_RFLCT_DIFF/SPEC, DOT_STR_3D/CUBE, DPNDNT_AR/GB, DOTPRODUCT | `glsl/psh.c:1156-1404` | shader | port | None |
| BRDF, DOT_RFLCT_SPEC_CONST, DOT_ZW depth write, hemisphere dot maps | unimplemented/FIXME `psh.c:1286-1311,1405-1410,942-949` | — | parity | Low |
| Register combiners (8 stages + final) | `glsl/psh.c:401-650,1496-1512` | shader | port | None |

## 6. Shader translation hazards (input to Spike C)

| Hazard | Evidence | WGSL fact | Sev. |
|---|---|---|---|
| `isnan`/`isinf`, NaN and infinity behaviour | `glsl/vsh.c:236-250,416-420`; `psh.c:1057,1075`; `geom.c:345` | implementations may assume NaN/Inf never occur; results become indeterminate (WGSL#differences-from-ieee754). No builtins for the tests | High |
| `precise`, `fma` (Kahan determinant) | `psh.c:959-964`; `geom.c:364-369` | reassociation allowed; `fma` may be unfused (WGSL#fma-builtin) | Med |
| Combined `sampler2D` uniforms, `usampler2D` | `psh.c:1417-1421,668-669` | textures and samplers are separate bindings | High for naga route (not verified here) |
| `gl_PointSize`, `gl_PointCoord`, geometry stage | above | absent | High |
| Loose uniforms in std140 blocks, push constants | `vsh.c:475-494`; `vk/draw.c:983-995` | uniform buffers with dynamic offsets | Low |
| `%f`-formatted constants baked into source | `psh.c:807-811`; `vsh.c:333` | — (precision note only) | Low |

## 7. Limits and features that matter (GPU#limits)

Defaults are from the spec; "local" is what `spikes/research-browser/results/webgpu-capability-default.json` records for headless Chrome 159 on this M1 Pro (another agent's probe; one machine only).

| Limit | Default | Local | Why it matters |
|---|---|---|---|
| maxTextureDimension2D / 3D | 8192 / 2048 | 16384 / 2048 | 4096 surfaces with 2× AA fit at 1× scale only |
| maxBindGroups | 4 | 4 | enough |
| maxSampledTextures / maxSamplers per stage | 16 / 16 | 48 / 16 | 4 stages: fine |
| maxStorageBuffersPerShaderStage | 8 | 10 | vertex pulling: 1–2 needed |
| maxStorageBuffersInVertexStage (compatibility mode default 0) | 8 | not listed | requires core mode |
| maxUniformBufferBindingSize | 65536 | 65536 | constants fit |
| maxStorageBufferBindingSize / maxBufferSize | 128 MiB / 256 MiB | ~4 GiB (adapter) | 64 MB RAM mirror fits defaults |
| minUniform/StorageBufferOffsetAlignment | 256 | 256 | per-draw uniform suballocation |
| maxVertexBuffers / maxVertexAttributes / stride | 8 / 16 / 2048 | 8 / 30 / 2048 | §5.2 |
| maxInterStageShaderVariables | 16 (`point-list` uses one; `front_facing` etc. count) | 28 | xemu uses 13 locations (`glsl/common.c:39-55`); the §3 design needs about 11 plus `front_facing` |
| maxColorAttachmentBytesPerSample | 32 | 128 | one target only |
| bytesPerRow alignment (buffer↔texture copy) | 256 | — | surface download/upload |

The local values are adapter maxima; a device gets defaults unless higher limits are requested.

| Optional feature | Use | Reported locally |
|---|---|---|
| depth32float-stencil8 | Z24S8 | yes |
| depth-clip-control | depth clamp | yes |
| texture-compression-bc (+ sliced-3d, unaligned) | optional DXT | yes |
| texture-component-swizzle | format swizzles | yes |
| texture-formats-tier1 | r16/rg16 unorm | yes |
| float32-filterable / -blendable | not required by any NV2A format above | yes |
| dual-source-blending | constant-alpha corner case | yes |
| primitive-index, clip-distances | not needed | yes |

All must be detected at run time (plan §9). Behaviour on D3D12, Vulkan and integrated Intel/AMD GPUs was not tested.

## 8. Re-estimate notes for the plan [I]

- The WebGPU backend is not a transliteration of `pgraph/vk/`: primitive rewriting, vertex pulling, depth without a geometry shader, border/LOD-bias emulation, depth copy passes and occlusion counting are new code. The 7k-line TypeScript estimate is likely low.
- Spike C should include a point-sprite pixel shader, a CLIPPLANE shader, a shadow-map shader with `usampler2D`, and a vertex program using NaN handling. Translating `geom.c` output is pointless.
- The Phase 2 screenshot gate should allow for known deliberate differences (line-loop closure, depth rounding).
- Early Phase 2 experiments: (1) interpolated depth versus xemu under `EQUAL` multipass; (2) WGSL NaN behaviour on Metal; (3) occlusion counting pass.

## 9. Open questions

1. Which primitive types, fill modes, logic ops, occlusion reports and border modes do the CDX launcher and Forza actually use? Needs the command-stream dump from the patched xemu.
2. Does Metal (through Tint) keep bit-pattern NaN tests intact? Not tested.
3. Does glslang → naga handle xemu's shaders after the changes in §6? Spike C owns this; no results existed when this was written.
4. Is interpolated depth invariant enough across pipelines (§3.2)?
5. How does real hardware treat line width, two-sided fill modes and the signed blend equations? xemu does not answer; out of parity scope.
6. `maxStorageBuffersInVertexStage` was not recorded by the local probe.
