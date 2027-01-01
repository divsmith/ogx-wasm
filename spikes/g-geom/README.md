# G-GEOM: replacing xemu's geometry shader in WebGPU

WebGPU has no geometry stage. xemu uses one for everything except points: it splits quads, picks the
flat-shading vertex, draws line and point fill modes, drops triangles with coincident corners, and
hands the pixel shader the three positions it computes depth from.

    spikes/g-geom/run.sh      # needs spikes/c built, xemu at $XEMU_SRC, and Chrome

## Design

1. xemu's vertex shader becomes a compute shader that stores its outputs, once per vertex. Draws that
   share a vertex program share one dispatch: a job record per workgroup names its vertices and constants.
2. The render pipeline's vertex shader takes only `vertex_index`, finds its primitive's stored
   vertices and outputs what `geom.c` would.
3. xemu's pixel shader is kept, including its depth calculation. Inputs it never reads are removed.

## Files

| Path | What |
|---|---|
| `ref.c`, `build-ref.sh` | makes 268 synthetic scenes and renders them with xemu's own shaders in native OpenGL |
| `web/shaders.mjs` | the compute and assembly shaders (the design itself) |
| `web/precise.mjs` | keeps the meaning of GLSL `precise` in WGSL |
| `web/page.mjs` | draws the scenes with WebGPU and compares pixels |
| `web/perf.mjs` | GPU timing |
| `run.mjs` | drives Chrome, writes `results/` |

`run.mjs` options: `--only <text>`, `--rows` (one line per scene), `--pictures <dir>` (OpenGL left,
WebGPU right), `--plain` (without `precise.mjs`), `--vertices` and `--gl-vertices` (compare with, or
use, OpenGL's vertex outputs), `--strict on|off` (Chrome's developer-only strict maths).

## Limits

* One GPU and driver (M1 Pro, Chrome on Metal, Apple's OpenGL). The order of the arithmetic that xemu
  does not mark `precise` was matched to Apple's OpenGL compiler; other drivers may differ by a step.
* The reference is xemu, not a console.
* Only fixed-point depth; floating-point depth formats were not tested.
* No culling, no two-sided lighting, no textures, and only 1x surface scale.
* Attributes arrive as ready-made floats; the Xbox vertex formats still need decoding.
