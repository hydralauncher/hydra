/* avxlive: upper halves of YMM registers must survive wherever the program reads them later. A translator that
 * keeps them in memory and drops stores it takes for dead has to get these right: values carried around a loop, set on
 * one path and read on another, set before a loop and read after it, read by a called function, read through XSAVE and
 * through the thread's context, and cleared by vzeroupper. Every case computes the same thing with plain integers.
 * Prints one line for each case; ends with the number of wrong ones. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <immintrin.h>

#ifndef CONTEXT_XSTATE
#ifdef __x86_64__
#define CONTEXT_XSTATE 0x00100040
#else
#define CONTEXT_XSTATE 0x00010040
#endif
#endif

#define NOINLINE __attribute__((noinline))
#define AVX2 __attribute__((target("avx2,xsave")))

static int wrong;
static void check(const char *what, int ok) { printf("%s  %s\n", ok ? "ok  " : "FAIL", what); if (!ok) wrong++; }

static volatile int rounds = 1000;
static int32_t data[1024 + 8];

/* a value carried around the loop in both halves */
AVX2 NOINLINE static void carried(int32_t out[8]) {
  __m256i sum = _mm256_setr_epi32(1, 2, 3, 4, 5, 6, 7, 8);
  for (int i = 0; i < rounds; i++) sum = _mm256_add_epi32(_mm256_mullo_epi32(sum, _mm256_set1_epi32(3)), _mm256_loadu_si256((const __m256i *)(data + (i & 1023))));
  _mm256_storeu_si256((__m256i *)out, sum);
}
static void carried_plain(int32_t out[8]) {
  int32_t s[8] = {1, 2, 3, 4, 5, 6, 7, 8};
  for (int i = 0; i < rounds; i++) for (int j = 0; j < 8; j++) s[j] = (int32_t)((uint32_t)s[j] * 3u + (uint32_t)data[(i & 1023) + j]);
  memcpy(out, s, sizeof s);
}

/* one path overwrites a register whole, the other reads it: the store before the branch is needed on one of them */
AVX2 NOINLINE static void two_paths(int32_t out[8]) {
  __m256i a = _mm256_set1_epi32(7), b = _mm256_setr_epi32(8, 7, 6, 5, 4, 3, 2, 1);
  for (int i = 0; i < rounds; i++) {
    a = _mm256_add_epi32(a, _mm256_set1_epi32(i));
    if (data[i & 1023] & 1) a = _mm256_loadu_si256((const __m256i *)(data + (i & 1023)));
    else b = _mm256_xor_si256(b, a);
  }
  _mm256_storeu_si256((__m256i *)out, _mm256_add_epi32(a, b));
}
static void two_paths_plain(int32_t out[8]) {
  uint32_t a[8], b[8] = {8, 7, 6, 5, 4, 3, 2, 1};
  for (int j = 0; j < 8; j++) a[j] = 7;
  for (int i = 0; i < rounds; i++) {
    for (int j = 0; j < 8; j++) a[j] += (uint32_t)i;
    if (data[i & 1023] & 1) for (int j = 0; j < 8; j++) a[j] = (uint32_t)data[(i & 1023) + j];
    else for (int j = 0; j < 8; j++) b[j] ^= a[j];
  }
  for (int j = 0; j < 8; j++) out[j] = (int32_t)(a[j] + b[j]);
}

/* set before a loop that only works with other registers, read after it */
AVX2 NOINLINE static void across(int32_t out[8], int32_t *scratch) {
  __m256i keep = _mm256_loadu_si256((const __m256i *)(data + 5));
  for (int i = 0; i < rounds; i++) _mm256_storeu_si256((__m256i *)(scratch + (i & 255)), _mm256_slli_epi32(_mm256_loadu_si256((const __m256i *)(data + (i & 511))), 1));
  _mm256_storeu_si256((__m256i *)out, keep);
}

/* a function called from the loop reads the caller's register */
AVX2 NOINLINE static __m256i callee(__m256i x) { return _mm256_sub_epi32(x, _mm256_set1_epi32(1)); }
AVX2 NOINLINE static void through_call(int32_t out[8]) {
  __m256i v = _mm256_setr_epi32(10, 20, 30, 40, 50, 60, 70, 80);
  for (int i = 0; i < rounds; i++) { v = _mm256_add_epi32(v, _mm256_set1_epi32(2)); v = callee(v); }
  _mm256_storeu_si256((__m256i *)out, v);
}

/* XSAVE inside the loop reads every register's upper half out of the state */
AVX2 NOINLINE static int through_xsave(void) {
  static __attribute__((aligned(64))) uint8_t area[4096];
  int bad = 0;
  for (int i = 0; i < 64; i++) {
    __m256i v = _mm256_set1_epi32(0x1000 + i);
    __asm__ volatile("vmovdqa %0, %%ymm7" : : "x"(v) : "xmm7");
    _xsave(area, 7);
    /* the upper half of YMM7 is in the AVX part, at 576 + 7 * 16 */
    if (*(int32_t *)(area + 576 + 7 * 16) != 0x1000 + i) bad++;
  }
  return bad;
}

/* the thread's own context, as a debugger or a garbage collector reads it */
AVX2 NOINLINE static int through_context(void) {
  static __attribute__((aligned(64))) uint8_t buffer[8192];
  CONTEXT *context;
  DWORD length = sizeof buffer;
  DWORD64 mask;
  int bad = 0;
  if (!InitializeContext(buffer, CONTEXT_ALL | CONTEXT_XSTATE, &context, &length)) return -1;
  for (int i = 0; i < 16; i++) {
    __m256i v = _mm256_set1_epi32(0x2000 + i);
    __asm__ volatile("vmovdqa %0, %%ymm7" : : "x"(v) : "xmm7");
    SetXStateFeaturesMask(context, XSTATE_MASK_AVX);
    if (!GetThreadContext(GetCurrentThread(), context)) return -1;
    DWORD size = 0;
    int32_t *high = LocateXStateFeature(context, XSTATE_AVX, &size);
    if (!high || !GetXStateFeaturesMask(context, &mask)) return -1;
    /* a thread asking for its own context gets the state as of the call: the upper halves must be the ones just set */
    if (getenv("AVXLIVE_VERBOSE")) printf("  context: mask %llx size %lu high[7] %x want %x\n", (unsigned long long)mask, (unsigned long)size, high[7 * 4], 0x2000 + i);
    if (!(mask & XSTATE_MASK_AVX) || high[7 * 4] != 0x2000 + i) bad++;
  }
  return bad;
}

/* an exception handler reads the upper half that was set just before an invalid instruction, although the code
 * after it sets the register again without reading it */
static volatile int seen_high, seen_state;
static LONG CALLBACK on_fault(EXCEPTION_POINTERS *info) {
  if (info->ExceptionRecord->ExceptionCode != EXCEPTION_ILLEGAL_INSTRUCTION) return EXCEPTION_CONTINUE_SEARCH;
  DWORD size = 0;
  DWORD64 mask = 0;
  int32_t *high = LocateXStateFeature(info->ContextRecord, XSTATE_AVX, &size);
  seen_state = high && GetXStateFeaturesMask(info->ContextRecord, &mask) && (mask & XSTATE_MASK_AVX);
  seen_high = seen_state ? high[7 * 4] : 0;
#ifdef __x86_64__
  info->ContextRecord->Rip += 2;
#else
  info->ContextRecord->Eip += 2;
#endif
  return EXCEPTION_CONTINUE_EXECUTION;
}
AVX2 NOINLINE static int through_handler(void) {
  int bad = 0, reported = 0;
  void *handler = AddVectoredExceptionHandler(1, on_fault);
  for (int i = 0; i < 16; i++) {
    __m256i v = _mm256_set1_epi32(0x3000 + i), w = _mm256_set1_epi32(5);
    seen_state = 0;
    __asm__ volatile("vmovdqa %0, %%ymm7\n\tud2\n\tvmovdqa %1, %%ymm7" : : "x"(v), "x"(w) : "xmm7");
    if (seen_state) { reported++; if (seen_high != 0x3000 + i) bad++; }
  }
  RemoveVectoredExceptionHandler(handler);
  return reported ? bad : -1;
}

/* vzeroupper clears, and what was live before it stays gone */
AVX2 NOINLINE static void cleared(int32_t out[8]) {
  __m256i v = _mm256_set1_epi32(-1);
  __asm__ volatile("vmovdqa %0, %%ymm6" : : "x"(v) : "xmm6");
  for (int i = 0; i < rounds; i++) __asm__ volatile("vpaddd %%ymm6, %%ymm6, %%ymm6" : : : "xmm6");
  __asm__ volatile("vzeroupper" : : : "xmm6");
  __asm__ volatile("vmovdqu %%ymm6, (%0)" : : "r"(out) : "memory");
}

int main(void) {
  int32_t got[8], want[8], scratch[256 + 8];
  uint32_t seed = 7;
  for (int i = 0; i < 1024 + 8; i++) { seed = seed * 1664525u + 1013904223u; data[i] = (int32_t)(seed >> 3); }

  carried(got); carried_plain(want);
  check("a value carried around a loop", !memcmp(got, want, sizeof got));
  two_paths(got); two_paths_plain(want);
  check("overwritten on one path, read on the other", !memcmp(got, want, sizeof got));
  across(got, scratch);
  check("set before a loop, read after it", !memcmp(got, data + 5, sizeof got));
  through_call(got);
  for (int j = 0; j < 8; j++) want[j] = 10 * (j + 1) + rounds;
  check("read by a function called from the loop", !memcmp(got, want, sizeof got));
  check("read through XSAVE", through_xsave() == 0);
  int handler = through_handler();
  if (handler < 0) printf("note  an exception handler gets no upper halves here\n");
  else check("read by an exception handler", handler == 0);
  /* not counted: a thread that asks for its own context; Wine with FEX gives zeros there with or without the pass */
  int context = through_context();
  printf("note  a thread's own context %s\n", context == 0 ? "holds the upper halves" : "does not hold the upper halves");
  cleared(got);
  for (int j = 0; j < 8; j++) want[j] = j < 4 ? (int32_t)(0xffffffffu << (rounds > 31 ? 31 : rounds)) * (rounds > 31 ? 0 : 1) : 0;
  if (rounds > 31) for (int j = 0; j < 4; j++) want[j] = 0;
  check("cleared by vzeroupper", !memcmp(got, want, sizeof got));
  printf("%d wrong\n", wrong);
  return wrong;
}
