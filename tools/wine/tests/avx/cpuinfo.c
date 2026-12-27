/* What the processor says it can do, as programs ask: CPUID leaves 1 and 7, XGETBV, and Windows' own answers. */
#include <windows.h>
#include <stdio.h>
#include <cpuid.h>
#include <immintrin.h>

#ifndef PF_AVX_INSTRUCTIONS_AVAILABLE
#define PF_AVX_INSTRUCTIONS_AVAILABLE 39
#define PF_AVX2_INSTRUCTIONS_AVAILABLE 40
#endif

static unsigned long long xgetbv0(void) { unsigned a, d; __asm__("xgetbv" : "=a"(a), "=d"(d) : "c"(0)); return ((unsigned long long)d << 32) | a; }

int main(void) {
  unsigned a, b, c, d, a7 = 0, b7 = 0, c7 = 0, d7 = 0;
  char brand[49] = {0};
  __cpuid(1, a, b, c, d);
  __cpuid_count(7, 0, a7, b7, c7, d7);
  for (unsigned i = 0; i < 3; i++) __cpuid(0x80000002 + i, *(unsigned *)(brand + i * 16), *(unsigned *)(brand + i * 16 + 4), *(unsigned *)(brand + i * 16 + 8), *(unsigned *)(brand + i * 16 + 12));
  printf("%d-bit, brand \"%s\"\n", (int)sizeof(void *) * 8, brand);
#define SAY(name, on) printf("  %-10s %s\n", name, (on) ? "yes" : "no")
  SAY("SSE4.2", c & (1u << 20)); SAY("POPCNT", c & (1u << 23)); SAY("AES", c & (1u << 25)); SAY("PCLMUL", c & (1u << 1));
  SAY("OSXSAVE", c & (1u << 27)); SAY("AVX", c & (1u << 28)); SAY("FMA", c & (1u << 12)); SAY("F16C", c & (1u << 29));
  SAY("AVX2", b7 & (1u << 5)); SAY("BMI1", b7 & (1u << 3)); SAY("BMI2", b7 & (1u << 8)); SAY("ERMS", b7 & (1u << 9));
  SAY("AVX512F", b7 & (1u << 16)); SAY("SHA", b7 & (1u << 29)); SAY("VAES", c7 & (1u << 9));
  if (c & (1u << 27)) printf("  XCR0 %#llx (%s)\n", xgetbv0(), (xgetbv0() & 6) == 6 ? "the system saves YMM" : "the system does not save YMM");
  printf("  Windows: AVX %d, AVX2 %d, enabled features %#llx\n", IsProcessorFeaturePresent(PF_AVX_INSTRUCTIONS_AVAILABLE),
         IsProcessorFeaturePresent(PF_AVX2_INSTRUCTIONS_AVAILABLE), (unsigned long long)GetEnabledXStateFeatures());
  return 0;
}
