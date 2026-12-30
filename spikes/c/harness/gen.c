/*
 * Spike C corpus generator: runs xemu's own GLSL generators (Vulkan mode) over
 * synthetic shader states. No game data is involved: every value below is
 * made up here or drawn from a fixed-seed PRNG.
 *
 * usage: gen <outdir>
 */
#include "hw/xbox/nv2a/pgraph/pgraph.h"
#include "hw/xbox/nv2a/pgraph/glsl/psh.h"
#include "hw/xbox/nv2a/pgraph/glsl/vsh.h"
#include "hw/xbox/nv2a/pgraph/glsl/geom.h"

static const char *outdir;
static FILE *manifest;
static int count;

static uint32_t rng_state = 0x2a5f1d37;
static uint32_t rnd(uint32_t n)
{
    rng_state ^= rng_state << 13;
    rng_state ^= rng_state >> 17;
    rng_state ^= rng_state << 5;
    return n ? rng_state % n : rng_state;
}

static void emit(const char *name, const char *stage, const char *category,
                 bool smooth, MString *code)
{
    char path[1024];
    snprintf(path, sizeof(path), "%s/%s.%s.glsl", outdir, name, stage);
    FILE *f = fopen(path, "w");
    if (!f) {
        perror(path);
        exit(1);
    }
    fputs(mstring_get_str(code), f);
    fclose(f);
    fprintf(manifest,
            "%s  {\"name\": \"%s\", \"stage\": \"%s\", \"category\": \"%s\", "
            "\"smooth\": %s, \"file\": \"%s.%s.glsl\", \"bytes\": %zu}",
            count++ ? ",\n" : "", name, stage, category,
            smooth ? "true" : "false", name, stage, mstring_get_length(code));
    mstring_unref(code);
}

/* ------------------------------------------------------------- vertex ---- */

static VshState vsh_default(void)
{
    VshState s;
    memset(&s, 0, sizeof(s));
    s.surface_scale_factor = 1;
    s.smooth_shading = true;
    s.z_perspective = true;
    s.point_size = 1.0f;
    s.is_fixed_function = true;
    return s;
}

static void emit_vsh_opts(const char *name, const char *cat, const VshState *s,
                          bool prefix, bool push)
{
    GenVshGlslOptions o = { .vulkan = true,
                            .prefix_outputs = prefix,
                            .use_push_constants_for_uniform_attrs = push,
                            .ubo_binding = 0 };
    emit(name, "vert", cat, s->smooth_shading, pgraph_glsl_gen_vsh(s, o));
}

static void emit_vsh(const char *name, const char *cat, const VshState *s)
{
    emit_vsh_opts(name, cat, s, false, false);
}

static void ff_all_lights(FixedFunctionVshState *f, enum VshLight type)
{
    f->lighting = true;
    for (int i = 0; i < NV2A_MAX_LIGHTS; i++) {
        f->light[i] = type;
    }
}

static void gen_vsh_ff(void)
{
    char n[96];
    VshState s;

    s = vsh_default();
    emit_vsh("ff_basic", "vs-ff", &s);
    s.smooth_shading = false;
    emit_vsh("ff_basic_flat", "vs-ff", &s);

    for (int k = SKINNING_1WEIGHTS; k <= SKINNING_4WEIGHTS4MATRICES; k++) {
        s = vsh_default();
        s.fixed_function.skinning = k;
        s.fixed_function.normalization = true;
        s.fixed_function.lighting = true;
        s.fixed_function.light[0] = LIGHT_INFINITE;
        snprintf(n, sizeof(n), "ff_skin%d", k);
        emit_vsh(n, "vs-ff-skinning", &s);
    }

    static const char *lname[] = { "off", "infinite", "local", "spot" };
    for (int t = LIGHT_INFINITE; t <= LIGHT_SPOT; t++) {
        for (int v = 0; v < 4; v++) {
            s = vsh_default();
            ff_all_lights(&s.fixed_function, t);
            s.fixed_function.light_two_side = v & 1;
            s.fixed_function.local_eye = v & 2;
            s.fixed_function.normalization = true;
            s.specular_enable = true;
            s.separate_specular = true;
            snprintf(n, sizeof(n), "ff_light_%s_x8%s%s", lname[t],
                     (v & 1) ? "_2side" : "", (v & 2) ? "_localeye" : "");
            emit_vsh(n, "vs-ff-lighting", &s);
        }
    }

    /* Colour-material source combinations. */
    for (int v = 0; v < 6; v++) {
        s = vsh_default();
        FixedFunctionVshState *f = &s.fixed_function;
        f->lighting = true;
        f->light_two_side = true;
        f->light[0] = LIGHT_INFINITE;
        f->light[1] = LIGHT_LOCAL;
        f->light[2] = LIGHT_SPOT;
        f->emission_src = v % 3;
        f->ambient_src = (v / 2) % 3;
        f->diffuse_src = (v + 1) % 3;
        f->specular_src = (v + 2) % 3;
        f->back_emission_src = (v + 1) % 3;
        f->back_ambient_src = v % 3;
        f->back_diffuse_src = (v / 2) % 3;
        f->back_specular_src = v % 3;
        s.specular_enable = true;
        s.ignore_specular_alpha = v & 1;
        snprintf(n, sizeof(n), "ff_material%d", v);
        emit_vsh(n, "vs-ff-lighting", &s);
    }

    for (int g = TEXGEN_EYE_LINEAR; g <= TEXGEN_REFLECTION_MAP; g++) {
        for (int inf = 0; inf < 2; inf++) {
            s = vsh_default();
            int chans = g == TEXGEN_SPHERE_MAP ? 2 :
                        (g >= TEXGEN_NORMAL_MAP ? 3 : 4);
            for (int i = 0; i < 4; i++) {
                for (int j = 0; j < chans; j++) {
                    s.fixed_function.texgen[i][j] = g;
                }
                s.fixed_function.texture_matrix_enable[i] = true;
            }
            s.fixed_function.texgen_infinite_viewer = inf;
            s.fixed_function.normalization = inf;
            snprintf(n, sizeof(n), "ff_texgen%d%s", g, inf ? "_infv" : "");
            emit_vsh(n, "vs-ff-texgen", &s);
        }
    }

    static const int modes[] = { FOG_MODE_LINEAR, FOG_MODE_EXP, FOG_MODE_EXP2,
                                 FOG_MODE_LINEAR_ABS, FOG_MODE_EXP_ABS,
                                 FOG_MODE_EXP2_ABS };
    for (int g = FOGGEN_SPEC_ALPHA; g <= FOGGEN_FOG_X; g++) {
        for (int m = 0; m < 6; m++) {
            s = vsh_default();
            s.fog_enable = true;
            s.fog_mode = modes[m];
            s.fixed_function.foggen = g;
            snprintf(n, sizeof(n), "ff_foggen%d_mode%d", g, modes[m]);
            emit_vsh(n, "vs-ff-fog", &s);
        }
    }

    s = vsh_default();
    s.point_params_enable = true;
    for (int i = 0; i < 8; i++) {
        s.point_params[i] = 0.5f + i;
    }
    emit_vsh("ff_point_params", "vs-ff", &s);

    s = vsh_default();
    s.compressed_attrs = 1 << 2;
    s.swizzle_attrs = (1 << 3) | (1 << 4);
    s.uniform_attrs = (1 << 7) | (1 << 8) | (1 << 9) | (1 << 15);
    s.fixed_function.lighting = true;
    s.fixed_function.light[0] = LIGHT_INFINITE;
    emit_vsh("ff_attr_formats", "vs-attrs", &s);
    emit_vsh_opts("ff_attr_formats_pushconst", "vs-attrs-pushconstant", &s,
                  false, true);

    /* Largest fixed-function case. */
    s = vsh_default();
    FixedFunctionVshState *f = &s.fixed_function;
    s.fog_enable = true;
    s.fog_mode = FOG_MODE_EXP2_ABS;
    s.specular_enable = true;
    s.separate_specular = true;
    s.point_params_enable = true;
    s.compressed_attrs = 1 << 2;
    s.swizzle_attrs = 1 << 3;
    f->foggen = FOGGEN_RADIAL;
    f->skinning = SKINNING_4WEIGHTS4MATRICES;
    f->normalization = true;
    ff_all_lights(f, LIGHT_SPOT);
    f->light_two_side = true;
    f->local_eye = true;
    for (int i = 0; i < 4; i++) {
        f->texture_matrix_enable[i] = true;
        f->texgen[i][0] = TEXGEN_SPHERE_MAP;
        f->texgen[i][1] = TEXGEN_SPHERE_MAP;
        f->texgen[i][2] = TEXGEN_REFLECTION_MAP;
        f->texgen[i][3] = TEXGEN_EYE_LINEAR;
    }
    emit_vsh("ff_max", "max", &s);
    emit_vsh_opts("ff_max_geomprefix", "max", &s, true, false);
}

/* ------------------------------------------------------ vertex program ---- */

/* Same layout as field_mapping[] in vsh-prog.c. */
static const struct { uint8_t word, start, len; } field[] = {
    [FLD_ILU] = {1,25,3}, [FLD_MAC] = {1,21,4}, [FLD_CONST] = {1,13,8},
    [FLD_V] = {1,9,4},
    [FLD_A_NEG] = {1,8,1}, [FLD_A_SWZ_X] = {1,6,2}, [FLD_A_SWZ_Y] = {1,4,2},
    [FLD_A_SWZ_Z] = {1,2,2}, [FLD_A_SWZ_W] = {1,0,2}, [FLD_A_R] = {2,28,4},
    [FLD_A_MUX] = {2,26,2},
    [FLD_B_NEG] = {2,25,1}, [FLD_B_SWZ_X] = {2,23,2}, [FLD_B_SWZ_Y] = {2,21,2},
    [FLD_B_SWZ_Z] = {2,19,2}, [FLD_B_SWZ_W] = {2,17,2}, [FLD_B_R] = {2,13,4},
    [FLD_B_MUX] = {2,11,2},
    [FLD_C_NEG] = {2,10,1}, [FLD_C_SWZ_X] = {2,8,2}, [FLD_C_SWZ_Y] = {2,6,2},
    [FLD_C_SWZ_Z] = {2,4,2}, [FLD_C_SWZ_W] = {2,2,2},
    [FLD_C_R_HIGH] = {2,0,2}, [FLD_C_R_LOW] = {3,30,2}, [FLD_C_MUX] = {3,28,2},
    [FLD_OUT_MAC_MASK] = {3,24,4}, [FLD_OUT_R] = {3,20,4},
    [FLD_OUT_ILU_MASK] = {3,16,4}, [FLD_OUT_O_MASK] = {3,12,4},
    [FLD_OUT_ORB] = {3,11,1}, [FLD_OUT_ADDRESS] = {3,3,8},
    [FLD_OUT_MUX] = {3,2,1}, [FLD_A0X] = {3,1,1}, [FLD_FINAL] = {3,0,1},
};

static void set(uint32_t *t, int f, uint32_t v)
{
    uint32_t mask = (1u << field[f].len) - 1;
    t[field[f].word] &= ~(mask << field[f].start);
    t[field[f].word] |= (v & mask) << field[f].start;
    assert(vsh_get_field(t, f) == (v & mask));
}

typedef struct { int mux, r, neg; uint8_t swz[4]; } Src;
typedef struct {
    int mac, ilu;
    Src a, b, c;
    int v, cidx, a0x;
    int out_r, mac_mask, ilu_mask;
    int o_mask, o_addr, o_mux;
} Ins;

#define SWZ_ID { 0, 1, 2, 3 }

static void set_src(uint32_t *t, int neg_field, const Src *s)
{
    set(t, neg_field, s->neg);
    for (int i = 0; i < 4; i++) {
        set(t, neg_field + 1 + i, s->swz[i]);
    }
}

static void encode(VshState *s, const Ins *in)
{
    int i = s->programmable.program_length++;
    assert(i < NV2A_MAX_TRANSFORM_PROGRAM_LENGTH);
    uint32_t *t = s->programmable.program_data[i];
    memset(t, 0, 16);
    set(t, FLD_MAC, in->mac);
    set(t, FLD_ILU, in->ilu);
    set(t, FLD_V, in->v);
    set(t, FLD_CONST, in->cidx);
    set(t, FLD_A0X, in->a0x);
    set_src(t, FLD_A_NEG, &in->a);
    set(t, FLD_A_R, in->a.r);
    set(t, FLD_A_MUX, in->a.mux);
    set_src(t, FLD_B_NEG, &in->b);
    set(t, FLD_B_R, in->b.r);
    set(t, FLD_B_MUX, in->b.mux);
    set_src(t, FLD_C_NEG, &in->c);
    set(t, FLD_C_R_HIGH, in->c.r >> 2);
    set(t, FLD_C_R_LOW, in->c.r & 3);
    set(t, FLD_C_MUX, in->c.mux);
    set(t, FLD_OUT_R, in->out_r);
    set(t, FLD_OUT_MAC_MASK, in->mac_mask);
    set(t, FLD_OUT_ILU_MASK, in->ilu_mask);
    set(t, FLD_OUT_O_MASK, in->o_mask);
    set(t, FLD_OUT_ORB, OUTPUT_O);
    set(t, FLD_OUT_ADDRESS, in->o_addr);
    set(t, FLD_OUT_MUX, in->o_mux);
}

static void finish(VshState *s)
{
    set(s->programmable.program_data[s->programmable.program_length - 1],
        FLD_FINAL, 1);
}

static VshState prog_default(void)
{
    VshState s = vsh_default();
    s.is_fixed_function = false;
    s.specular_enable = true;
    return s;
}

static const int out_regs[] = { 0, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12 };

static Src rnd_src(void)
{
    Src s = { .mux = 1 + rnd(3), .r = rnd(13), .neg = rnd(2) };
    for (int i = 0; i < 4; i++) {
        s.swz[i] = rnd(2) ? i : rnd(4);
    }
    return s;
}

static Ins rnd_ins(int mac, int ilu)
{
    Ins in = { .mac = mac, .ilu = ilu };
    in.a = rnd_src();
    in.b = rnd_src();
    in.c = rnd_src();
    in.v = rnd(16);
    in.cidx = rnd(192);
    in.a0x = rnd(4) == 0;
    in.out_r = rnd(12);
    in.mac_mask = mac != MAC_NOP && mac != MAC_ARL ? 1 + rnd(15) : 0;
    in.ilu_mask = ilu != ILU_NOP ? 1 + rnd(15) : 0;
    if (mac != MAC_ARL && rnd(3) == 0) {
        in.o_addr = out_regs[rnd(ARRAY_SIZE(out_regs))];
        in.o_mask = 1 + rnd(15);
        in.o_mux = mac == MAC_NOP ? OMUX_ILU :
                   (ilu == ILU_NOP ? OMUX_MAC : (int)rnd(2));
    }
    return in;
}

/* Every program ends by writing oPos so the pipeline has real position data. */
static void write_pos(VshState *s)
{
    Ins in = { .mac = MAC_DP4, .a = { 2, 0, 0, SWZ_ID },
               .b = { 3, 0, 0, SWZ_ID }, .c = { 1, 0, 0, SWZ_ID },
               .v = 0, .cidx = 96, .o_mask = 15, .o_addr = 0, .o_mux = OMUX_MAC };
    encode(s, &in);
}

static void gen_vsh_prog(void)
{
    char n[96];
    VshState s;
    static const char *macn[] = { "nop", "mov", "mul", "add", "mad", "dp3",
                                  "dph", "dp4", "dst", "min", "max", "slt",
                                  "sge", "arl" };
    static const char *ilun[] = { "nop", "mov", "rcp", "rcc", "rsq", "exp",
                                  "log", "lit" };

    for (int mac = MAC_MOV; mac <= MAC_ARL; mac++) {
        s = prog_default();
        for (int k = 0; k < 4; k++) {
            Ins in = rnd_ins(mac, ILU_NOP);
            encode(&s, &in);
        }
        write_pos(&s);
        finish(&s);
        snprintf(n, sizeof(n), "vp_mac_%s", macn[mac]);
        emit_vsh(n, "vs-prog-opcode", &s);
    }
    for (int ilu = ILU_MOV; ilu <= ILU_LIT; ilu++) {
        s = prog_default();
        for (int k = 0; k < 4; k++) {
            Ins in = rnd_ins(MAC_NOP, ilu);
            encode(&s, &in);
        }
        write_pos(&s);
        finish(&s);
        snprintf(n, sizeof(n), "vp_ilu_%s", ilun[ilu]);
        emit_vsh(n, "vs-prog-opcode", &s);
    }

    /*
     * NaN/Inf-dependent program: RCP/RCC/RSQ/LOG of a zero vector produce
     * infinities, MUL then exercises the 0 * Inf == 0 rule, and MIN/SLT
     * consume the results. v0.x - v0.x gives the zero.
     */
    s = prog_default();
    s.fog_enable = true;
    s.fog_mode = FOG_MODE_LINEAR;
    {
        Src v0 = { 2, 0, 0, SWZ_ID }, nv0 = { 2, 0, 1, SWZ_ID };
        Src r0 = { 1, 0, 0, SWZ_ID }, r1 = { 1, 1, 0, SWZ_ID };
        Ins zero = { .mac = MAC_ADD, .a = v0, .b = v0, .c = nv0,
                     .mac_mask = 15, .out_r = 0 };
        encode(&s, &zero);
        static const int ilus[] = { ILU_RCP, ILU_RCC, ILU_RSQ, ILU_LOG };
        for (int k = 0; k < 4; k++) {
            Ins inf = { .ilu = ilus[k], .a = v0, .b = v0, .c = r0,
                        .ilu_mask = 15, .out_r = 1 };
            encode(&s, &inf);
            Ins mul = { .mac = MAC_MUL, .a = r0, .b = r1, .c = v0,
                        .mac_mask = 15, .out_r = 2, .o_mask = 15,
                        .o_addr = 9 + k, .o_mux = OMUX_MAC };
            encode(&s, &mul);
        }
        Ins fogw = { .mac = MAC_MIN, .a = r1, .b = v0, .c = v0,
                     .o_mask = 8, .o_addr = 5, .o_mux = OMUX_MAC };
        encode(&s, &fogw);
    }
    write_pos(&s);
    finish(&s);
    emit_vsh("vp_naninf", "vs-prog-naninf", &s);

    /* Every MAC x ILU pairing, including writes to oPos from either unit. */
    s = prog_default();
    for (int ilu = ILU_MOV; ilu <= ILU_LIT; ilu++) {
        for (int mac = MAC_MOV; mac <= MAC_ARL; mac++) {
            Ins in = rnd_ins(mac, ilu);
            if (mac != MAC_ARL) {
                in.o_addr = (mac & 1) ? 0 : 9 + (mac % 4);
                in.o_mask = 1 + rnd(15);
                in.o_mux = (ilu + mac) & 1;
            }
            encode(&s, &in);
            if (s.programmable.program_length == 100) {
                break;
            }
        }
        if (s.programmable.program_length == 100) {
            break;
        }
    }
    write_pos(&s);
    finish(&s);
    emit_vsh("vp_paired", "vs-prog-paired", &s);

    /* ARL + relative constant addressing on every operand position. */
    s = prog_default();
    for (int k = 0; k < 24; k++) {
        Ins arl = rnd_ins(MAC_ARL, k & 1 ? ILU_RCP : ILU_NOP);
        encode(&s, &arl);
        Ins mad = rnd_ins(MAC_MAD, ILU_NOP);
        mad.a0x = 1;
        (k % 3 == 0 ? &mad.a : k % 3 == 1 ? &mad.b : &mad.c)->mux = 3;
        encode(&s, &mad);
    }
    write_pos(&s);
    finish(&s);
    emit_vsh("vp_relative", "vs-prog-relative", &s);

    /* 136-slot programs (hardware maximum), seeded. */
    for (int v = 0; v < 8; v++) {
        s = prog_default();
        s.fog_enable = v & 1;
        s.fog_mode = v & 2 ? FOG_MODE_EXP : FOG_MODE_LINEAR;
        s.smooth_shading = !(v & 4);
        int len = v < 4 ? NV2A_MAX_TRANSFORM_PROGRAM_LENGTH : 20 + (int)rnd(60);
        while (s.programmable.program_length < len - 1) {
            int mac = rnd(MAC_ARL + 1);
            int ilu = mac == MAC_NOP ? 1 + (int)rnd(ILU_LIT) : (int)rnd(ILU_LIT + 6);
            if (ilu > ILU_LIT) {
                ilu = ILU_NOP;
            }
            Ins in = rnd_ins(mac, ilu);
            encode(&s, &in);
        }
        write_pos(&s);
        finish(&s);
        snprintf(n, sizeof(n), "vp_random%d_len%d", v,
                 s.programmable.program_length);
        emit_vsh(n, v < 4 ? "max" : "vs-prog-random", &s);
    }

    /* Worst case by construction: 136 slots, all paired. */
    s = prog_default();
    s.fog_enable = true;
    s.fog_mode = FOG_MODE_EXP2_ABS;
    s.compressed_attrs = 1 << 2;
    s.swizzle_attrs = 1 << 3;
    s.uniform_attrs = (1 << 9) | (1 << 10);
    while (s.programmable.program_length < NV2A_MAX_TRANSFORM_PROGRAM_LENGTH - 1) {
        Ins in = rnd_ins(MAC_MAD, rnd(2) ? ILU_LIT : ILU_LOG);
        in.a0x = 1;
        in.mac_mask = 15;
        in.ilu_mask = 15;
        in.o_mask = 15;
        in.o_addr = 9 + rnd(4);
        in.o_mux = rnd(2);
        encode(&s, &in);
    }
    write_pos(&s);
    finish(&s);
    emit_vsh("vp_max_paired", "max", &s);
    emit_vsh_opts("vp_max_paired_geomprefix", "max", &s, true, false);
}

/* -------------------------------------------------------------- pixel ---- */

#define CC_MUX_MSB 0x001
#define CC_UNIQUE_C0 0x010
#define CC_UNIQUE_C1 0x100

static uint32_t cin(int reg, int chan, int mod) { return reg | chan | mod; }
static uint32_t pack4(uint32_t a, uint32_t b, uint32_t c, uint32_t d)
{
    return (a << 24) | (b << 16) | (c << 8) | d;
}

static uint32_t rnd_comb_in(void)
{
    static const int regs[] = { 0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13 };
    int reg = regs[rnd(ARRAY_SIZE(regs))];
    int chan = rnd(2) ? 0x10 : 0;
    int mod = rnd(8) << 5;
    return cin(reg, chan, mod);
}

static uint32_t rnd_comb_out(bool rgb)
{
    static const int dst[] = { 0, 4, 5, 8, 9, 10, 11, 12, 13 };
    static const int map[] = { 0, 0x08, 0x10, 0x18, 0x20, 0x30 };
    int ab = dst[rnd(ARRAY_SIZE(dst))];
    int cd = dst[rnd(ARRAY_SIZE(dst))];
    int sum = dst[rnd(ARRAY_SIZE(dst))];
    int flags = map[rnd(6)];
    flags |= rnd(2) << 2;
    if (rgb) {
        int abdot = rnd(4) == 0;
        int cddot = rnd(4) == 0;
        flags |= (abdot << 1) | cddot;
        flags |= rnd(2) << 6;
        flags |= rnd(2) << 7;
        /* Hardware has no AB+CD output when either product is a dot. */
        if (abdot || cddot) {
            sum = 0;
        }
    }
    return cd | (ab << 4) | (sum << 8) | (flags << 12);
}

static void random_combiners(PshState *s, int stages, int flags)
{
    s->combiner_control = stages | (flags << 8);
    for (int i = 0; i < stages; i++) {
        uint32_t *in[] = { &s->rgb_inputs[i], &s->alpha_inputs[i] };
        for (int k = 0; k < 2; k++) {
            uint32_t a = rnd_comb_in(), b = rnd_comb_in();
            uint32_t c = rnd_comb_in(), d = rnd_comb_in();
            *in[k] = pack4(a, b, c, d);
        }
        s->rgb_outputs[i] = rnd_comb_out(true);
        s->alpha_outputs[i] = rnd_comb_out(false);
    }
    /* r0 must be written: it is the fragment result and the mux selector. */
    s->rgb_outputs[0] = (s->rgb_outputs[0] & ~0xF0u) | (12 << 4);
}

static void full_final_combiner(PshState *s)
{
    /* A..D, E, F, G: exercise V1R0_SUM, EF_PROD, fog and T registers. */
    s->final_inputs_0 = pack4(cin(3, 0x10, 0), cin(15, 0, 0), cin(3, 0, 0x20),
                              cin(14, 0, 0));
    s->final_inputs_1 = pack4(cin(8, 0, 0), cin(1, 0, 0), cin(12, 0x10, 0),
                              0x80 | 0x40 | 0x20);
}

static PshState psh_default(void)
{
    PshState s;
    memset(&s, 0, sizeof(s));
    s.smooth_shading = true;
    s.z_perspective = true;
    s.depth_format = DEPTH_FORMAT_D24;
    s.alpha_func = ALPHA_FUNC_ALWAYS;
    for (int i = 0; i < 4; i++) {
        s.dim_tex[i] = 2;
    }
    /* r0 = t0 * v0 */
    s.combiner_control = 1;
    s.rgb_inputs[0] = pack4(cin(8, 0, 0), cin(4, 0, 0), 0, 0);
    s.alpha_inputs[0] = pack4(cin(8, 0x10, 0), cin(4, 0x10, 0), 0, 0);
    s.rgb_outputs[0] = 12 << 4;
    s.alpha_outputs[0] = 12 << 4;
    s.final_inputs_0 = pack4(0, 0, 0, cin(12, 0, 0));
    s.final_inputs_1 = pack4(0, 0, cin(12, 0x10, 0), 0);
    return s;
}

static void emit_psh(const char *name, const char *cat, const PshState *s)
{
    GenPshGlslOptions o = { .vulkan = true, .ubo_binding = 1, .tex_binding = 2 };
    emit(name, "frag", cat, s->smooth_shading, pgraph_glsl_gen_psh(s, o));
}

#define MODES(a, b, c, d) ((a) | ((b) << 5) | ((c) << 10) | ((d) << 15))
/* dotmap for stages 1..3, and input_tex for stages 2 and 3 */
#define STAGE_CTL(dm, in2, in3) \
    ((dm) | ((dm) << 4) | ((dm) << 8) | ((in2) << 16) | ((in3) << 20))

/* Give each stage the sampler shape its texture mode requires. */
static void fix_dims(PshState *s)
{
    for (int i = 0; i < 4; i++) {
        int m = (s->shader_stage_program >> (i * 5)) & 0x1F;
        if (m == PS_TEXTUREMODES_CUBEMAP || m == PS_TEXTUREMODES_DOT_RFLCT_DIFF ||
            m == PS_TEXTUREMODES_DOT_RFLCT_SPEC ||
            m == PS_TEXTUREMODES_DOT_STR_CUBE) {
            s->dim_tex[i] = 2;
            s->tex_cubemap[i] = true;
        }
        if (m == PS_TEXTUREMODES_DOT_STR_3D) {
            s->dim_tex[i] = 3;
        }
        /* Linear ("rect") formats are 2D only. */
        if (s->dim_tex[i] == 3) {
            s->rect_tex[i] = false;
        }
    }
}

static void set_modes(PshState *s, const int m[4])
{
    s->shader_stage_program = MODES(m[0], m[1], m[2], m[3]);
}

static void gen_psh(void)
{
    char n[96];
    PshState s;

    s = psh_default();
    emit_psh("ps_basic", "ps-basic", &s);
    s.smooth_shading = false;
    emit_psh("ps_basic_flat", "ps-basic", &s);

    for (int stages = 1; stages <= 8; stages++) {
        for (int v = 0; v < 3; v++) {
            s = psh_default();
            s.shader_stage_program = MODES(1, 1, 1, 1);
            random_combiners(&s, stages,
                             v == 0 ? 0 : v == 1 ? CC_UNIQUE_C0 | CC_UNIQUE_C1
                                                 : CC_MUX_MSB | CC_UNIQUE_C0);
            full_final_combiner(&s);
            snprintf(n, sizeof(n), "ps_combiner%d_v%d", stages, v);
            emit_psh(n, "ps-combiner", &s);
        }
    }

    /* Every texture mode in a configuration where it is legal. */
    static const struct { const char *name; int m[4]; } tm[] = {
        { "none", { 0, 0, 0, 0 } },
        { "project2d", { 1, 1, 1, 1 } },
        { "project3d", { 2, 2, 2, 2 } },
        { "cubemap", { 3, 3, 3, 3 } },
        { "passthru", { 4, 4, 4, 4 } },
        { "clipplane", { 5, 5, 5, 5 } },
        { "bumpenv", { 1, 6, 6, 6 } },
        { "bumpenv_lum", { 1, 7, 7, 7 } },
        { "brdf", { 1, 1, 8, 8 } },
        { "dot_st", { 1, 0x11, 9, 1 } },
        { "dot_st3", { 1, 0x11, 0x11, 9 } },
        { "dot_zw", { 1, 0x11, 0x0a, 1 } },
        { "rflct_diff_spec", { 1, 0x11, 0x0b, 0x0c } },
        { "rflct_spec", { 1, 0x11, 0x11, 0x0c } },
        { "str_3d", { 1, 0x11, 0x11, 0x0d } },
        { "str_cube", { 1, 0x11, 0x11, 0x0e } },
        { "dpndnt_ar", { 1, 0x0f, 0x0f, 0x0f } },
        { "dpndnt_gb", { 1, 0x10, 0x10, 0x10 } },
        { "rflct_spec_const", { 1, 0x11, 0x11, 0x12 } },
    };
    for (int k = 0; k < ARRAY_SIZE(tm); k++) {
        s = psh_default();
        set_modes(&s, tm[k].m);
        /* RFLCT_DIFF at stage 2 also reads stage 3's input texture, so that
         * must be an earlier stage. */
        int diff = tm[k].m[2] == PS_TEXTUREMODES_DOT_RFLCT_DIFF;
        s.other_stage_input = STAGE_CTL(1, diff ? 0 : 1, diff ? 0 : 2);
        fix_dims(&s);
        snprintf(n, sizeof(n), "ps_tex_%s", tm[k].name);
        emit_psh(n, "ps-texmode", &s);
    }
    for (int dm = 0; dm < 8; dm++) {
        s = psh_default();
        s.shader_stage_program = MODES(1, 0x11, 0x11, 0x0e);
        s.other_stage_input = STAGE_CTL(dm, 0, 0);
        fix_dims(&s);
        snprintf(n, sizeof(n), "ps_dotmap%d", dm);
        emit_psh(n, "ps-dotmap", &s);
    }
    s = psh_default();
    s.shader_stage_program = MODES(1, 1, 2, 2);
    s.dim_tex[0] = s.dim_tex[1] = s.dim_tex[2] = s.dim_tex[3] = 3;
    emit_psh("ps_tex_volume", "ps-texmode", &s);
    s.shader_stage_program = MODES(1, 6, 7, 6);
    s.dim_tex[0] = 2;
    emit_psh("ps_tex_volume_bump", "ps-texmode", &s);
    s = psh_default();
    s.shader_stage_program = MODES(1, 1, 1, 1);
    for (int i = 0; i < 4; i++) {
        s.tex_cubemap[i] = true;
    }
    emit_psh("ps_tex_project2d_cube", "ps-texmode", &s);

    for (int f = ALPHA_FUNC_NEVER; f <= ALPHA_FUNC_ALWAYS; f++) {
        s = psh_default();
        s.alpha_test = true;
        s.alpha_func = f;
        snprintf(n, sizeof(n), "ps_alphatest%d", f);
        emit_psh(n, "ps-alphatest", &s);
    }

    /* Shadow / depth samplers. */
    for (int f = SHADOW_DEPTH_FUNC_NEVER; f <= SHADOW_DEPTH_FUNC_ALWAYS; f++) {
        s = psh_default();
        s.shader_stage_program = MODES(1, 2, 1, 2);
        for (int i = 0; i < 4; i++) {
            s.shadow_map[i] = true;
            s.rect_tex[i] = i >= 2;
        }
        s.shadow_depth_func = f;
        snprintf(n, sizeof(n), "ps_shadow_func%d", f);
        emit_psh(n, "ps-shadow", &s);
    }
    s = psh_default();
    s.shader_stage_program = MODES(1, 2, 1, 2);
    for (int i = 0; i < 4; i++) {
        s.shadow_map[i] = true;
        s.rect_tex[i] = true;
        s.tex_encoding[i] = TEX_ENCODING_X8Y24;
    }
    s.shadow_depth_func = SHADOW_DEPTH_FUNC_LEQUAL;
    emit_psh("ps_shadow_x8y24", "ps-shadow", &s);

    /* Rect (unnormalised) textures. */
    static const struct { const char *name; int m[4]; } rm[] = {
        { "project", { 1, 2, 1, 2 } }, { "bump", { 1, 6, 7, 6 } },
        { "dot", { 1, 0x11, 9, 1 } },  { "str", { 1, 0x11, 0x11, 0x0d } },
    };
    for (int k = 0; k < ARRAY_SIZE(rm); k++) {
        s = psh_default();
        set_modes(&s, rm[k].m);
        for (int i = 0; i < 4; i++) {
            s.rect_tex[i] = true;
        }
        fix_dims(&s);
        snprintf(n, sizeof(n), "ps_rect_%s", rm[k].name);
        emit_psh(n, "ps-rect", &s);
    }

    for (int ck = COLOR_KEY_KILL_ALPHA; ck <= COLOR_KEY_DISCARD; ck++) {
        s = psh_default();
        s.shader_stage_program = MODES(1, 1, 1, 1);
        for (int i = 0; i < 4; i++) {
            s.colorkey_mode[i] = ck;
            s.alphakill[i] = i & 1;
        }
        snprintf(n, sizeof(n), "ps_colorkey%d", ck);
        emit_psh(n, "ps-colorkey", &s);
    }

    /* YUV-like path the generator handles itself (palettes are decoded
     * outside the shader and do not appear in generated code). */
    s = psh_default();
    s.shader_stage_program = MODES(1, 1, 1, 1);
    for (int i = 0; i < 4; i++) {
        s.tex_encoding[i] = TEX_ENCODING_YB16YA16;
    }
    emit_psh("ps_yb16ya16", "ps-yuv", &s);

    for (int c = CONVOLUTION_FILTER_QUINCUNX; c <= CONVOLUTION_FILTER_GAUSSIAN; c++) {
        s = psh_default();
        s.shader_stage_program = MODES(1, 1, 1, 1);
        for (int i = 0; i < 4; i++) {
            s.conv_tex[i] = c;
            s.rect_tex[i] = i & 1;
        }
        snprintf(n, sizeof(n), "ps_convolution%d", c);
        emit_psh(n, "ps-convolution", &s);
    }

    s = psh_default();
    s.shader_stage_program = MODES(1, 2, 0x11, 1);
    for (int i = 0; i < 4; i++) {
        s.border_logical_size[i][0] = 64;
        s.border_logical_size[i][1] = 32;
        s.border_logical_size[i][2] = 1;
        for (int j = 0; j < 3; j++) {
            s.border_inv_real_size[i][j] = 1.0f / 128;
        }
    }
    emit_psh("ps_border", "ps-misc", &s);

    s = psh_default();
    s.shader_stage_program = MODES(1, 1, 1, 1);
    s.point_sprite = true;
    emit_psh("ps_point_sprite", "ps-pointsprite", &s);
    s = psh_default();
    s.light_two_side = true;
    emit_psh("ps_two_side", "ps-misc", &s);
    s = psh_default();
    s.window_clip_exclusive = true;
    s.depth_clipping = true;
    s.z_perspective = false;
    emit_psh("ps_clip_exclusive_zlinear", "ps-misc", &s);
    for (int d = DEPTH_FORMAT_D24; d <= DEPTH_FORMAT_F16; d++) {
        s = psh_default();
        s.depth_format = d;
        s.z_perspective = d & 1;
        snprintf(n, sizeof(n), "ps_depthfmt%d", d);
        emit_psh(n, "ps-depth", &s);
    }

    /* Largest plausible combined fragment shaders. */
    for (int v = 0; v < 4; v++) {
        s = psh_default();
        s.shader_stage_program = v == 0 ? MODES(1, 7, 7, 7)
                               : v == 1 ? MODES(1, 0x11, 0x0b, 0x0c)
                               : v == 2 ? MODES(1, 2, 1, 2)
                                        : MODES(1, 1, 1, 1);
        s.other_stage_input = v == 1 ? STAGE_CTL(4, 0, 0) : STAGE_CTL(4, 1, 2);
        random_combiners(&s, 8, CC_UNIQUE_C0 | CC_UNIQUE_C1);
        full_final_combiner(&s);
        fix_dims(&s);
        s.alpha_test = true;
        s.alpha_func = ALPHA_FUNC_GEQUAL;
        s.light_two_side = true;
        s.depth_clipping = true;
        for (int i = 0; i < 4; i++) {
            s.alphakill[i] = true;
            s.colorkey_mode[i] = COLOR_KEY_KILL_ALPHA;
            if (v == 2) {
                s.shadow_map[i] = true;
                s.shadow_depth_func = SHADOW_DEPTH_FUNC_LEQUAL;
                s.rect_tex[i] = i & 1;
            }
            if (v == 3) {
                s.conv_tex[i] = CONVOLUTION_FILTER_GAUSSIAN;
                s.rect_tex[i] = true;
            }
        }
        snprintf(n, sizeof(n), "ps_max%d", v);
        emit_psh(n, "max", &s);
    }

    /* Seeded random combinations. */
    static const int pick[] = { 0, 1, 2, 3, 4, 5, 6, 7, 0x0f, 0x10 };
    for (int v = 0; v < 32; v++) {
        s = psh_default();
        int m[4];
        m[0] = 1 + rnd(2);
        for (int i = 1; i < 4; i++) {
            m[i] = pick[rnd(10)];
        }
        set_modes(&s, m);
        int dm = rnd(5), in2 = rnd(2), in3 = rnd(3);
        s.other_stage_input = STAGE_CTL(dm, in2, in3);
        int stages = 1 + rnd(8);
        int flags = 0;
        flags |= rnd(2) ? CC_UNIQUE_C0 : 0;
        flags |= rnd(2) ? CC_UNIQUE_C1 : 0;
        flags |= rnd(2) ? CC_MUX_MSB : 0;
        random_combiners(&s, stages, flags);
        if (rnd(2)) {
            full_final_combiner(&s);
        }
        fix_dims(&s);
        s.alpha_test = rnd(2);
        s.alpha_func = rnd(8);
        s.smooth_shading = rnd(4) != 0;
        s.z_perspective = rnd(2);
        s.depth_format = rnd(4);
        s.window_clip_exclusive = rnd(2);
        snprintf(n, sizeof(n), "ps_random%02d", v);
        emit_psh(n, "ps-random", &s);
    }
}

/* ----------------------------------------------------------- geometry ---- */

static void gen_geom(void)
{
    static const char *pm[] = { "invalid", "points", "lines", "lineloop",
                                "linestrip", "triangles", "tristrip", "trifan",
                                "quads", "quadstrip", "polygon" };
    static const char *poly[] = { "fill", "point", "line" };
    char n[96];
    for (int p = PRIM_TYPE_POINTS; p <= PRIM_TYPE_POLYGON; p++) {
        for (int m = POLY_MODE_FILL; m <= POLY_MODE_LINE; m++) {
            for (int v = 0; v < 4; v++) {
                GeomState g;
                memset(&g, 0, sizeof(g));
                g.primitive_mode = p;
                g.polygon_front_mode = g.polygon_back_mode = m;
                g.smooth_shading = v & 1;
                g.first_vertex_is_provoking = v & 2;
                g.z_perspective = v & 1;
                if (p == PRIM_TYPE_POLYGON && m == POLY_MODE_POINT) {
                    continue; /* xemu asserts: unsupported */
                }
                if (!pgraph_glsl_need_geom(&g)) {
                    continue;
                }
                MString *code = pgraph_glsl_gen_geom(
                    &g, (GenGeomGlslOptions){ .vulkan = true });
                if (!code) {
                    continue;
                }
                snprintf(n, sizeof(n), "gs_%s_%s_v%d", pm[p], poly[m], v);
                emit(n, "geom", "geometry", g.smooth_shading, code);
            }
        }
    }
}

int main(int argc, char **argv)
{
    if (argc != 2) {
        fprintf(stderr, "usage: %s <outdir>\n", argv[0]);
        return 2;
    }
    outdir = argv[1];
    char path[1024];
    snprintf(path, sizeof(path), "%s/manifest.json", outdir);
    manifest = fopen(path, "w");
    if (!manifest) {
        perror(path);
        return 1;
    }
    fputs("[\n", manifest);
    gen_vsh_ff();
    gen_vsh_prog();
    gen_psh();
    gen_geom();
    fputs("\n]\n", manifest);
    fclose(manifest);
    fprintf(stderr, "generated %d shaders\n", count);
    return 0;
}
