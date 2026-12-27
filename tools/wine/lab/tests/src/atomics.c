/* Atomics and memory ordering. x86 programs may count on total store order;
 * a translator that gives them ARM's ordering breaks them now and then, in ways
 * that look like random crashes. */
#include "lab.h"
#include "litmus.h"

static litmus_state *state;
static volatile LONG turn, done;
static int rounds;
static litmus_kind kind;

static DWORD WINAPI litmus_thread(void *unused) {
  (void)unused;
  for (LONG i = 1; i <= rounds; i++) {
    while (InterlockedCompareExchange(&turn, 0, 0) != i) YieldProcessor();
    litmus_side(state, kind, 1);
    InterlockedExchange(&done, i);
  }
  return 0;
}

static void run_litmus(void) {
  state = VirtualAlloc(NULL, sizeof *state, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
  rounds = lab_full ? 10000 : 700;
  for (kind = 0; kind < LITMUS_COUNT; kind++) {
    char label[64];
    LONG64 weak = 0;
    turn = done = 0;
    HANDLE thread = CreateThread(NULL, 0, litmus_thread, NULL, 0, NULL);
    for (LONG i = 1; i <= rounds; i++) {
      memset(state, 0, sizeof *state);
      InterlockedExchange(&turn, i);
      litmus_side(state, kind, 0);
      while (InterlockedCompareExchange(&done, 0, 0) != i) YieldProcessor();
      weak += litmus_weak(state, kind);
    }
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    snprintf(label, sizeof label, "litmus_%s", litmus_names[kind]);
    if (kind == SB) /* allowed, not required */
      lab_info("litmus_sb_seen", "%lld of %lld", (long long)weak, (long long)rounds * CELLS);
    else
      lab_check(label, weak == 0, "0", "%lld", (long long)weak);
  }
}

static DWORD WINAPI stream_thread(void *unused) {
  (void)unused;
  stream_write(state, &done);
  return 0;
}

static void run_stream(void) {
  long long fresh = 0, weak = 0, reads = 0;
  memset(state, 0, sizeof *state);
  done = 0;
  HANDLE thread = CreateThread(NULL, 0, stream_thread, NULL, 0, NULL);
  double end = lab_us() + (lab_full ? 2e6 : 2e5);
  while (lab_us() < end) weak += stream_read(state, &fresh), reads += CELLS;
  done = 1;
  WaitForSingleObject(thread, INFINITE);
  CloseHandle(thread);
  lab_info("stream_raced", "%lld fresh of %lld reads", fresh, reads);
  lab_check("stream_raced_enough", fresh >= 100000, "1", "%d", fresh >= 100000);
  lab_check("stream_mp", weak == 0, "0", "%lld", weak);
}

#define THREADS 4
static volatile LONG counter32, spin;
static volatile LONG64 counter64;
static LONG guarded; /* only touched under `spin` */
static int per_thread;
#if defined(__x86_64__) || defined(__i386__)
static __attribute__((aligned(64))) char split[128];
#endif

static DWORD WINAPI hammer(void *unused) {
  (void)unused;
  for (int i = 0; i < per_thread; i++) {
    InterlockedIncrement(&counter32);
    LONG64 old = counter64;
    for (;;) {
      LONG64 seen = InterlockedCompareExchange64(&counter64, old + 3, old);
      if (seen == old) break;
      old = seen;
    }
    /* A game's own spinlock: taken with xchg, released with a plain store. */
    while (InterlockedExchange(&spin, 1)) while (spin) YieldProcessor();
    guarded++;
    BARRIER();
    *(volatile LONG *)&spin = 0;
#if defined(__x86_64__) || defined(__i386__)
    if (!(i & 15)) __asm__ volatile("lock incl %0" : "+m"(*(int *)(split + 62)) : : "cc"); /* across a cache line */
#endif
  }
  return 0;
}

int main(int argc, char **argv) {
  lab_begin("atomics", argc, argv);
  run_litmus();
  run_stream();

  per_thread = lab_full ? 200000 : 40000;
  HANDLE threads[THREADS];
  lab_phase("contended", 1);
  double start = lab_us();
  for (int i = 0; i < THREADS; i++) threads[i] = CreateThread(NULL, 0, hammer, NULL, 0, NULL);
  WaitForMultipleObjects(THREADS, threads, TRUE, INFINITE);
  double spent = lab_us() - start;
  lab_phase("contended", 0);
  lab_check_u64("increments", (uint32_t)counter32, (uint32_t)(THREADS * per_thread));
  lab_check_u64("cmpxchg64", (uint64_t)counter64, 3ull * THREADS * per_thread);
  lab_check_u64("spinlock", (uint32_t)guarded, (uint32_t)(THREADS * per_thread));
#if defined(__x86_64__) || defined(__i386__)
  int total;
  memcpy(&total, split + 62, 4);
  lab_check_u64("split_line_lock", (uint32_t)total, (uint32_t)(THREADS * ((per_thread + 15) / 16)));
#endif
  lab_metric("contended_ns_per_round", spent * 1000.0 / (THREADS * per_thread), "ns", "lower");

  volatile LONG alone = 0;
  int count = 4000000;
  start = lab_us();
  for (int i = 0; i < count; i++) InterlockedIncrement(&alone);
  lab_metric("uncontended_ns", (lab_us() - start) * 1000.0 / count, "ns", "lower");
  lab_check_u64("uncontended", (uint32_t)alone, (uint32_t)count);
  return lab_end();
}
