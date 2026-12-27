/* Work that game engines, physics and video code do on vectors. Compiled several times with different -m flags and a
 * different K() prefix: 128-bit SSE4.2, 256-bit AVX2 with FMA, and native arm64. Every kernel writes its results into
 * memory, so that the caller can hash them: the hashes must be the same for every way of compiling, except where the
 * comment says FMA. No -ffast-math: the compiler may not reorder floating point.
 *
 * Where the compiler would not use the instruction that the kernel is about (gathers, byte shuffles, permutes,
 * unaligned 256-bit moves), the kernel uses intrinsics, with the same arithmetic written for 128 bits or plain C. */
#include <stdint.h>
#include <stddef.h>
#include <math.h>
#include <string.h>
#if defined(__x86_64__) || defined(__i386__)
#include <immintrin.h>
#endif

#ifndef K
#error "K(name) must give each build its own names"
#endif

/* integers: 32-bit add, multiply, shift, compare and select */
void K(int_mix)(int32_t *restrict out, const int32_t *restrict a, const int32_t *restrict b, size_t n) {
  for (size_t i = 0; i < n; i++) {
    int32_t x = a[i] * 31 + b[i];
    int32_t y = (x >> 3) ^ (b[i] << 2);
    out[i] = y > a[i] ? y - a[i] : a[i] + y;
  }
}

/* 64-bit integers: hashes, random numbers */
void K(int64_mix)(uint64_t *restrict out, const uint64_t *restrict a, size_t n) {
  for (size_t i = 0; i < n; i++) {
    uint64_t x = a[i];
    x ^= x >> 13; x += x << 7; x ^= x >> 17;
    out[i] = x + (a[i] & 0xffff);
  }
}

/* floats: a*x + y with a clamp, as a mixer or a particle update does */
void K(float_axpy)(float *restrict out, const float *restrict x, const float *restrict y, size_t n) {
  for (size_t i = 0; i < n; i++) {
    float v = x[i] * 0.75f + y[i];
    v = v > 1.0f ? 1.0f : v;
    out[i] = v < -1.0f ? -1.0f : v;
  }
}

/* FMA: a polynomial by Horner's rule. The hash differs between builds with and without FMA: that is right. */
void K(float_poly)(float *restrict out, const float *restrict x, size_t n) {
  for (size_t i = 0; i < n; i++) {
    float v = x[i];
#if defined(__FMA__) || defined(__aarch64__)
    float r = __builtin_fmaf(v, 0.0416666f, 0.1666666f);
    r = __builtin_fmaf(r, v, 0.5f); r = __builtin_fmaf(r, v, 1.0f); r = __builtin_fmaf(r, v, 1.0f);
#else
    float r = v * 0.0416666f + 0.1666666f;
    r = r * v + 0.5f; r = r * v + 1.0f; r = r * v + 1.0f;
#endif
    out[i] = r;
  }
}

/* doubles: one step of a physics integration with a square root and a division */
void K(double_step)(double *restrict px, double *restrict vx, const double *restrict fx, size_t n) {
  for (size_t i = 0; i < n; i++) {
    double d = px[i] * px[i] + 1e-3;
    double a = fx[i] / (d * sqrt(d));
    vx[i] += a * (1.0 / 128);
    px[i] += vx[i] * (1.0 / 128);
  }
}

/* 3D vectors stored x,y,z,w: normalize each (structure access crosses lanes) */
void K(vec_normalize)(float *restrict v, size_t n) {
  for (size_t i = 0; i < n; i++) {
    float x = v[i * 4], y = v[i * 4 + 1], z = v[i * 4 + 2];
    float l = sqrtf(x * x + y * y + z * z + 1e-6f);
    v[i * 4] = x / l; v[i * 4 + 1] = y / l; v[i * 4 + 2] = z / l; v[i * 4 + 3] = l;
  }
}

/* a 4x4 matrix times many vectors */
void K(mat_vec)(float *restrict out, const float *restrict m, const float *restrict v, size_t n) {
  for (size_t i = 0; i < n; i++)
    for (int r = 0; r < 4; r++)
      out[i * 4 + r] = (m[r * 4] * v[i * 4] + m[r * 4 + 1] * v[i * 4 + 1]) + (m[r * 4 + 2] * v[i * 4 + 2] + m[r * 4 + 3] * v[i * 4 + 3]);
}

/* bytes: blend two pictures with an alpha value, as video and UI code do */
void K(byte_blend)(uint8_t *restrict out, const uint8_t *restrict a, const uint8_t *restrict b, size_t n) {
  for (size_t i = 0; i < n; i++) out[i] = (uint8_t)((a[i] * 181 + b[i] * 75 + 128) >> 8);
}

/* bytes: sum of absolute differences over blocks of 16, as motion search does */
void K(byte_sad)(uint32_t *restrict out, const uint8_t *restrict a, const uint8_t *restrict b, size_t n) {
  for (size_t i = 0; i + 16 <= n; i += 16) {
    uint32_t s = 0;
    for (int j = 0; j < 16; j++) { int d = a[i + j] - b[i + j]; s += d < 0 ? -d : d; }
    out[i / 16] = s;
  }
}

/* floats to 16-bit samples with saturation, as audio output does */
void K(float_to_s16)(int16_t *restrict out, const float *restrict x, size_t n) {
  for (size_t i = 0; i < n; i++) {
    float v = x[i] * 32767.0f;
    v = v > 32767.0f ? 32767.0f : v;
    v = v < -32768.0f ? -32768.0f : v;
    out[i] = (int16_t)(int32_t)v;
  }
}

/* byte shuffle: RGBA to BGRA */
void K(shuffle_bgra)(uint8_t *restrict out, const uint8_t *restrict in, size_t n) {
  size_t i = 0;
#if defined(__AVX2__)
  const __m256i mask = _mm256_setr_epi8(2, 1, 0, 3, 6, 5, 4, 7, 10, 9, 8, 11, 14, 13, 12, 15, 2, 1, 0, 3, 6, 5, 4, 7, 10, 9, 8, 11, 14, 13, 12, 15);
  for (; i + 32 <= n; i += 32) _mm256_storeu_si256((__m256i *)(out + i), _mm256_shuffle_epi8(_mm256_loadu_si256((const __m256i *)(in + i)), mask));
#elif defined(__SSSE3__)
  const __m128i mask = _mm_setr_epi8(2, 1, 0, 3, 6, 5, 4, 7, 10, 9, 8, 11, 14, 13, 12, 15);
  for (; i + 16 <= n; i += 16) _mm_storeu_si128((__m128i *)(out + i), _mm_shuffle_epi8(_mm_loadu_si128((const __m128i *)(in + i)), mask));
#endif
  for (; i + 4 <= n; i += 4) { out[i] = in[i + 2]; out[i + 1] = in[i + 1]; out[i + 2] = in[i]; out[i + 3] = in[i + 3]; }
}

/* permutes across the two halves of 256 bits: reverse the order of floats in blocks of 8 */
void K(permute_reverse)(float *restrict out, const float *restrict in, size_t n) {
  size_t i = 0;
#if defined(__AVX2__)
  const __m256i order = _mm256_setr_epi32(7, 6, 5, 4, 3, 2, 1, 0);
  for (; i + 8 <= n; i += 8) _mm256_storeu_ps(out + i, _mm256_permutevar8x32_ps(_mm256_loadu_ps(in + i), order));
#elif defined(__SSE2__)
  for (; i + 8 <= n; i += 8) {
    __m128 lo = _mm_loadu_ps(in + i), hi = _mm_loadu_ps(in + i + 4);
    _mm_storeu_ps(out + i, _mm_shuffle_ps(hi, hi, 0x1b));
    _mm_storeu_ps(out + i + 4, _mm_shuffle_ps(lo, lo, 0x1b));
  }
#endif
  for (; i + 8 <= n; i += 8) for (int j = 0; j < 8; j++) out[i + j] = in[i + 7 - j];
}

/* gathers: table lookups by index, as palettes, noise functions and animation curves do */
void K(gather)(float *restrict out, const float *restrict table, const int32_t *restrict index, size_t n) {
  size_t i = 0;
#if defined(__AVX2__)
  for (; i + 8 <= n; i += 8) {
    __m256i at = _mm256_loadu_si256((const __m256i *)(index + i));
    __m256 a = _mm256_i32gather_ps(table, at, 4);
    __m256 b = _mm256_i32gather_ps(table + 1, at, 4);
    _mm256_storeu_ps(out + i, _mm256_add_ps(a, _mm256_mul_ps(_mm256_sub_ps(b, a), _mm256_set1_ps(0.25f))));
  }
#endif
  for (; i < n; i++) { float a = table[index[i]], b = table[index[i] + 1]; out[i] = a + (b - a) * 0.25f; }
}

/* unaligned loads and stores of whole vectors: a copy that starts one byte off */
void K(copy_unaligned)(uint8_t *restrict out, const uint8_t *restrict in, size_t n) {
  size_t i = 0;
#if defined(__AVX2__)
  for (; i + 32 <= n; i += 32) _mm256_storeu_si256((__m256i *)(out + i), _mm256_loadu_si256((const __m256i *)(in + i)));
#elif defined(__SSE2__)
  for (; i + 16 <= n; i += 16) _mm_storeu_si128((__m128i *)(out + i), _mm_loadu_si128((const __m128i *)(in + i)));
#else
  memcpy(out, in, n); i = n;
#endif
  for (; i < n; i++) out[i] = in[i];
}

/* a mix as in a software skinning or particle loop: load, FMA-free arithmetic, compare, blend, convert, store */
void K(particle_mix)(float *restrict px, float *restrict vx, int32_t *restrict cell, const float *restrict ax, size_t n) {
  for (size_t i = 0; i < n; i++) {
    float v = vx[i] + ax[i] * 0.016f;
    float p = px[i] + v * 0.016f;
    if (p < 0.0f) { p = -p; v = -v * 0.5f; }
    if (p > 100.0f) { p = 200.0f - p; v = -v * 0.5f; }
    px[i] = p; vx[i] = v; cell[i] = (int32_t)(p * 0.32f);
  }
}
