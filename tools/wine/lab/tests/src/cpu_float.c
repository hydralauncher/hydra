/* Floating point: speed, and the corners where x86 and ARM disagree. The
 * expected values in the edge cases come from the Intel SDM. */
#include "lab.h"
#include "kernels.h"
#include "expected.h"

#if defined(__x86_64__) || defined(__i386__)
#include <emmintrin.h>
static uint32_t bits32(float value) {
  uint32_t bits;
  memcpy(&bits, &value, 4);
  return bits;
}

static float from32(uint32_t bits) {
  float value;
  memcpy(&value, &bits, 4);
  return value;
}

static void sse_edges(void) {
  volatile float huge = 1e20f, one = 1.0f, two_and_half = 2.5f, minus = -2.5f, zero = 0.0f;
  volatile float quiet = from32(0x7fc00001), small = from32(0x00000100);
  volatile double big = 1e300;
  /* Out of range gives the "integer indefinite", where ARM saturates. */
  lab_check_u64("cvttss2si_overflow", (uint32_t)_mm_cvttss_si32(_mm_set_ss(huge)), 0x80000000u);
  lab_check_u64("cvttss2si_nan", (uint32_t)_mm_cvttss_si32(_mm_set_ss(quiet)), 0x80000000u);
  lab_check_u64("cvttsd2si_overflow", (uint32_t)_mm_cvttsd_si32(_mm_set_sd(big)), 0x80000000u);
  /* minss and maxss return the second operand when either is NaN. */
  lab_check_u64("minss_nan_first", bits32(_mm_cvtss_f32(_mm_min_ss(_mm_set_ss(quiet), _mm_set_ss(one)))), bits32(1.0f));
  lab_check_u64("minss_nan_second", bits32(_mm_cvtss_f32(_mm_min_ss(_mm_set_ss(one), _mm_set_ss(quiet)))), 0x7fc00001u);
  lab_check_u64("maxss_signed_zero", bits32(_mm_cvtss_f32(_mm_max_ss(_mm_set_ss(zero), _mm_set_ss(-zero)))), 0x80000000u);
  /* 0/0 makes the negative default NaN on x86, the positive one on ARM. */
  lab_check_u64("default_nan_sign", bits32(_mm_cvtss_f32(_mm_div_ss(_mm_set_ss(zero), _mm_set_ss(zero)))), 0xffc00000u);
  unsigned saved = _mm_getcsr();
  static const struct { const char *name; unsigned mode; int up, down; } modes[] = {
      {"round_nearest", 0x0000, 2, -2}, {"round_down", 0x2000, 2, -3}, {"round_up", 0x4000, 3, -2}, {"round_zero", 0x6000, 2, -2}};
  for (int i = 0; i < 4; i++) {
    _mm_setcsr((saved & ~0x6000u) | modes[i].mode);
    int up = _mm_cvtss_si32(_mm_set_ss(two_and_half)), down = _mm_cvtss_si32(_mm_set_ss(minus));
    _mm_setcsr(saved);
    char want[32];
    snprintf(want, sizeof want, "%d %d", modes[i].up, modes[i].down);
    lab_check(modes[i].name, up == modes[i].up && down == modes[i].down, want, "%d %d", up, down);
  }
  _mm_setcsr(saved & ~0x8040u);
  uint32_t kept = bits32(_mm_cvtss_f32(_mm_mul_ss(_mm_set_ss(small), _mm_set_ss(one))));
  _mm_setcsr(saved | 0x8040u); /* flush to zero, denormals are zero */
  uint32_t flushed = bits32(_mm_cvtss_f32(_mm_mul_ss(_mm_set_ss(small), _mm_set_ss(one))));
  _mm_setcsr(saved & ~0x3fu);
  volatile __m128 inexact = _mm_div_ss(_mm_set_ss(one), _mm_set_ss(3.0f));
  (void)inexact;
  unsigned flags = _mm_getcsr() & 0x3f;
  _mm_setcsr(saved);
  lab_check_u64("denormal_kept", kept, 0x100);
  lab_check_u64("denormal_flushed", flushed, 0);
  lab_check_u64("mxcsr_inexact_flag", flags, 0x20);
}

static void set_x87(unsigned short control) { __asm__ volatile("fldcw %0" : : "m"(control)); }

static void x87_edges(void) {
  unsigned short saved;
  __asm__ volatile("fnstcw %0" : "=m"(saved));
  lab_info("x87_control_word", "%04x", saved);
  volatile double one = 1.0, tiny = 0x1p-60, wide_result, narrow_result;
  set_x87(0x037f); /* 64-bit significand: 2^-60 survives beside 1 */
  __asm__ volatile("fldl %1; faddl %2; fsubl %1; fstpl %0" : "=m"(wide_result) : "m"(one), "m"(tiny) : "st");
  set_x87(0x027f); /* 53-bit: it is rounded away */
  __asm__ volatile("fldl %1; faddl %2; fsubl %1; fstpl %0" : "=m"(narrow_result) : "m"(one), "m"(tiny) : "st");
  lab_check_u64("x87_80bit_precision", bits_of(wide_result), bits_of(0x1p-60));
  lab_check_u64("x87_53bit_precision", bits_of(narrow_result), 0);
  /* A 64-bit integer copy through the x87 stack, as old memcpy code does. */
  volatile int64_t from = 0x7edcba9876543211ll, to = 0;
  set_x87(0x037f);
  __asm__ volatile("fildll %1; fistpll %0" : "=m"(to) : "m"(from) : "st");
  lab_check_u64("x87_integer_copy", (uint64_t)to, (uint64_t)from);
  set_x87(saved);
}

/* The series for pi/4 on the x87 stack: old 32-bit games do their maths there.
 * The answer is exact to the bit at 53-bit precision, because every step is
 * then a correctly rounded double operation. */
static NOINLINE uint64_t x87_series(int terms) {
  volatile double sum = 0;
  double sign = 1.0, divisor = 1.0, two = 2.0;
  unsigned short saved;
  __asm__ volatile("fnstcw %0" : "=m"(saved));
  set_x87(0x027f);
  __asm__ volatile("fldz\n1:\n\tfldl %[sign]\n\tfdivl %[divisor]\n\tfaddp\n\t"
                   "fldl %[sign]\n\tfchs\n\tfstpl %[sign]\n\t"
                   "fldl %[divisor]\n\tfaddl %[two]\n\tfstpl %[divisor]\n\t"
                   "decl %[terms]\n\tjnz 1b\n\tfstpl %[sum]"
                   : [sum] "=m"(sum), [sign] "+m"(sign), [divisor] "+m"(divisor), [terms] "+r"(terms)
                   : [two] "m"(two) : "st", "st(1)", "cc", "memory");
  set_x87(saved);
  return bits_of(sum);
}

static uint64_t plain_series(int terms) {
  double sum = 0, sign = 1, divisor = 1;
  for (; terms > 0; terms--) sum += sign / divisor, sign = -sign, divisor += 2;
  return bits_of(sum);
}
#endif

int main(int argc, char **argv) {
  lab_begin("cpu_float", argc, argv);
  float *vectors = _aligned_malloc(TRANSFORM_COUNT * 16, 16);
  LAB_KERNEL("nbody", EXPECT_NBODY, result = nbody(NBODY_STEPS));
  LAB_KERNEL("transform", EXPECT_TRANSFORM, result = transform(vectors, TRANSFORM_COUNT, TRANSFORM_PASSES));
  LAB_KERNEL("mandelbrot", EXPECT_MANDELBROT, result = mandelbrot(MANDELBROT_SIZE));
#if defined(__x86_64__) || defined(__i386__)
  uint64_t series = plain_series(400000);
  LAB_KERNEL("x87", series, result = x87_series(400000));
  sse_edges();
  x87_edges();
#endif
  return lab_end();
}
