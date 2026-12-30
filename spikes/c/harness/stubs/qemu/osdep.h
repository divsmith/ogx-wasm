/* Minimal host stub of QEMU's osdep.h, only what pgraph/glsl/ needs. */
#ifndef STUB_QEMU_OSDEP_H
#define STUB_QEMU_OSDEP_H
#include <assert.h>
#include <math.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <float.h>

#define ARRAY_SIZE(x) (sizeof(x) / sizeof((x)[0]))
#ifndef MAX
#define MAX(a, b) ((a) > (b) ? (a) : (b))
#define MIN(a, b) ((a) < (b) ? (a) : (b))
#endif
#define tostring(s) #s
#define stringify(s) tostring(s)
#define QEMU_BUILD_BUG_MSG(x, msg) _Static_assert(!(x), msg)

static inline int ctz32(uint32_t v) { return v ? __builtin_ctz(v) : 32; }
typedef char gchar;
static inline void stub_autofree(void *p) { free(*(void **)p); }
#define g_autofree __attribute__((cleanup(stub_autofree)))
static inline gchar *g_strdup_printf(const char *fmt, ...)
{
    va_list ap;
    char *out = NULL;
    va_start(ap, fmt);
    vasprintf(&out, fmt, ap);
    va_end(ap);
    return out;
}
#endif
