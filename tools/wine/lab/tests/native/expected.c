/* Prints expected.h, computed by a native build of kernels.h. */
#include "../src/kernels.h"
#include <stdio.h>
#include <stdlib.h>

int main(void) {
  uint8_t *data = malloc(SHA_BYTES);
  uint32_t *words = malloc(CHASE_COUNT * 4);
  float *vectors = malloc(TRANSFORM_COUNT * 16);
  sha_fill(data);
  puts("/* Written by tests/native/expected.c. Don't edit it: `lab selftest` checks it. */");
#define SHOW(name, value) printf("#define EXPECT_" name " 0x%016llxull\n", (unsigned long long)(value))
  SHOW("SHA256", sha256(data, SHA_BYTES));
  SHOW("MULDIV", muldiv(MULDIV_ROUNDS));
  SHOW("SORT", branchy_sort(words, SORT_COUNT));
  SHOW("INTERPRETER", interpreter(VM_STEPS));
  SHOW("CHASE", chase(words, CHASE_COUNT, CHASE_STEPS));
  SHOW("NBODY", nbody(NBODY_STEPS));
  SHOW("TRANSFORM", transform(vectors, TRANSFORM_COUNT, TRANSFORM_PASSES));
  SHOW("MANDELBROT", mandelbrot(MANDELBROT_SIZE));
  return 0;
}
