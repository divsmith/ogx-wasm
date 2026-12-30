/* Link-only definitions for symbols referenced by unused state readers. */
#include "hw/xbox/nv2a/pgraph/pgraph.h"
const BasicColorFormatInfo kelvin_color_format_info_map[256];
uint32_t pgraph_reg_r(PGRAPHState *pg, unsigned int r) { abort(); }
bool pgraph_is_reg_dirty(PGRAPHState *pg, unsigned int r) { abort(); }
bool pgraph_is_texture_stage_active(PGRAPHState *pg, int i) { abort(); }
void pgraph_get_inline_values(PGRAPHState *pg, uint16_t a, float v[][4], int *c) { abort(); }
void pgraph_apply_anti_aliasing_factor(PGRAPHState *pg, unsigned int *w, unsigned int *h) { abort(); }
void pgraph_apply_scaling_factor(PGRAPHState *pg, unsigned int *w, unsigned int *h) { abort(); }
void pgraph_argb_pack32_to_rgba_float(uint32_t v, float *o) { abort(); }
