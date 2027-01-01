/*
 * G-GEOM reference: generates synthetic scenes, renders each one with xemu's
 * own generated vertex, geometry and pixel shaders in native OpenGL, and
 * writes the scenes plus the reference pixels for the WebGPU side.
 *
 * No game data: every vertex comes from a fixed-seed PRNG.
 *
 * usage: ref <outdir>
 */
#define GL_SILENCE_DEPRECATION
#define main spike_c_main
#include "../c/harness/gen.c"
#undef main
#include <OpenGL/OpenGL.h>
#include <OpenGL/gl3.h>
#include <math.h>

/* xemu's own probe for the vertex order that geometry shaders receive. */
#define g_malloc malloc
#define g_free free
#include "gpuprops.inc"

enum { W = 640, H = 480, MAXV = 4096 };
enum Vs { VS_MATRIX, VS_FIXED, VS_PASS };

typedef struct { float pos[4], diffuse[4], specular[4], tex[4]; } Vertex;
typedef struct { int first, count; } Draw;

typedef struct {
    char name[96];
    const char *group;
    int prim, poly, vs, point_size;
    bool smooth, first, zpersp, d16, offset, indexed, second_ps, less;
    Vertex v[MAXV];
    uint32_t idx[MAXV];
    Draw draws[256];
    int nv, ndraws;
    float near_w, rows[4][4], rot[3][3];
} Scene;

static uint32_t seed = 0x1badb002;
static uint32_t u32(void)
{
    seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5;
    return seed;
}
static float uni(float a, float b) { return a + (b - a) * (u32() >> 8) / 16777216.0f; }

static float zmax(const Scene *s) { return s->d16 ? 65535.0f : 16777215.0f; }

/* ------------------------------------------------------- scene set-up ---- */

/* Object space is a rotated eye space, so the matrix has no zero entries. */
static void set_camera(Scene *s)
{
    float a = uni(0.3f, 1.2f), b = uni(0.3f, 1.2f);
    float ca = cosf(a), sa = sinf(a), cb = cosf(b), sb = sinf(b);
    float r[3][3] = { { ca, -sa, 0 }, { sa * cb, ca * cb, -sb }, { sa * sb, ca * sb, cb } };
    memcpy(s->rot, r, sizeof(r));
    s->near_w = s->d16 ? 150.0f : 5000.0f;
    float eye[4][4] = {
        { 500, 0, 0, 0 }, { 0, 500, 0, 0 },
        { 0, 0, zmax(s), -zmax(s) * s->near_w }, { 0, 0, 1, 0 },
    };
    for (int i = 0; i < 4; i++) {
        for (int j = 0; j < 3; j++) {
            s->rows[i][j] = eye[i][0] * r[0][j] + eye[i][1] * r[1][j] + eye[i][2] * r[2][j];
        }
        s->rows[i][3] = eye[i][3];
    }
}

static float rand_w(const Scene *s)
{
    return s->d16 ? uni(300, 40000) : uni(1e4f, 1e7f);
}

/* Adds the vertex that lands on screen position (x, y) with the given w. */
static void vertex(Scene *s, float x, float y, float w)
{
    assert(s->nv < MAXV);
    Vertex *v = &s->v[s->nv++];
    if (s->vs == VS_PASS) {
        v->pos[0] = x; v->pos[1] = y; v->pos[3] = w;
        v->pos[2] = zmax(s) * uni(0.1f, 0.9f);
    } else {
        float e[3] = { (x - 320) * w / 500, (y - 240) * w / 500, w };
        for (int j = 0; j < 3; j++) {
            v->pos[j] = s->rot[0][j] * e[0] + s->rot[1][j] * e[1] + s->rot[2][j] * e[2];
        }
        v->pos[3] = 1;
    }
    for (int i = 0; i < 4; i++) {
        v->diffuse[i] = i == 3 ? 1 : uni(0.1f, 0.9f);
        v->specular[i] = i == 3 ? 1 : uni(0, 0.3f);
        v->tex[i] = uni(0.1f, 1);
    }
}

static void begin(Scene *s) { s->draws[s->ndraws].first = s->nv; }
static void end(Scene *s)
{
    Draw *d = &s->draws[s->ndraws++];
    d->count = s->nv - d->first;
}

static const char *prim_name[] = {
    [PRIM_TYPE_POINTS] = "points", [PRIM_TYPE_LINES] = "lines",
    [PRIM_TYPE_LINE_LOOP] = "line_loop", [PRIM_TYPE_LINE_STRIP] = "line_strip",
    [PRIM_TYPE_TRIANGLES] = "triangles", [PRIM_TYPE_TRIANGLE_STRIP] = "triangle_strip",
    [PRIM_TYPE_TRIANGLE_FAN] = "triangle_fan", [PRIM_TYPE_QUADS] = "quads",
    [PRIM_TYPE_QUAD_STRIP] = "quad_strip", [PRIM_TYPE_POLYGON] = "polygon",
};

static void ring(Scene *s, float cx, float cy, float r, int n, float w)
{
    float a0 = uni(0, 6.28f), dir = u32() & 1 ? 1 : -1;
    for (int i = 0; i < n; i++) {
        float a = a0 + dir * (i + uni(-0.3f, 0.3f)) * 6.2831853f / n;
        vertex(s, cx + r * cosf(a), cy + r * sinf(a), w * uni(0.5f, 2));
    }
}

/* Primitives in separate cells, so only shared edges can contend. */
static void fill_grid(Scene *s)
{
    switch (s->prim) {
    case PRIM_TYPE_TRIANGLE_STRIP: case PRIM_TYPE_QUAD_STRIP: case PRIM_TYPE_LINE_STRIP:
        for (int row = 0; row < 5; row++) {
            float w = rand_w(s);
            begin(s);
            for (int i = 0; i < 20; i++) {
                float x = 12 + (i / 2) * 66 + uni(-12, 12) + (s->prim != PRIM_TYPE_QUAD_STRIP && (i & 1)) * 30;
                vertex(s, x, 12 + row * 94 + (i & 1) * 60 + uni(0, 18), w * uni(0.6f, 1.6f));
            }
            end(s);
        }
        break;
    default: {
        bool list = s->prim == PRIM_TYPE_TRIANGLES || s->prim == PRIM_TYPE_QUADS ||
                    s->prim == PRIM_TYPE_LINES || s->prim == PRIM_TYPE_POINTS;
        int n = s->prim == PRIM_TYPE_TRIANGLES ? 3 : s->prim == PRIM_TYPE_QUADS ? 4 :
                s->prim == PRIM_TYPE_LINES ? 2 : 7;
        if (list) begin(s);
        for (int c = 0; c < 48; c++) {
            float cx = 40 + (c % 8) * 80 + uni(-3, 3), cy = 40 + (c / 8) * 80 + uni(-3, 3);
            float w = rand_w(s);
            if (!list) begin(s);
            if (s->prim == PRIM_TYPE_TRIANGLE_FAN) {
                vertex(s, cx + uni(-6, 6), cy + uni(-6, 6), w);
            }
            ring(s, cx, cy, uni(12, 36), n, w);
            if (!list) end(s);
        }
        if (list) end(s);
    } }
}

/* Large overlapping primitives, several crossing the eye plane. */
static void fill_clip(Scene *s)
{
    int per = s->prim == PRIM_TYPE_TRIANGLES ? 3 : 4;
    begin(s);
    for (int p = 0; p < 24; p++) {
        float w = rand_w(s);
        float a0 = uni(0, 6.28f), cx = uni(-100, 740), cy = uni(-100, 580), r = uni(100, 900);
        int behind = p % 3 == 0 ? (int)(u32() % per) : -1;
        for (int i = 0; i < per; i++) {
            float a = a0 + i * 6.2831853f / per;
            vertex(s, cx + r * cosf(a), cy + r * sinf(a),
                   w * uni(0.3f, 3) * (i == behind ? -0.5f : 1));
        }
    }
    end(s);
}

/* Large triangles at random depths; drawn with LESS, then again with EQUAL. */
static void fill_overlap(Scene *s)
{
    int per = s->prim == PRIM_TYPE_TRIANGLES ? 3 : 4;
    begin(s);
    for (int p = 0; p < 60; p++) {
        ring(s, uni(80, 560), uni(80, 400), uni(60, 300), per, rand_w(s));
    }
    end(s);
}

/* Two corners share a screen position; w may have opposite signs. */
static void fill_coincident(Scene *s)
{
    int per = s->prim == PRIM_TYPE_TRIANGLES ? 3 : 4;
    begin(s);
    for (int c = 0; c < 48; c++) {
        float cx = 40 + (c % 8) * 80, cy = 40 + (c / 8) * 80, w = rand_w(s);
        int at = s->nv;
        for (int i = 0; i < per; i++) {
            float a = i * 6.2831853f / per + 0.3f;
            vertex(s, cx + 30 * cosf(a), cy + 30 * sinf(a), w * uni(0.5f, 2));
        }
        if (c % 4) { /* every fourth primitive stays ordinary */
            int i = u32() % per, j = (i + 1 + u32() % (per - 1)) % per;
            s->v[at + j].pos[0] = s->v[at + i].pos[0];
            s->v[at + j].pos[1] = s->v[at + i].pos[1];
            if (c % 4 >= 2) s->v[at + j].pos[3] *= -1;
        }
    }
    end(s);
}

/* -------------------------------------------------------- shader state ---- */

#define MUX_R 1
#define MUX_V 2
#define MUX_C 3
#define SWZ_X { 0, 0, 0, 0 }

static void mov_attr(VshState *s, int attr, int out)
{
    Src v = { MUX_V, 0, 0, SWZ_ID };
    Ins in = { .mac = MAC_MOV, .a = v, .b = v, .c = v, .v = attr,
               .o_mask = 15, .o_addr = out, .o_mux = OMUX_MAC };
    encode(s, &in);
}

/* The usual shape of a game's transform: 4 x DP4, RCC, MAD with the offset. */
static void matrix_program(VshState *s, int extra)
{
    Src r0 = { MUX_R, 0, 0, SWZ_ID }, r1x = { MUX_R, 1, 0, SWZ_X };
    Src v = { MUX_V, 0, 0, SWZ_ID }, c = { MUX_C, 0, 0, SWZ_ID };
    Src r3 = { MUX_R, 3, 0, SWZ_ID };
    for (int i = 0; i < 4; i++) {
        Ins dp = { .mac = MAC_DP4, .a = v, .b = c, .c = r0, .v = 0, .cidx = 96 + i,
                   .mac_mask = 8 >> i, .out_r = 0, .o_mask = i == 3 ? 1 : 0,
                   .o_addr = 0, .o_mux = OMUX_MAC };
        encode(s, &dp);
    }
    Src r0w = { MUX_R, 0, 0, { 3, 3, 3, 3 } };
    Ins rcc = { .ilu = ILU_RCC, .a = r0, .b = r0, .c = r0w, .ilu_mask = 15, .out_r = 1 };
    encode(s, &rcc);
    Ins mad = { .mac = MAC_MAD, .a = r0, .b = r1x, .c = c, .cidx = 100,
                .o_mask = 14, .o_addr = 0, .o_mux = OMUX_MAC };
    encode(s, &mad);
    for (int i = 0; i < extra; i++) { /* dependent chain, kept alive through oT1 */
        Ins m = { .mac = MAC_MAD, .a = i ? r3 : v, .b = c, .c = v, .v = 9, .cidx = 104 + i,
                  .mac_mask = 15, .out_r = 3 };
        encode(s, &m);
    }
    if (extra) {
        Ins m = { .mac = MAC_MOV, .a = r3, .b = r3, .c = r3, .o_mask = 15, .o_addr = 10,
                  .o_mux = OMUX_MAC };
        encode(s, &m);
    }
}

static VshState scene_vsh(const Scene *s)
{
    VshState v = s->vs == VS_FIXED ? vsh_default() : prog_default();
    v.specular_enable = true;
    v.smooth_shading = s->smooth;
    v.z_perspective = s->zpersp;
    v.point_size = s->point_size;
    if (s->vs != VS_FIXED) {
        if (s->vs == VS_MATRIX) matrix_program(&v, 0);
        else mov_attr(&v, 0, 0);
        mov_attr(&v, 3, 3);
        mov_attr(&v, 4, 4);
        mov_attr(&v, 9, 9);
        finish(&v);
    }
    return v;
}

static PshState scene_psh(const Scene *s, bool second)
{
    PshState p = psh_default();
    uint32_t one = cin(0, 0, 0x20), one_a = cin(0, 0x10, 0x20);
    p.smooth_shading = s->smooth;
    p.z_perspective = s->zpersp;
    p.depth_format = s->d16 ? DEPTH_FORMAT_D16 : DEPTH_FORMAT_D24;
    if (!second) { /* r0 = v0 */
        p.rgb_inputs[0] = pack4(cin(4, 0, 0), one, 0, 0);
        p.alpha_inputs[0] = pack4(cin(4, 0x10, 0), one_a, 0, 0);
    } else { /* r0 = v0 * t0 + v1, then r0 = r0 * c0 + r0 */
        p.shader_stage_program = PS_TEXTUREMODES_PASSTHRU;
        p.combiner_control = 2;
        p.rgb_inputs[0] = pack4(cin(4, 0, 0), cin(8, 0, 0), cin(5, 0, 0), one);
        p.alpha_inputs[0] = pack4(cin(4, 0x10, 0), one_a, 0, 0);
        p.rgb_outputs[0] = 12 << 8;
        p.rgb_inputs[1] = pack4(cin(12, 0, 0), cin(1, 0, 0), cin(12, 0, 0), one);
        p.alpha_inputs[1] = pack4(cin(12, 0x10, 0), one_a, 0, 0);
        p.rgb_outputs[1] = 12 << 8;
        p.alpha_outputs[1] = 12 << 4;
    }
    return p;
}

/* ------------------------------------------------------------ uniforms ---- */

typedef struct { const char *name; char type; int comps, count; union { float f[768]; int i[768]; }; } Uni;
static Uni unis[32];
static int nunis;

static Uni *uni_add(const char *name, char type, int comps, int count)
{
    Uni *u = &unis[nunis++];
    memset(u, 0, sizeof(*u));
    u->name = name; u->type = type; u->comps = comps; u->count = count;
    return u;
}

static void set_uniforms(const Scene *s)
{
    nunis = 0;
    Uni *c = uni_add("c", 'f', 4, 192);
    for (int i = 0; i < 192 * 4; i++) c->f[i] = 0.25f + (i % 7) * 0.05f;
    memcpy(&c->f[96 * 4], s->rows, sizeof(s->rows));
    memcpy(&c->f[NV_IGRAPH_XF_XFCTX_CMAT0 * 4], s->rows, sizeof(s->rows));
    for (int i = 0; i < 16; i++) {
        c->f[NV_IGRAPH_XF_XFCTX_MMAT0 * 4 + i] = i % 5 == 0;
        c->f[NV_IGRAPH_XF_XFCTX_IMMAT0 * 4 + i] = i % 5 == 0;
    }
    float off[4] = { 320, 240, 0, 0 };
    memcpy(&c->f[100 * 4], off, 16);
    memcpy(&c->f[NV_IGRAPH_XF_XFCTX_VPOFF * 4], off, 16);
    Uni *u = uni_add("clipRange", 'f', 4, 1);
    u->f[1] = u->f[3] = zmax(s);
    u = uni_add("surfaceSize", 'f', 2, 1);
    u->f[0] = W; u->f[1] = H;
    u = uni_add("clipRegion", 'i', 4, 8);
    for (int i = 0; i < 8; i++) { u->i[i * 4 + 2] = W; u->i[i * 4 + 3] = H; }
    u = uni_add("surfaceScale", 'i', 2, 1);
    u->i[0] = u->i[1] = 1;
    u = uni_add("consts", 'f', 4, 18);
    for (int i = 0; i < 72; i++) u->f[i] = 0.1f + (i % 5) * 0.1f;
    u = uni_add("depthOffset", 'f', 1, 1);
    u->f[0] = s->offset ? 37 : 0;
    u = uni_add("depthFactor", 'f', 1, 1);
    u->f[0] = s->offset ? 1.5f : 0;
}

/* ------------------------------------------------------------------ GL ---- */

static GLuint shader(GLenum type, MString *code)
{
    return compile_shader(type, mstring_get_str(code));
}

static GLenum gl_prim(const Scene *s)
{
    switch (s->prim) {
    case PRIM_TYPE_POINTS: return GL_POINTS;
    case PRIM_TYPE_LINES: return GL_LINES;
    case PRIM_TYPE_LINE_LOOP: return GL_LINE_LOOP;
    case PRIM_TYPE_LINE_STRIP: return GL_LINE_STRIP;
    case PRIM_TYPE_TRIANGLES: return GL_TRIANGLES;
    case PRIM_TYPE_TRIANGLE_STRIP: return GL_TRIANGLE_STRIP;
    case PRIM_TYPE_TRIANGLE_FAN: return GL_TRIANGLE_FAN;
    case PRIM_TYPE_QUADS: return GL_LINES_ADJACENCY;
    case PRIM_TYPE_QUAD_STRIP: return GL_LINE_STRIP_ADJACENCY;
    default: return s->poly == POLY_MODE_LINE ? GL_LINE_LOOP : GL_TRIANGLE_FAN;
    }
}

static void load_uniforms(GLuint prog)
{
    glUseProgram(prog);
    for (int i = 0; i < nunis; i++) {
        Uni *u = &unis[i];
        GLint loc = glGetUniformLocation(prog, u->name);
        if (loc < 0) continue;
        if (u->type == 'i' && u->comps == 4) glUniform4iv(loc, u->count, u->i);
        else if (u->type == 'i') glUniform2iv(loc, u->count, u->i);
        else if (u->comps == 4) glUniform4fv(loc, u->count, u->f);
        else if (u->comps == 2) glUniform2fv(loc, u->count, u->f);
        else glUniform1fv(loc, u->count, u->f);
    }
}

static GLuint link_program(const Scene *s, bool second)
{
    GeomState g = { s->prim, s->poly, s->poly, s->smooth, s->first, s->zpersp, 0, 0 };
    const GPUProperties *p = &pgraph_gl_gpu_properties;
    if (s->prim == PRIM_TYPE_TRIANGLES) g.tri_rot0 = g.tri_rot1 = p->geom_shader_winding.tri;
    if (s->prim == PRIM_TYPE_TRIANGLE_STRIP) {
        g.tri_rot0 = p->geom_shader_winding.tri_strip0;
        g.tri_rot1 = p->geom_shader_winding.tri_strip1;
    }
    if (s->prim == PRIM_TYPE_TRIANGLE_FAN || s->prim == PRIM_TYPE_POLYGON) {
        g.tri_rot0 = g.tri_rot1 = p->geom_shader_winding.tri_fan;
    }
    bool geom = pgraph_glsl_need_geom(&g);
    VshState v = scene_vsh(s);
    PshState f = scene_psh(s, second);
    GLuint prog = glCreateProgram();
    glAttachShader(prog, shader(GL_VERTEX_SHADER, pgraph_glsl_gen_vsh(&v, (GenVshGlslOptions){ .prefix_outputs = geom })));
    if (geom) glAttachShader(prog, shader(GL_GEOMETRY_SHADER, pgraph_glsl_gen_geom(&g, (GenGeomGlslOptions){ 0 })));
    glAttachShader(prog, shader(GL_FRAGMENT_SHADER, pgraph_glsl_gen_psh(&f, (GenPshGlslOptions){ 0 })));
    glLinkProgram(prog);
    GLint ok;
    glGetProgramiv(prog, GL_LINK_STATUS, &ok);
    if (!ok) {
        char log[4096];
        glGetProgramInfoLog(prog, sizeof(log), NULL, log);
        fprintf(stderr, "%s: link failed: %s\n", s->name, log);
        exit(1);
    }
    load_uniforms(prog);
    return prog;
}

static void draw(const Scene *s)
{
    for (int i = 0; i < s->ndraws; i++) {
        const Draw *d = &s->draws[i];
        if (s->indexed) glDrawElements(gl_prim(s), d->count, GL_UNSIGNED_INT, (void *)(uintptr_t)(d->first * 4));
        else glDrawArrays(gl_prim(s), d->first, d->count);
    }
}

static void write_file(const char *name, const char *ext, const void *data, size_t n)
{
    char path[1024];
    snprintf(path, sizeof(path), "%s/%s.%s", outdir, name, ext);
    FILE *f = fopen(path, "wb");
    if (!f || fwrite(data, 1, n, f) != n) { perror(path); exit(1); }
    fclose(f);
}

static void write_text(const char *name, const char *ext, MString *m)
{
    write_file(name, ext, mstring_get_str(m), mstring_get_length(m));
    mstring_unref(m);
}

static void read_target(const Scene *s, const char *color_ext, const char *depth_ext)
{
    static uint8_t rgba[W * H * 4];
    static uint32_t depth[W * H];
    static uint16_t d16[W * H];
    glPixelStorei(GL_PACK_ALIGNMENT, 1);
    glReadPixels(0, 0, W, H, GL_RGBA, GL_UNSIGNED_BYTE, rgba);
    write_file(s->name, color_ext, rgba, sizeof(rgba));
    if (!depth_ext) return;
    if (s->d16) {
        glReadPixels(0, 0, W, H, GL_DEPTH_COMPONENT, GL_UNSIGNED_SHORT, d16);
        for (int i = 0; i < W * H; i++) depth[i] = d16[i];
    } else {
        glReadPixels(0, 0, W, H, GL_DEPTH_STENCIL, GL_UNSIGNED_INT_24_8, depth);
        for (int i = 0; i < W * H; i++) depth[i] >>= 8;
    }
    write_file(s->name, depth_ext, depth, sizeof(depth));
}

/* OpenGL's own vertex shader outputs, to tell vertex from assembly differences. */
static void capture_vertices(const Scene *s)
{
    static float out[MAXV * 8];
    static GLuint buf;
    VshState v = scene_vsh(s);
    GLuint prog = glCreateProgram();
    glAttachShader(prog, shader(GL_VERTEX_SHADER, pgraph_glsl_gen_vsh(&v, (GenVshGlslOptions){ 0 })));
    const char *names[] = { "gl_Position", "vtxPos0" };
    glTransformFeedbackVaryings(prog, 2, names, GL_INTERLEAVED_ATTRIBS);
    glLinkProgram(prog);
    load_uniforms(prog);
    if (!buf) glGenBuffers(1, &buf);
    glBindBufferBase(GL_TRANSFORM_FEEDBACK_BUFFER, 0, buf);
    glBufferData(GL_TRANSFORM_FEEDBACK_BUFFER, s->nv * 32, NULL, GL_STREAM_READ);
    glEnable(GL_RASTERIZER_DISCARD);
    glBeginTransformFeedback(GL_POINTS);
    glDrawArrays(GL_POINTS, 0, s->nv);
    glEndTransformFeedback();
    glDisable(GL_RASTERIZER_DISCARD);
    glGetBufferSubData(GL_TRANSFORM_FEEDBACK_BUFFER, 0, s->nv * 32, out);
    write_file(s->name, "xfb", out, s->nv * 32);
    glDeleteProgram(prog);
}

static void render(const Scene *s)
{
    static GLuint fbo, tex[3], vao, vbo, ebo;
    if (!fbo) {
        glGenFramebuffers(1, &fbo);
        glGenTextures(3, tex);
        glGenVertexArrays(1, &vao);
        glGenBuffers(1, &vbo);
        glGenBuffers(1, &ebo);
        glBindTexture(GL_TEXTURE_2D, tex[0]);
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, W, H, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
        glBindTexture(GL_TEXTURE_2D, tex[1]);
        glTexImage2D(GL_TEXTURE_2D, 0, GL_DEPTH_COMPONENT16, W, H, 0, GL_DEPTH_COMPONENT, GL_UNSIGNED_SHORT, NULL);
        glBindTexture(GL_TEXTURE_2D, tex[2]);
        glTexImage2D(GL_TEXTURE_2D, 0, GL_DEPTH24_STENCIL8, W, H, 0, GL_DEPTH_STENCIL, GL_UNSIGNED_INT_24_8, NULL);
    }
    glBindFramebuffer(GL_FRAMEBUFFER, fbo);
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex[0], 0);
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_DEPTH_STENCIL_ATTACHMENT, GL_TEXTURE_2D, s->d16 ? 0 : tex[2], 0);
    if (s->d16) glFramebufferTexture2D(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, GL_TEXTURE_2D, tex[1], 0);
    assert(glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE);

    glBindVertexArray(vao);
    glBindBuffer(GL_ARRAY_BUFFER, vbo);
    glBufferData(GL_ARRAY_BUFFER, s->nv * sizeof(Vertex), s->v, GL_STREAM_DRAW);
    static const int attr[] = { 0, 3, 4, 9 };
    for (int i = 0; i < 16; i++) glVertexAttrib4f(i, 0, 0, 0, 1);
    for (int i = 0; i < 4; i++) {
        glEnableVertexAttribArray(attr[i]);
        glVertexAttribPointer(attr[i], 4, GL_FLOAT, GL_FALSE, sizeof(Vertex), (void *)(uintptr_t)(i * 16));
    }
    glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, ebo);
    glBufferData(GL_ELEMENT_ARRAY_BUFFER, s->nv * 4, s->idx, GL_STREAM_DRAW);

    /* The state pgraph_gl_draw_begin() sets. */
    glViewport(0, 0, W, H);
    glDisable(GL_CULL_FACE);
    glDisable(GL_BLEND);
    glDisable(GL_DITHER);
    glEnable(GL_DEPTH_TEST);
    glEnable(GL_DEPTH_CLAMP);
    glEnable(GL_PROGRAM_POINT_SIZE);
    glProvokingVertex(GL_FIRST_VERTEX_CONVENTION);
    glLineWidth(1);

    capture_vertices(s);
    GLuint p1 = link_program(s, s->second_ps), p2 = link_program(s, !s->second_ps);
    glDepthMask(GL_TRUE);
    glColorMask(1, 1, 1, 1);
    glClearColor(0, 0, 0, 0);
    glClearDepth(1);
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glDepthFunc(s->less ? GL_LESS : GL_ALWAYS);
    glUseProgram(p1);
    draw(s);
    read_target(s, "color", "depth");
    /* Second pass, to learn whether xemu itself passes EQUAL here. */
    glClear(GL_COLOR_BUFFER_BIT);
    glDepthMask(GL_FALSE);
    glDepthFunc(GL_EQUAL);
    glUseProgram(p2);
    draw(s);
    read_target(s, "equal", NULL);
    glDeleteProgram(p1);
    glDeleteProgram(p2);
    check_gl_error(s->name);
}

/* -------------------------------------------------------------- output ---- */

static void json_uniforms(FILE *f)
{
    for (int i = 0; i < nunis; i++) {
        Uni *u = &unis[i];
        fprintf(f, "%s\"%s\":[", i ? "," : "", u->name);
        for (int k = 0; k < u->comps * u->count; k++) {
            if (u->type == 'i') fprintf(f, "%s%d", k ? "," : "", u->i[k]);
            else fprintf(f, "%s%.9g", k ? "," : "", u->f[k]);
        }
        fputc(']', f);
    }
}

static void export(const Scene *s)
{
    VshState v = scene_vsh(s);
    PshState f1 = scene_psh(s, s->second_ps), f2 = scene_psh(s, !s->second_ps);
    GenPshGlslOptions po = { .vulkan = true, .ubo_binding = 1, .tex_binding = 2 };
    write_text(s->name, "vert", pgraph_glsl_gen_vsh(&v, (GenVshGlslOptions){ .vulkan = true }));
    write_text(s->name, "frag", pgraph_glsl_gen_psh(&f1, po));
    write_text(s->name, "frag2", pgraph_glsl_gen_psh(&f2, po));
    write_file(s->name, "vtx", s->v, s->nv * sizeof(Vertex));
    write_file(s->name, "idx", s->idx, s->nv * 4);
    static const char *poly[] = { [POLY_MODE_FILL] = "fill", [POLY_MODE_LINE] = "line", [POLY_MODE_POINT] = "point" };
    fprintf(manifest,
            "%s{\"name\":\"%s\",\"group\":\"%s\",\"prim\":\"%s\",\"poly\":\"%s\",\"smooth\":%s,\"first\":%s,"
            "\"zpersp\":%s,\"d16\":%s,\"offset\":%s,\"indexed\":%s,\"less\":%s,\"vs\":%d,\"pointSize\":%d,\"draws\":[",
            count++ ? ",\n" : "", s->name, s->group, prim_name[s->prim], poly[s->poly],
            s->smooth ? "true" : "false", s->first ? "true" : "false", s->zpersp ? "true" : "false",
            s->d16 ? "true" : "false", s->offset ? "true" : "false", s->indexed ? "true" : "false",
            s->less ? "true" : "false", s->vs, s->point_size);
    for (int i = 0; i < s->ndraws; i++) {
        fprintf(manifest, "%s[%d,%d]", i ? "," : "", s->draws[i].first, s->draws[i].count);
    }
    fputs("],\"uniforms\":{", manifest);
    json_uniforms(manifest);
    fputs("}}", manifest);
}

static Scene sc; /* large, so static */

static void reset(const char *group, int prim, int poly)
{
    memset(&sc, 0, sizeof(sc));
    sc.group = group; sc.prim = prim; sc.poly = poly;
    sc.smooth = true; sc.zpersp = true; sc.point_size = 1;
}

static void run(void (*fill)(Scene *))
{
    set_camera(&sc);
    fill(&sc);
    for (int i = 0; i < sc.nv; i++) sc.idx[i] = i;
    if (sc.indexed) { /* shuffle storage, so the index buffer matters */
        for (int i = sc.nv - 1; i > 0; i--) {
            int j = u32() % (i + 1);
            uint32_t t = sc.idx[i]; sc.idx[i] = sc.idx[j]; sc.idx[j] = t;
        }
        static Vertex tmp[MAXV];
        memcpy(tmp, sc.v, sizeof(tmp));
        for (int i = 0; i < sc.nv; i++) sc.v[sc.idx[i]] = tmp[i];
    }
    snprintf(sc.name, sizeof(sc.name), "%03d_%s_%s_%s%s_%s%s%s", count, sc.group, prim_name[sc.prim],
             sc.poly == POLY_MODE_FILL ? "fill" : sc.poly == POLY_MODE_LINE ? "line" : "point",
             sc.smooth ? "_smooth" : sc.first ? "_flat_first" : "_flat_last",
             sc.zpersp ? "w" : "z", sc.d16 ? "16" : "24", sc.offset ? "_offset" : "");
    set_uniforms(&sc);
    render(&sc);
    export(&sc);
}

/* Two heavier programs for the timing run. */
static void export_perf(void)
{
    reset("perf", PRIM_TYPE_TRIANGLES, POLY_MODE_FILL);
    set_camera(&sc);
    set_uniforms(&sc);
    VshState v = prog_default();
    matrix_program(&v, 50);
    mov_attr(&v, 3, 3); mov_attr(&v, 4, 4); mov_attr(&v, 9, 9);
    finish(&v);
    write_text("perf_program", "vert", pgraph_glsl_gen_vsh(&v, (GenVshGlslOptions){ .vulkan = true }));
    v = vsh_default();
    v.specular_enable = true;
    v.fixed_function.lighting = true;
    v.fixed_function.normalization = true;
    for (int i = 0; i < 3; i++) v.fixed_function.light[i] = i == 2 ? LIGHT_LOCAL : LIGHT_INFINITE;
    write_text("perf_fixed", "vert", pgraph_glsl_gen_vsh(&v, (GenVshGlslOptions){ .vulkan = true }));
    PshState p = scene_psh(&sc, true);
    write_text("perf", "frag", pgraph_glsl_gen_psh(&p, (GenPshGlslOptions){ .vulkan = true, .ubo_binding = 1, .tex_binding = 2 }));
}

int main(int argc, char **argv)
{
    if (argc != 2) { fprintf(stderr, "usage: %s <outdir>\n", argv[0]); return 2; }
    outdir = argv[1];

    CGLPixelFormatAttribute pfa[] = { kCGLPFAOpenGLProfile, (CGLPixelFormatAttribute)kCGLOGLPVersion_GL4_Core,
                                      kCGLPFAAccelerated, (CGLPixelFormatAttribute)0 };
    CGLPixelFormatObj pf; GLint n; CGLContextObj ctx;
    if (CGLChoosePixelFormat(pfa, &pf, &n) || !pf || CGLCreateContext(pf, NULL, &ctx)) {
        fprintf(stderr, "no OpenGL 4.1 context\n");
        return 1;
    }
    CGLSetCurrentContext(ctx);
    pgraph_gl_determine_gpu_properties();

    char path[1024];
    snprintf(path, sizeof(path), "%s/manifest.json", outdir);
    manifest = fopen(path, "w");
    fprintf(manifest, "{\"renderer\":\"%s\",\"version\":\"%s\",\"scenes\":[\n", glGetString(GL_RENDERER), glGetString(GL_VERSION));

    static const int polys[] = { POLY_MODE_FILL, POLY_MODE_LINE, POLY_MODE_POINT };
    for (int prim = PRIM_TYPE_TRIANGLES; prim <= PRIM_TYPE_POLYGON; prim++) {
        for (int pm = 0; pm < 3; pm++) {
            if (prim == PRIM_TYPE_POLYGON && pm == 2) continue; /* xemu: unsupported */
            for (int shade = 0; shade < 3; shade++) {
                for (int z = 0; z < 4; z++) {
                    reset("grid", prim, polys[pm]);
                    sc.smooth = shade == 0; sc.first = shade == 1;
                    sc.zpersp = z & 1; sc.d16 = z & 2;
                    sc.vs = u32() & 1 ? VS_FIXED : VS_MATRIX;
                    sc.offset = u32() & 1;
                    sc.indexed = u32() % 3 == 0;
                    sc.second_ps = sc.smooth && (u32() & 1);
                    sc.point_size = pm == 2 && (z & 1) ? 4 : 1;
                    run(fill_grid);
                }
            }
        }
    }
    for (int prim = PRIM_TYPE_POINTS; prim <= PRIM_TYPE_LINE_STRIP; prim++) {
        for (int k = 0; k < 6; k++) {
            reset("grid", prim, POLY_MODE_FILL);
            sc.smooth = k < 2; sc.first = k & 1; sc.zpersp = k & 1; sc.d16 = k & 2;
            sc.point_size = prim == PRIM_TYPE_POINTS && k > 2 ? 4 : 1;
            run(fill_grid);
        }
    }
    for (int k = 0; k < 16; k++) {
        static void (*const fills[])(Scene *) = { fill_clip, fill_overlap };
        for (int g = 0; g < 2; g++) {
            reset(g ? "overlap" : "clip", k & 1 ? PRIM_TYPE_QUADS : PRIM_TYPE_TRIANGLES, POLY_MODE_FILL);
            sc.zpersp = k & 2; sc.d16 = k & 4; sc.offset = k & 8; sc.less = g;
            sc.vs = u32() & 1 ? VS_FIXED : VS_MATRIX;
            run(fills[g]);
        }
    }
    for (int k = 0; k < 8; k++) {
        reset("coincident", k & 1 ? PRIM_TYPE_QUADS : PRIM_TYPE_TRIANGLES, POLY_MODE_FILL);
        sc.vs = VS_PASS; sc.zpersp = k & 2; sc.d16 = k & 4;
        run(fill_coincident);
    }
    fputs("\n],\"perfUniforms\":{", manifest);
    export_perf();
    json_uniforms(manifest);
    fputs("}}\n", manifest);
    fclose(manifest);
    fprintf(stderr, "%d scenes on %s\n", count, glGetString(GL_RENDERER));
    return 0;
}
