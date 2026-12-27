/* The control for the litmus tests: the same accesses as plain ARM loads and
 * stores, with no translation. Apple silicon is weakly ordered, so this must
 * show reordering, or the tests are too blunt to notice a broken translator. */
#include "../src/litmus.h"
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static litmus_state *state;
static atomic_int turn, done;
static int rounds;
static litmus_kind kind;

static void *other(void *unused) {
  (void)unused;
  for (int i = 1; i <= rounds; i++) {
    while (atomic_load(&turn) != i) {}
    litmus_side(state, kind, 1);
    atomic_store(&done, i);
  }
  return NULL;
}

static void *publish(void *unused) {
  (void)unused;
  stream_write(state, &done);
  return NULL;
}

int main(int argc, char **argv) {
  rounds = argc > 1 ? atoi(argv[1]) : 3000;
  state = aligned_alloc(16384, (sizeof *state + 16383) & ~(size_t)16383);
  for (kind = 0; kind < LITMUS_COUNT; kind++) {
    pthread_t thread;
    long weak = 0;
    atomic_store(&turn, 0), atomic_store(&done, 0);
    pthread_create(&thread, NULL, other, NULL);
    for (int i = 1; i <= rounds; i++) {
      memset(state, 0, sizeof *state);
      atomic_store(&turn, i);
      litmus_side(state, kind, 0);
      while (atomic_load(&done) != i) {}
      weak += litmus_weak(state, kind);
    }
    pthread_join(thread, NULL);
    printf("%s %ld %ld\n", litmus_names[kind], weak, (long)rounds * CELLS);
  }
  pthread_t thread;
  long long weak = 0, fresh = 0;
  memset(state, 0, sizeof *state);
  atomic_store(&done, 0);
  pthread_create(&thread, NULL, publish, NULL);
  for (int i = 0; i < rounds * 10; i++) weak += stream_read(state, &fresh);
  atomic_store(&done, 1);
  pthread_join(thread, NULL);
  printf("stream_mp %lld %lld\n", weak, fresh);
  return 0;
}
