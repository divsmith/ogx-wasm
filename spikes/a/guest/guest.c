/* Synthetic "kernel-like" i386 workload: pool allocator + linked lists, hash table,
 * rtl copy/fill/compare string ops, byte string routines, CRC32, a priority
 * scheduler with switch dispatch and indirect calls, and 64-bit arithmetic.
 * Freestanding; all data lives at fixed kernel-space addresses. */
typedef unsigned int u32;
typedef unsigned short u16;
typedef unsigned char u8;
typedef unsigned long long u64;

#define NI __attribute__((noinline))
#define NNODES 256
#define NTHREADS 32
#define NBUCKETS 64

typedef struct node { struct node *next, *prev; u32 key; u32 value; u16 flags; u8 type; u8 prio; char name[12]; } node;
typedef struct thread { u32 state; u32 prio; u32 quantum; u32 wait; u32 ticks; u32 ctx[4]; } thread;

#define POOL    ((node *)0x80100000)
#define BUCKETS ((node **)0x80110000)
#define THREADS ((thread *)0x80120000)
#define CRCTAB  ((u32 *)0x80130000)
#define FREEHD  ((node **)0x80140000)
#define BUF_A   ((u8 *)0x80200000)
#define BUF_B   ((u8 *)0x80210000)
#define BUF_C   ((u8 *)0x80220000)

static inline void rep_stosd(void *d, u32 v, u32 n) {
  __asm__ volatile("cld; rep stosl" : "+D"(d), "+c"(n) : "a"(v) : "memory");
}
static inline void rep_movsd(void *d, const void *s, u32 n) {
  __asm__ volatile("cld; rep movsl" : "+D"(d), "+S"(s), "+c"(n) :: "memory");
}
static inline u32 repe_cmpsb(const void *a, const void *b, u32 n) {
  u8 ne;
  __asm__ volatile("cld; repe cmpsb; setne %0" : "=q"(ne), "+S"(a), "+D"(b), "+c"(n) :: "memory", "cc");
  return ne;
}
static inline u32 kstrlen(const char *s) {
  u32 n = 0xffffffffu;
  __asm__ volatile("cld; repne scasb" : "+D"(s), "+c"(n) : "a"(0) : "memory", "cc");
  return ~n - 1;
}

static NI u32 rand32(u32 *s) { u32 x = *s; x ^= x << 13; x ^= x >> 17; x ^= x << 5; return *s = x; }
static NI void kstrcpy(char *d, const char *s) { while ((*d++ = *s++) != 0) {} }
static NI int kstrcmp(const char *a, const char *b) {
  while (*a && *a == *b) { a++; b++; }
  return (int)(u8)*a - (int)(u8)*b;
}
static NI u32 hash_name(const char *s) {
  u32 h = 2166136261u;
  for (; *s; s++) { h ^= (u8)*s; h *= 16777619u; }
  return h;
}
static NI void list_insert(node **head, node *n) {
  n->next = *head; n->prev = 0;
  if (*head) (*head)->prev = n;
  *head = n;
}
static NI void list_remove(node **head, node *n) {
  if (n->prev) n->prev->next = n->next; else *head = n->next;
  if (n->next) n->next->prev = n->prev;
}
static NI node *pool_alloc(void) { node *n = *FREEHD; if (n) *FREEHD = n->next; return n; }
static NI void pool_free(node *n) { n->next = *FREEHD; *FREEHD = n; }
static NI node *table_find(u32 key) {
  node *n = BUCKETS[key & (NBUCKETS - 1)];
  while (n && n->key != key) n = n->next;
  return n;
}
static NI u32 crc32(const u8 *p, u32 len) {
  u32 c = 0xffffffffu;
  while (len--) c = CRCTAB[(c ^ *p++) & 0xff] ^ (c >> 8);
  return ~c;
}

typedef u32 (*handler)(thread *, u32);
static NI u32 h_run(thread *t, u32 a) { t->ticks++; if (--t->quantum == 0) { t->state = 1; t->quantum = 4 + (a & 3); } return a + t->ticks; }
static NI u32 h_ready(thread *t, u32 a) { t->state = 0; return (a << 3 | a >> 29) ^ t->prio; }
static NI u32 h_wait(thread *t, u32 a) { if (t->wait) t->wait--; else t->state = 1; return a - t->wait; }
static NI u32 h_stop(thread *t, u32 a) { t->state = 2; t->wait = a & 7; return ~a; }

static NI u32 schedule(u32 ready, u32 acc) {
  static const handler table[4] = { h_run, h_ready, h_wait, h_stop };
  while (ready) {
    u32 i = __builtin_ctz(ready);
    ready &= ready - 1;
    thread *t = &THREADS[i];
    acc = table[t->state & 3](t, acc);
    switch ((acc >> 5) & 7) {
      case 0: t->ctx[0] += acc; break;
      case 1: t->ctx[1] ^= acc; break;
      case 2: t->ctx[2] -= acc; break;
      case 3: t->ctx[3] = t->ctx[0] + t->ctx[1]; break;
      case 4: if ((int)acc < 0) t->state = 3; break;
      case 5: t->prio = (t->prio + 1) & 31; break;
      default: acc += t->ctx[acc & 3]; break;
    }
  }
  return acc;
}

static NI u64 math64(u64 acc, u32 x) {
  acc += (u64)x * 0x9E3779B1u;
  acc -= acc >> 7;
  if ((long long)acc < 0) acc ^= 0xA5A5A5A5ull;
  return acc + (x % 1009) + (int)x / 37;
}

static NI void init(u32 *seed) {
  for (u32 i = 0; i < 256; i++) {
    u32 c = i;
    for (int k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320u ^ (c >> 1) : c >> 1;
    CRCTAB[i] = c;
  }
  rep_stosd(BUCKETS, 0, NBUCKETS);
  rep_stosd(POOL, 0, NNODES * sizeof(node) / 4);
  *FREEHD = 0;
  for (u32 i = 0; i < NNODES; i++) pool_free(&POOL[i]);
  for (u32 i = 0; i < NTHREADS; i++) {
    THREADS[i] = (thread){ .state = i & 3, .prio = rand32(seed) & 31, .quantum = 4, .wait = i & 5 };
  }
  for (u32 i = 0; i < 4096; i++) BUF_A[i] = (u8)rand32(seed);
}

u32 kmain(u32 iters) {
  u32 seed = 0x12345678u, hash = 0;
  u64 wide = 1;
  init(&seed);
  for (u32 it = 0; it < iters; it++) {
    /* object insert / lookup / delete */
    for (int k = 0; k < 8; k++) {
      u32 key = rand32(&seed) & 511;
      node *n = table_find(key);
      if (!n) {
        n = pool_alloc();
        if (!n) continue;
        n->key = key; n->value = seed; n->flags = (u16)(seed >> 16); n->type = key & 7; n->prio = seed & 31;
        char tmp[12];
        u32 v = key;
        for (int j = 0; j < 8; j++) { tmp[j] = 'a' + (v & 15); v = (v >> 3) | (v << 29); }
        tmp[8] = 0;
        kstrcpy(n->name, tmp);
        list_insert(&BUCKETS[key & (NBUCKETS - 1)], n);
      } else {
        hash += n->value + kstrlen(n->name) + hash_name(n->name);
        if ((n->flags & 3) == 0 || n->type > 5) { list_remove(&BUCKETS[key & (NBUCKETS - 1)], n); pool_free(n); }
        else { n->flags += 1; n->value = (n->value << 1) | (n->value >> 31); }
      }
    }
    /* rtl copy / fill / compare */
    u32 off = (rand32(&seed) & 0x3f) * 4;
    rep_movsd(BUF_B + off, BUF_A + off, 64);
    rep_stosd(BUF_C + off, seed, 32);
    hash += repe_cmpsb(BUF_B + off, BUF_A + off, 96);
    BUF_B[off + (seed & 63)] ^= 1;
    hash += repe_cmpsb(BUF_B + off, BUF_A + off, 96) << 1;
    hash ^= crc32(BUF_B + off, 64);
    *(u32 *)(BUF_A + (seed & 0xffc)) += hash;
    /* scheduler */
    hash = schedule(rand32(&seed), hash);
    wide = math64(wide, hash ^ seed);
    if (kstrcmp(POOL[seed & (NNODES - 1)].name, POOL[(seed >> 8) & (NNODES - 1)].name) < 0) hash += 3;
    hash ^= (u32)wide ^ (u32)(wide >> 32);
  }
  return hash;
}
