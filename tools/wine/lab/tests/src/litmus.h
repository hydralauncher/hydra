/* Memory-ordering litmus tests, with plain x86 moves (or plain ARM loads and
 * stores in the native control build). Two threads run the same round, spun up
 * together, over a batch of independent cells; the counts are of outcomes a
 * strongly ordered machine must never show (mp, lb, 2+2w, corr) or may show (sb). */
#ifndef LAB_LITMUS_H
#define LAB_LITMUS_H
#include <stdint.h>

#define CELLS 1024
#define STRIDE 32 /* ints: 128 bytes, a line on Apple silicon */
#define BARRIER() __asm__ volatile("" ::: "memory")
#define LOAD(p) (*(volatile int *)(p))
#define STORE(p, v) (*(volatile int *)(p) = (v))
#if defined(__x86_64__) || defined(__i386__)
#define FENCE() __asm__ volatile("mfence" ::: "memory")
#else
#define FENCE() __asm__ volatile("dmb ish" ::: "memory")
#endif

typedef enum { MP, SB, SB_FENCED, LB, TWO_WRITES, CORR, LITMUS_COUNT } litmus_kind;
static const char *const litmus_names[] = {"mp", "sb", "sb_fenced", "lb", "2+2w", "corr"};

typedef struct {
  int x[CELLS * STRIDE], y[CELLS * STRIDE], r0[CELLS], r1[CELLS];
} litmus_state;

/* x and y are walked in different orders, so the two accesses of a cell are
 * rarely both in the cache: that is when reordering shows. */
static inline int cell_y(int i) { return (i * 769 + 5) & (CELLS - 1); }

static void litmus_side(litmus_state *s, litmus_kind kind, int side) {
  for (int i = 0; i < CELLS; i++) {
    int *x = &s->x[i * STRIDE], *y = &s->y[cell_y(i) * STRIDE];
    switch (kind) {
      case MP:
        if (!side) { STORE(x, 1); BARRIER(); STORE(y, 1); }
        else { s->r0[i] = LOAD(y); BARRIER(); s->r1[i] = LOAD(x); }
        break;
      case SB:
        if (!side) { STORE(x, 1); BARRIER(); s->r0[i] = LOAD(y); }
        else { STORE(y, 1); BARRIER(); s->r1[i] = LOAD(x); }
        break;
      case SB_FENCED:
        if (!side) { STORE(x, 1); FENCE(); s->r0[i] = LOAD(y); }
        else { STORE(y, 1); FENCE(); s->r1[i] = LOAD(x); }
        break;
      case LB:
        if (!side) { s->r0[i] = LOAD(x); BARRIER(); STORE(y, 1); }
        else { s->r1[i] = LOAD(y); BARRIER(); STORE(x, 1); }
        break;
      case TWO_WRITES:
        if (!side) { STORE(x, 1); BARRIER(); STORE(y, 2); }
        else { STORE(y, 1); BARRIER(); STORE(x, 2); }
        break;
      default:
        if (!side) { STORE(x, 1); BARRIER(); STORE(x, 2); }
        else { s->r0[i] = LOAD(x); BARRIER(); s->r1[i] = LOAD(x); }
        break;
    }
  }
}

/* Rounds need both threads to set off together, and a slow handshake under a
 * translator can leave nothing overlapping, so that seeing nothing proves
 * nothing. In the stream neither thread waits: the writer publishes a rising
 * number to x and then to y, over and over; the reader must never find x behind
 * the y it read before. `fresh` counts the numbers it saw arrive. */
static void stream_write(litmus_state *s, const volatile void *stop) {
  for (int pass = 1; !*(const volatile int *)stop; pass++)
    for (int i = 0; i < CELLS; i++) {
      STORE(&s->x[i * STRIDE], pass);
      BARRIER();
      STORE(&s->y[cell_y(i) * STRIDE], pass);
    }
}

static int stream_read(litmus_state *s, long long *fresh) {
  int weak = 0;
  for (int i = 0; i < CELLS; i++) {
    int y = LOAD(&s->y[cell_y(i) * STRIDE]);
    BARRIER();
    int x = LOAD(&s->x[i * STRIDE]);
    weak += x < y;
    *fresh += y != s->r0[i];
    s->r0[i] = y;
  }
  return weak;
}

static int litmus_weak(litmus_state *s, litmus_kind kind) {
  int weak = 0;
  for (int i = 0; i < CELLS; i++) {
    int x = s->x[i * STRIDE], y = s->y[cell_y(i) * STRIDE], a = s->r0[i], b = s->r1[i];
    switch (kind) {
      case MP: weak += a == 1 && b == 0; break;
      case SB:
      case SB_FENCED: weak += a == 0 && b == 0; break;
      case LB: weak += a == 1 && b == 1; break;
      case TWO_WRITES: weak += x == 1 && y == 1; break;
      default: weak += a > b; break;
    }
  }
  return weak;
}
#endif
