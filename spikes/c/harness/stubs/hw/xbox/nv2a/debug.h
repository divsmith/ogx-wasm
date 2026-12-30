#ifndef STUB_NV2A_DEBUG_H
#define STUB_NV2A_DEBUG_H
#include <stdio.h>
/* Report instead of silently ignoring; gen.c's stderr is kept in results/. */
#define NV2A_UNIMPLEMENTED(...)                  \
    do {                                         \
        fprintf(stderr, "NV2A_UNIMPLEMENTED: "); \
        fprintf(stderr, __VA_ARGS__);            \
        fprintf(stderr, "\n");                   \
    } while (0)
#endif
