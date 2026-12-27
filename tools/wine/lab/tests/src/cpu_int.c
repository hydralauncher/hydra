/* Integer work, and which CPU the program is told it runs on. */
#include "lab.h"
#include "kernels.h"
#include "expected.h"
#if defined(__x86_64__) || defined(__i386__)
#include <cpuid.h>
static void describe_cpu(void) {
  unsigned a, b, c, d;
  char text[49] = {0};
  __cpuid(0, a, b, c, d);
  memcpy(text, &b, 4), memcpy(text + 4, &d, 4), memcpy(text + 8, &c, 4);
  lab_info("cpu_vendor", "%s", text);
  memset(text, 0, sizeof text);
  __cpuid(0x80000000, a, b, c, d);
  if (a >= 0x80000004)
    for (unsigned i = 0; i < 3; i++) {
      __cpuid(0x80000002 + i, a, b, c, d);
      memcpy(text + 16 * i, &a, 4), memcpy(text + 16 * i + 4, &b, 4), memcpy(text + 16 * i + 8, &c, 4), memcpy(text + 16 * i + 12, &d, 4);
    }
  lab_info("cpu_brand", "%s", text);
  unsigned a7 = 0, b7 = 0, c7 = 0, d7 = 0;
  __cpuid(1, a, b, c, d);
  __cpuid_count(7, 0, a7, b7, c7, d7);
  lab_info("cpu_features", "sse3=%u ssse3=%u sse41=%u sse42=%u popcnt=%u aes=%u avx=%u f16c=%u fma=%u avx2=%u bmi1=%u bmi2=%u avx512f=%u cx16=%u",
           c & 1, c >> 9 & 1, c >> 19 & 1, c >> 20 & 1, c >> 23 & 1, c >> 25 & 1, c >> 28 & 1, c >> 29 & 1,
           c >> 12 & 1, b7 >> 5 & 1, b7 >> 3 & 1, b7 >> 8 & 1, b7 >> 16 & 1, c >> 13 & 1);
}
#else
static void describe_cpu(void) {}
#endif

int main(int argc, char **argv) {
  lab_begin("cpu_int", argc, argv);
  describe_cpu();
  SYSTEM_INFO system;
  GetSystemInfo(&system);
  lab_info("processors", "%lu", system.dwNumberOfProcessors);
  uint8_t *data = malloc(SHA_BYTES);
  uint32_t *words = malloc(CHASE_COUNT * 4);
  sha_fill(data);
  LAB_KERNEL("sha256", EXPECT_SHA256, result = sha256(data, SHA_BYTES));
  LAB_KERNEL("muldiv", EXPECT_MULDIV, result = muldiv(MULDIV_ROUNDS));
  LAB_KERNEL("sort", EXPECT_SORT, result = branchy_sort(words, SORT_COUNT));
  LAB_KERNEL("interpreter", EXPECT_INTERPRETER, result = interpreter(VM_STEPS));
  LAB_KERNEL("chase", EXPECT_CHASE, result = chase(words, CHASE_COUNT, CHASE_STEPS));
  return lab_end();
}
