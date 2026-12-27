/* Portable kernels: plain C with no Windows calls, so the same source also
 * builds natively. tests/native/expected.c computes the answers there, on
 * another compiler target and with no translation, and the lab's self-test
 * compares them with the constants in expected.h. */
#ifndef LAB_KERNELS_H
#define LAB_KERNELS_H
#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#define NOINLINE __attribute__((noinline, unused))

static inline uint64_t mix(uint64_t hash, uint64_t value) {
  hash ^= value + 0x9e3779b97f4a7c15ull + (hash << 6) + (hash >> 2);
  return hash * 0xff51afd7ed558ccdull;
}

static uint64_t bits_of(double value) {
  uint64_t bits;
  memcpy(&bits, &value, 8);
  return bits;
}

static uint32_t next32(uint32_t *state) {
  uint32_t x = *state;
  x ^= x << 13, x ^= x >> 17, x ^= x << 5;
  return *state = x;
}

static const uint32_t sha_k[64] = {
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2};

#define ROR(x, n) (((x) >> (n)) | ((x) << (32 - (n))))

/* FIPS 180-4, over `size` bytes. Returns the first 8 bytes of the digest. */
static NOINLINE uint64_t sha256(const uint8_t *data, size_t size) {
  uint32_t h[8] = {0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19};
  uint8_t tail[128] = {0};
  size_t whole = size & ~(size_t)63, rest = size - whole, padded = rest < 56 ? 64 : 128;
  memcpy(tail, data + whole, rest);
  tail[rest] = 0x80;
  for (int i = 0; i < 8; i++) tail[padded - 1 - i] = (uint8_t)(((uint64_t)size * 8) >> (8 * i));
  for (size_t at = 0; at < whole + padded; at += 64) {
    const uint8_t *block = at < whole ? data + at : tail + (at - whole);
    uint32_t w[64], v[8];
    for (int i = 0; i < 16; i++)
      w[i] = (uint32_t)block[4 * i] << 24 | (uint32_t)block[4 * i + 1] << 16 | (uint32_t)block[4 * i + 2] << 8 | block[4 * i + 3];
    for (int i = 16; i < 64; i++) {
      uint32_t a = w[i - 15], b = w[i - 2];
      w[i] = w[i - 16] + (ROR(a, 7) ^ ROR(a, 18) ^ (a >> 3)) + w[i - 7] + (ROR(b, 17) ^ ROR(b, 19) ^ (b >> 10));
    }
    memcpy(v, h, sizeof v);
    for (int i = 0; i < 64; i++) {
      uint32_t t1 = v[7] + (ROR(v[4], 6) ^ ROR(v[4], 11) ^ ROR(v[4], 25)) + ((v[4] & v[5]) ^ (~v[4] & v[6])) + sha_k[i] + w[i];
      uint32_t t2 = (ROR(v[0], 2) ^ ROR(v[0], 13) ^ ROR(v[0], 22)) + ((v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]));
      v[7] = v[6], v[6] = v[5], v[5] = v[4], v[4] = v[3] + t1, v[3] = v[2], v[2] = v[1], v[1] = v[0], v[0] = t1 + t2;
    }
    for (int i = 0; i < 8; i++) h[i] += v[i];
  }
  return (uint64_t)h[0] << 32 | h[1];
}

/* 64-bit multiply, divide and remainder: helper calls on i386. */
static NOINLINE uint64_t muldiv(int rounds) {
  uint64_t a = 0x123456789abcdefull, hash = 1;
  for (int i = 1; i <= rounds; i++) {
    a = a * 6364136223846793005ull + 1442695040888963407ull;
    uint64_t divisor = (a >> 33) | 1;
    hash = mix(hash, a / divisor + a % (uint64_t)(i + 7));
    hash ^= (uint64_t)((int64_t)a / (int64_t)(i * 3 + 1));
  }
  return hash;
}

static int compare_u32(const void *a, const void *b) {
  uint32_t x = *(const uint32_t *)a, y = *(const uint32_t *)b;
  return (x > y) - (x < y);
}

static NOINLINE void sift(uint32_t *v, int root, int count, int (*compare)(const void *, const void *)) {
  for (;;) {
    int child = 2 * root + 1;
    if (child >= count) return;
    if (child + 1 < count && compare(&v[child], &v[child + 1]) < 0) child++;
    if (compare(&v[root], &v[child]) >= 0) return;
    uint32_t swap = v[root];
    v[root] = v[child], v[child] = swap, root = child;
  }
}

/* Heapsort through a function pointer: branches it can't predict, and
 * indirect calls. */
static NOINLINE uint64_t branchy_sort(uint32_t *v, int count) {
  int (*volatile compare)(const void *, const void *) = compare_u32;
  uint32_t seed = 2463534242u;
  uint64_t hash = 7;
  for (int i = 0; i < count; i++) v[i] = next32(&seed);
  for (int i = count / 2 - 1; i >= 0; i--) sift(v, i, count, compare);
  for (int i = count - 1; i > 0; i--) {
    uint32_t swap = v[0];
    v[0] = v[i], v[i] = swap;
    sift(v, 0, i, compare);
  }
  for (int i = 0; i < count; i++) hash = mix(hash, v[i]);
  return hash;
}

/* An interpreter loop: a jump table, short blocks and calls, like a game's
 * scripting VM. */
static NOINLINE uint64_t interpreter(int steps) {
  static const uint8_t program[16] = {0, 3, 1, 4, 2, 5, 6, 3, 7, 1, 0, 6, 5, 2, 4, 7};
  uint64_t r[4] = {1, 2, 3, 5};
  unsigned pc = 0;
  for (int i = 0; i < steps; i++) {
    switch (program[pc & 15]) {
      case 0: r[0] += r[1] ^ (uint64_t)i; break;
      case 1: r[1] = (r[1] << 7 | r[1] >> 57) + r[2]; break;
      case 2: r[2] ^= r[0] >> 3; break;
      case 3: r[3] = r[3] * 5 + 1; break;
      case 4: if (r[0] & 1) r[1]++; else r[2]--; break;
      case 5: r[0] -= r[3]; break;
      case 6: pc += (unsigned)(r[2] & 1); break;
      default: r[3] ^= r[1]; break;
    }
    pc++;
  }
  return mix(mix(mix(mix(1, r[0]), r[1]), r[2]), r[3]);
}

/* Pointer chasing over 4 MiB: memory latency through the translator. */
static NOINLINE uint64_t chase(uint32_t *next, int count, int steps) {
  uint32_t seed = 88172645u, at = 0;
  uint64_t hash = 3;
  for (int i = 0; i < count; i++) next[i] = (uint32_t)i;
  for (int i = count - 1; i > 0; i--) { /* Sattolo: one cycle over every slot */
    int j = (int)(next32(&seed) % (uint32_t)i);
    uint32_t swap = next[i];
    next[i] = next[j], next[j] = swap;
  }
  for (int i = 0; i < steps; i++) at = next[at];
  return mix(hash, at);
}

/* Doubles: planets, with only + - * / and sqrt, which IEEE 754 fixes to the
 * last bit. */
static NOINLINE uint64_t nbody(int steps) {
  double p[5][7] = {
      {0, 0, 0, 0, 0, 0, 39.47841760435743},
      {4.84143144246472090, -1.16032004402742839, -0.103622044471123109, 0.606326392995832, 2.81198684491626016, -0.02521836165988763, 0.03769367487038949},
      {8.34336671824457987, 4.12479856412430479, -0.403523417114321381, -1.01077434617879236, 1.82566237123041186, 0.00841576137658415, 0.011286326131968767},
      {12.8943695621391310, -15.1111514016986312, -0.223307578892655734, 1.08279100644153536, 0.868713018169608219, -0.0108326374013636, 0.0017237240570597112},
      {15.3796971148509165, -25.9193146099879641, 0.179258772950371181, 0.979090732243897976, 0.594698998647676060, -0.0347559555040781, 0.0020336868699246304}};
  for (int s = 0; s < steps; s++) {
    for (int i = 0; i < 5; i++)
      for (int j = i + 1; j < 5; j++) {
        double dx = p[i][0] - p[j][0], dy = p[i][1] - p[j][1], dz = p[i][2] - p[j][2];
        double d2 = dx * dx + dy * dy + dz * dz, mag = 0.01 / (d2 * sqrt(d2));
        double mi = p[i][6] * mag, mj = p[j][6] * mag;
        p[i][3] -= dx * mj, p[i][4] -= dy * mj, p[i][5] -= dz * mj;
        p[j][3] += dx * mi, p[j][4] += dy * mi, p[j][5] += dz * mi;
      }
    for (int i = 0; i < 5; i++)
      for (int k = 0; k < 3; k++) p[i][k] += 0.01 * p[i][k + 3];
  }
  uint64_t hash = 11;
  for (int i = 0; i < 5; i++)
    for (int k = 0; k < 6; k++) hash = mix(hash, bits_of(p[i][k]));
  return hash;
}

/* Singles: 4x4 matrix times vector batches, a game's transform loop. Built
 * with SSE intrinsics on x86 and plain C elsewhere; the order of additions is
 * the same, so are the bits. */
#if defined(__SSE2__)
#include <emmintrin.h>
#endif
static NOINLINE uint64_t transform(float *vectors, int count, int passes) {
  static const float m[16] = {0.8f, 0.6f, 0, 0, -0.6f, 0.8f, 0, 0, 0, 0, 0.96f, 0.28f, 0.01f, 0.02f, -0.28f, 0.96f};
  for (int i = 0; i < count * 4; i++) vectors[i] = (float)(i % 97) * 0.125f - 6.0f;
  for (int pass = 0; pass < passes; pass++) {
#if defined(__SSE2__)
    __m128 c0 = _mm_loadu_ps(m), c1 = _mm_loadu_ps(m + 4), c2 = _mm_loadu_ps(m + 8), c3 = _mm_loadu_ps(m + 12);
    for (int i = 0; i < count; i++) {
      __m128 v = _mm_load_ps(vectors + 4 * i);
      __m128 a = _mm_add_ps(_mm_mul_ps(c0, _mm_shuffle_ps(v, v, 0x00)), _mm_mul_ps(c1, _mm_shuffle_ps(v, v, 0x55)));
      __m128 b = _mm_add_ps(_mm_mul_ps(c2, _mm_shuffle_ps(v, v, 0xaa)), _mm_mul_ps(c3, _mm_shuffle_ps(v, v, 0xff)));
      _mm_store_ps(vectors + 4 * i, _mm_add_ps(a, b));
    }
#else
    for (int i = 0; i < count; i++) {
      float *v = vectors + 4 * i, x = v[0], y = v[1], z = v[2], w = v[3];
      for (int k = 0; k < 4; k++) {
        float a = m[k] * x + m[4 + k] * y, b = m[8 + k] * z + m[12 + k] * w;
        v[k] = a + b;
      }
    }
#endif
  }
  uint64_t hash = 13;
  for (int i = 0; i < count * 4; i++) {
    uint32_t bits;
    memcpy(&bits, vectors + i, 4);
    hash = mix(hash, bits);
  }
  return hash;
}

static NOINLINE uint64_t mandelbrot(int size) {
  uint64_t hash = 17;
  for (int y = 0; y < size; y++)
    for (int x = 0; x < size; x++) {
      double cr = 3.0 * x / size - 2.25, ci = 3.0 * y / size - 1.5, zr = 0, zi = 0;
      int i = 0;
      while (i < 200 && zr * zr + zi * zi < 4.0) {
        double t = zr * zr - zi * zi + cr;
        zi = 2.0 * zr * zi + ci, zr = t, i++;
      }
      hash = mix(hash, (uint64_t)i);
    }
  return hash;
}

#define SHA_BYTES (4u << 20)
#define MULDIV_ROUNDS 1500000
#define SORT_COUNT 100000
#define VM_STEPS 6000000
#define CHASE_COUNT (1 << 20)
#define CHASE_STEPS 1000000
#define NBODY_STEPS 60000
#define TRANSFORM_COUNT 4096
#define TRANSFORM_PASSES 1000
#define MANDELBROT_SIZE 200

static inline void sha_fill(uint8_t *data) {
  uint32_t seed = 1;
  for (size_t i = 0; i < SHA_BYTES; i += 4) {
    uint32_t v = next32(&seed);
    for (int k = 0; k < 4; k++) data[i + k] = (uint8_t)(v >> (8 * k));
  }
}
#endif
