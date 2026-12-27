/* avxbench [rounds [kernel]]: times kernels.c in each way it was compiled into this program and hashes what each wrote.
 *
 * x86 programs hold two builds, "sse" (128 bits, SSE4.2) and "avx2" (256 bits, AVX2 with FMA); the arm64 program
 * holds one, "native". Prints ns for each element (the best of the rounds) and an FNV hash of the results. The hash of
 * a kernel must be the same in every build and on every machine, except float_poly, where builds with FMA agree with
 * each other and the one without does not. Ends with 1 if sse and avx2 disagree where they must agree.
 * With a kernel's name only that one runs, and the addresses of its builds are printed: for reading the translation. */
#include <windows.h>
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#define N 4096  /* elements: everything stays in the first cache */

#define DECLARE(P) \
  void P##int_mix(int32_t *, const int32_t *, const int32_t *, size_t); \
  void P##int64_mix(uint64_t *, const uint64_t *, size_t); \
  void P##float_axpy(float *, const float *, const float *, size_t); \
  void P##float_poly(float *, const float *, size_t); \
  void P##double_step(double *, double *, const double *, size_t); \
  void P##vec_normalize(float *, size_t); \
  void P##mat_vec(float *, const float *, const float *, size_t); \
  void P##byte_blend(uint8_t *, const uint8_t *, const uint8_t *, size_t); \
  void P##byte_sad(uint32_t *, const uint8_t *, const uint8_t *, size_t); \
  void P##float_to_s16(int16_t *, const float *, size_t); \
  void P##shuffle_bgra(uint8_t *, const uint8_t *, size_t); \
  void P##permute_reverse(float *, const float *, size_t); \
  void P##gather(float *, const float *, const int32_t *, size_t); \
  void P##copy_unaligned(uint8_t *, const uint8_t *, size_t); \
  void P##particle_mix(float *, float *, int32_t *, const float *, size_t);

#if defined(__aarch64__)
DECLARE(native_)
#else
DECLARE(sse_)
DECLARE(avx2_)
#endif

static union { uint8_t b[N * 16 + 64]; int32_t i[N * 4]; uint64_t q[N * 2]; float f[N * 4]; double d[N * 2]; int16_t s[N * 8]; } in1, in2, in3, o1, o2, o3;
static uint64_t seed;
static uint32_t next(void) { seed = seed * 6364136223846793005ull + 1442695040888963407ull; return (uint32_t)(seed >> 33); }

static void fill(void) {
  seed = 12345;
  memset(&o1, 0, sizeof o1); memset(&o2, 0, sizeof o2); memset(&o3, 0, sizeof o3);
  for (size_t i = 0; i < sizeof in1.b; i++) { in1.b[i] = (uint8_t)next(); in2.b[i] = (uint8_t)next(); in3.b[i] = (uint8_t)next(); }
}
static void fill_floats(float low, float high) {
  fill();
  for (size_t i = 0; i < N * 4; i++) {
    in1.f[i] = low + (high - low) * (float)(next() & 0xffff) / 65536.0f;
    in2.f[i] = low + (high - low) * (float)(next() & 0xffff) / 65536.0f;
    in3.f[i] = low + (high - low) * (float)(next() & 0xffff) / 65536.0f;
  }
}
static void fill_doubles(void) {
  fill();
  for (size_t i = 0; i < N * 2; i++) { in1.d[i] = 1.0 + (double)(next() & 0xffff) / 4096.0; in2.d[i] = (double)(next() & 0xff) / 64.0; in3.d[i] = (double)(next() & 0xfff) / 512.0 - 4.0; }
}
static void fill_indexes(void) {
  fill_floats(-1, 1);
  for (int i = 0; i < N; i++) in2.i[i] = (int32_t)(next() % (N * 4 - 2));
}
static uint64_t hash(const void *data, size_t size, uint64_t h) {
  const uint8_t *p = data;
  for (size_t i = 0; i < size; i++) h = (h ^ p[i]) * 1099511628211ull;
  return h;
}
#define H0 14695981039346656037ull
static double now(void) {
  static LARGE_INTEGER f; LARGE_INTEGER c;
  if (!f.QuadPart) QueryPerformanceFrequency(&f);
  QueryPerformanceCounter(&c);
  return (double)c.QuadPart * 1e9 / (double)f.QuadPart;
}

typedef struct { const char *name; uint64_t hash; double ns; } result;
static int rounds = 9;
static const char *only;

/* PREPARE fills the inputs, CALL runs the kernel once over N elements, HASHED names what it wrote */
#define RUN(kernel, reps, PREPARE, CALL, HASHED) do { \
    double best = 1e30; uint64_t h = 0; \
    for (int r = 0; r < rounds && (!only || !strcmp(only, #kernel)); r++) { \
      PREPARE; \
      double t = now(); for (int k = 0; k < reps; k++) { CALL; } t = now() - t; \
      if (t < best) best = t; \
      if (!r) h = HASHED; \
    } \
    out->name = #kernel; out->hash = h; out->ns = best / ((double)reps * N); out++; \
  } while (0)

#define ALL(P) static void run_##P(result *out) { \
  if (only) printf(#P "int_mix at %p, " #P "particle_mix at %p\n", (void *)P##int_mix, (void *)P##particle_mix); \
  RUN(int_mix, 200, fill(), P##int_mix(o1.i, in1.i, in2.i, N), hash(o1.i, N * 4, H0)); \
  RUN(int64_mix, 200, fill(), P##int64_mix(o1.q, in1.q, N), hash(o1.q, N * 8, H0)); \
  RUN(float_axpy, 200, fill_floats(-2, 2), P##float_axpy(o1.f, in1.f, in2.f, N), hash(o1.f, N * 4, H0)); \
  RUN(float_poly, 200, fill_floats(-2, 2), P##float_poly(o1.f, in1.f, N), hash(o1.f, N * 4, H0)); \
  RUN(double_step, 50, fill_doubles(), P##double_step(in1.d, in2.d, in3.d, N), hash(in1.d, N * 8, hash(in2.d, N * 8, H0))); \
  RUN(vec_normalize, 100, fill_floats(-9, 9), P##vec_normalize(in1.f, N), hash(in1.f, N * 16, H0)); \
  RUN(mat_vec, 100, fill_floats(-3, 3), P##mat_vec(o1.f, in2.f, in1.f, N), hash(o1.f, N * 16, H0)); \
  RUN(byte_blend, 800, fill(), P##byte_blend(o1.b, in1.b, in2.b, N), hash(o1.b, N, H0)); \
  RUN(byte_sad, 800, fill(), P##byte_sad((uint32_t *)o1.i, in1.b, in2.b, N), hash(o1.i, N / 4, H0)); \
  RUN(float_to_s16, 400, fill_floats(-1.5f, 1.5f), P##float_to_s16(o1.s, in1.f, N), hash(o1.s, N * 2, H0)); \
  RUN(shuffle_bgra, 1600, fill(), P##shuffle_bgra(o1.b, in1.b, N), hash(o1.b, N, H0)); \
  RUN(permute_reverse, 800, fill_floats(-1, 1), P##permute_reverse(o1.f, in1.f, N), hash(o1.f, N * 4, H0)); \
  RUN(gather, 200, fill_indexes(), P##gather(o1.f, in1.f, in2.i, N), hash(o1.f, N * 4, H0)); \
  RUN(copy_unaligned, 3200, fill(), P##copy_unaligned(o1.b + 1, in1.b + 3, N), hash(o1.b, N + 8, H0)); \
  RUN(particle_mix, 200, fill_floats(0, 100), P##particle_mix(in1.f, in2.f, o1.i, in3.f, N), hash(in1.f, N * 4, hash(in2.f, N * 4, hash(o1.i, N * 4, H0)))); \
}

#define KERNELS 15
#if defined(__aarch64__)
ALL(native_)
#else
ALL(sse_)
ALL(avx2_)
#endif

int main(int argc, char **argv) {
  int wrong = 0;
  if (argc > 1) rounds = atoi(argv[1]);
  if (argc > 2) only = argv[2];
#if defined(__aarch64__)
  static result native[KERNELS];
  run_native_(native);
  printf("%-16s %10s  %s\n", "arm64", "native ns", "hash");
  for (int i = 0; i < KERNELS; i++) printf("%-16s %10.3f  %016llx\n", native[i].name, native[i].ns, (unsigned long long)native[i].hash);
#else
  static result sse[KERNELS], avx[KERNELS];
  run_sse_(sse); run_avx2_(avx);
  printf("%-16s %10s %10s %8s  %-16s %s\n", sizeof(void *) == 8 ? "x86_64" : "i386", "sse ns", "avx2 ns", "avx/sse", "hash of avx2", "against sse");
  for (int i = 0; i < KERNELS; i++) {
    int same = sse[i].hash == avx[i].hash, fma = !strcmp(sse[i].name, "float_poly");
    if (!same && !fma) wrong++;
    printf("%-16s %10.3f %10.3f %8.2f  %016llx %s\n", sse[i].name, sse[i].ns, avx[i].ns, avx[i].ns / sse[i].ns, (unsigned long long)avx[i].hash,
           same ? "same" : fma ? "differs (FMA, expected)" : "DIFFERS");
  }
  if (wrong) printf("%d kernels gave different results in the two builds\n", wrong);
#endif
  return wrong ? 1 : 0;
}
