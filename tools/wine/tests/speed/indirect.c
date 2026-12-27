/* indirect [rounds]: what calls and jumps through a register or memory cost: virtual calls, function pointers and
 * switch tables. Each line is ns for one call or jump (the best of the rounds), the work of the target included,
 * which is one add. Build it for x86_64, i686 and aarch64: the last is the native figure to compare with.
 *
 * "targets" is how many different functions one call site reaches, in a fixed pseudo-random order, as a virtual call
 * in a loop over mixed objects does. The checksum must be the same in every build. */
#include <windows.h>
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>

#define NOINLINE __attribute__((noinline))
#define FUNCS 4096

typedef uint32_t (*fn)(uint32_t);

/* 4096 small functions that differ, so that each is its own code */
#define F1(n) static NOINLINE uint32_t f##n(uint32_t x) { return x + n; }
#define F4(n) F1(n##0) F1(n##1) F1(n##2) F1(n##3)
#define F16(n) F4(n##0) F4(n##1) F4(n##2) F4(n##3)
#define F64(n) F16(n##0) F16(n##1) F16(n##2) F16(n##3)
#define F256(n) F64(n##0) F64(n##1) F64(n##2) F64(n##3)
#define F1024(n) F256(n##0) F256(n##1) F256(n##2) F256(n##3)
F1024(1) F1024(2) F1024(3) F1024(4)
#define P1(n) f##n,
#define P4(n) P1(n##0) P1(n##1) P1(n##2) P1(n##3)
#define P16(n) P4(n##0) P4(n##1) P4(n##2) P4(n##3)
#define P64(n) P16(n##0) P16(n##1) P16(n##2) P16(n##3)
#define P256(n) P64(n##0) P64(n##1) P64(n##2) P64(n##3)
#define P1024(n) P256(n##0) P256(n##1) P256(n##2) P256(n##3)
static fn all[FUNCS] = { P1024(1) P1024(2) P1024(3) P1024(4) };

struct object { const struct vtable *v; uint32_t value; };
struct vtable { uint32_t (*get)(struct object *, uint32_t); };
#define V1(n) static NOINLINE uint32_t get##n(struct object *o, uint32_t x) { return x + o->value + n; } static const struct vtable vt##n = { get##n };
V1(0) V1(1) V1(2) V1(3) V1(4) V1(5) V1(6) V1(7)
static const struct vtable *vts[8] = { &vt0, &vt1, &vt2, &vt3, &vt4, &vt5, &vt6, &vt7 };

static double now(void) {
  static LARGE_INTEGER f; LARGE_INTEGER c;
  if (!f.QuadPart) QueryPerformanceFrequency(&f);
  QueryPerformanceCounter(&c);
  return (double)c.QuadPart * 1e9 / (double)f.QuadPart;
}

#define ORDER 65536
static uint16_t order[ORDER];
static fn volatile *table;
static struct object objects[ORDER];
static uint64_t checksum;

static NOINLINE uint32_t direct_calls(uint32_t x, int n) { for (int i = 0; i < n; i++) x = f100000(x); return x; }
static NOINLINE uint32_t pointer_calls(uint32_t x, int n, int targets) {
  fn *t = (fn *)table;
  for (int i = 0; i < n; i++) x = t[order[i & (ORDER - 1)] & (targets - 1)](x);
  return x;
}
static NOINLINE uint32_t virtual_calls(uint32_t x, int n) {
  for (int i = 0; i < n; i++) { struct object *o = &objects[i & (ORDER - 1)]; x = o->v->get(o, x); }
  return x;
}
/* a switch that compilers turn into a jump through a table */
static NOINLINE uint32_t switch_jumps(uint32_t x, int n, int cases) {
  for (int i = 0; i < n; i++) {
    switch (order[i & (ORDER - 1)] & (cases - 1)) {
    case 0: x += 3; break; case 1: x ^= 0x55; break; case 2: x = x * 3; break; case 3: x -= 7; break;
    case 4: x += x >> 3; break; case 5: x ^= x << 5; break; case 6: x = ~x; break; case 7: x += 11; break;
    case 8: x -= x >> 7; break; case 9: x ^= 0xaa00; break; case 10: x = x * 5; break; case 11: x += 13; break;
    case 12: x ^= x >> 11; break; case 13: x -= 17; break; case 14: x = x * 7 + 1; break; case 15: x += 19; break;
    }
  }
  return x;
}

static int rounds = 7;
#define TIME(label, n, call) do { \
    double best = 1e30; uint32_t r = 0; \
    for (int k = 0; k < rounds; k++) { double t = now(); r = call; t = now() - t; if (t < best) best = t; } \
    checksum = checksum * 31 + r; printf("%-44s %8.2f ns\n", label, best / (n)); \
  } while (0)

int main(int argc, char **argv) {
  uint64_t seed = 99;
  char label[64];
  if (argc > 1) rounds = atoi(argv[1]);
  table = (fn volatile *)all;
  for (int i = 0; i < ORDER; i++) { seed = seed * 6364136223846793005ull + 1442695040888963407ull; order[i] = (uint16_t)(seed >> 40); }
  for (int i = 0; i < ORDER; i++) { objects[i].v = vts[order[i] & 7]; objects[i].value = (uint32_t)i; }
  printf("%s\n", sizeof(void *) == 4 ? "i386" : sizeof(void *) == 8 && sizeof(long double) > 8 ? "x86_64" :
#if defined(__aarch64__)
         "arm64 (native)"
#else
         "x86_64"
#endif
  );
  const int n = 4000000;
  TIME("direct call", n, direct_calls(1, n));
  for (int targets = 1; targets <= FUNCS; targets *= 8) {
    snprintf(label, sizeof label, "function pointer, %d targets", targets);
    TIME(label, n, pointer_calls(1, n, targets));
  }
  for (int i = 0; i < ORDER; i++) objects[i].v = vts[0];
  TIME("virtual call, 1 class", n, virtual_calls(1, n));
  for (int i = 0; i < ORDER; i++) objects[i].v = vts[order[i] & 7];
  TIME("virtual call, 8 classes mixed", n, virtual_calls(1, n));
  TIME("switch table, 1 case taken", n, switch_jumps(1, n, 1));
  TIME("switch table, 16 cases mixed", n, switch_jumps(1, n, 16));
  printf("checksum %016llx\n", (unsigned long long)checksum);
  return 0;
}
