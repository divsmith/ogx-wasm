/*
 * Stub of pgraph.h: just enough for pgraph/glsl to compile. The harness
 * fills ShaderState structs directly, so none of the state readers run.
 */
#ifndef STUB_PGRAPH_H
#define STUB_PGRAPH_H
#include "qemu/osdep.h"
#include "hw/xbox/nv2a/nv2a_regs.h"
#include "hw/xbox/nv2a/pgraph/vsh_regs.h"

#define f16_max 511.9375f
#define f24_max 1.0E30

typedef struct GPUProperties {
    struct {
        short tri, tri_strip0, tri_strip1, tri_fan;
    } geom_shader_winding;
} GPUProperties;

typedef struct BasicColorFormatInfo {
    unsigned int bytes_per_pixel;
    bool linear;
    bool depth;
} BasicColorFormatInfo;
extern const BasicColorFormatInfo kelvin_color_format_info_map[256];

typedef struct PGRAPHState {
    int primitive_mode;
    struct { unsigned int zeta_format, z_format; } surface_shape;
    struct { unsigned int width, height; } surface_binding_dim;
    bool texture_matrix_enable[4];
    uint32_t program_data[NV2A_MAX_TRANSFORM_PROGRAM_LENGTH][VSH_TOKEN_SIZE];
    bool program_data_dirty;
    uint16_t compressed_attrs, uniform_attrs, swizzle_attrs;
    unsigned int surface_scale_factor;
    float point_params[8];
    uint32_t vsh_constants[NV2A_VERTEXSHADER_CONSTANTS][4];
    uint32_t ltctxa[NV2A_LTCTXA_COUNT][4];
    uint32_t ltctxb[NV2A_LTCTXB_COUNT][4];
    uint32_t ltc1[NV2A_LTC1_COUNT][4];
    float light_infinite_half_vector[NV2A_MAX_LIGHTS][3];
    float light_infinite_direction[NV2A_MAX_LIGHTS][3];
    float light_local_position[NV2A_MAX_LIGHTS][3];
    float light_local_attenuation[NV2A_MAX_LIGHTS][3];
    float specular_params[6], specular_params_back[6];
    float vsh_carry_fog[4];
    struct PGRAPHRenderer {
        struct { GPUProperties *(*get_gpu_properties)(void); } ops;
    } *renderer;
} PGRAPHState;

uint32_t pgraph_reg_r(PGRAPHState *pg, unsigned int r);
bool pgraph_is_reg_dirty(PGRAPHState *pg, unsigned int r);
bool pgraph_is_texture_stage_active(PGRAPHState *pg, int i);
void pgraph_get_inline_values(PGRAPHState *pg, uint16_t attrs,
                              float values[][4], int *count);
void pgraph_apply_anti_aliasing_factor(PGRAPHState *pg, unsigned int *w,
                                       unsigned int *h);
void pgraph_apply_scaling_factor(PGRAPHState *pg, unsigned int *w,
                                 unsigned int *h);
void pgraph_argb_pack32_to_rgba_float(uint32_t argb, float *rgba);
#endif
