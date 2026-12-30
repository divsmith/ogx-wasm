/* Minimal refcounted string with the subset of QEMU's MString API used. */
#ifndef STUB_QEMU_MSTRING_H
#define STUB_QEMU_MSTRING_H
#include "qemu/osdep.h"

typedef struct MString {
    int ref;
    size_t len;
    char *s;
} MString;

static inline void mstring_append(MString *m, const char *s)
{
    size_t n = strlen(s);
    m->s = realloc(m->s, m->len + n + 1);
    memcpy(m->s + m->len, s, n + 1);
    m->len += n;
}
static inline MString *mstring_new(void)
{
    MString *m = calloc(1, sizeof(*m));
    m->ref = 1;
    mstring_append(m, "");
    return m;
}
static inline MString *mstring_from_str(const char *s)
{
    MString *m = mstring_new();
    mstring_append(m, s);
    return m;
}
static inline void mstring_append_va(MString *m, const char *fmt, va_list ap)
{
    char *out = NULL;
    vasprintf(&out, fmt, ap);
    mstring_append(m, out);
    free(out);
}
static inline void mstring_append_fmt(MString *m, const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    mstring_append_va(m, fmt, ap);
    va_end(ap);
}
static inline MString *mstring_from_fmt(const char *fmt, ...)
{
    MString *m = mstring_new();
    va_list ap;
    va_start(ap, fmt);
    mstring_append_va(m, fmt, ap);
    va_end(ap);
    return m;
}
static inline const char *mstring_get_str(MString *m) { return m->s; }
static inline size_t mstring_get_length(MString *m) { return m->len; }
static inline void mstring_ref(MString *m) { m->ref++; }
static inline void mstring_unref(MString *m)
{
    if (m && --m->ref == 0) {
        free(m->s);
        free(m);
    }
}
#endif
