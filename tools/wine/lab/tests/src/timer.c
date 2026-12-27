/* Clocks and sleeping. Frame limiters live on these. */
#include "lab.h"
#include <mmsystem.h>

typedef struct { LONGLONG backwards; LONGLONG last; } clock_state;
static volatile LONGLONG shared_clock;
static volatile LONG backwards;

static DWORD WINAPI clock_thread(void *rounds) {
  for (int i = 0; i < (int)(INT_PTR)rounds; i++) {
    LONGLONG published = InterlockedCompareExchange64(&shared_clock, 0, 0);
    LARGE_INTEGER now;
    QueryPerformanceCounter(&now);
    if (now.QuadPart < published) InterlockedIncrement(&backwards);
    while (published < now.QuadPart) {
      LONGLONG seen = InterlockedCompareExchange64(&shared_clock, now.QuadPart, published);
      if (seen == published) break;
      published = seen;
    }
  }
  return 0;
}

static void measure_sleep(const char *name, HANDLE timer, double target_us, int count, double most_us) {
  double late[512], early = 0;
  char label[64];
  if (count > 512) count = 512;
  for (int i = 0; i < count; i++) {
    double start = lab_us();
    if (timer) {
      LARGE_INTEGER due;
      due.QuadPart = -(LONGLONG)(target_us * 10);
      SetWaitableTimer(timer, &due, 0, NULL, NULL, FALSE);
      WaitForSingleObject(timer, INFINITE);
    } else
      Sleep((DWORD)(target_us / 1000));
    late[i] = lab_us() - start - target_us;
    if (late[i] < early) early = late[i];
  }
  double median = lab_percentile(late, count, 50), high = lab_percentile(late, count, 99);
  snprintf(label, sizeof label, "%s_late_median_us", name);
  lab_metric(label, median, "us", "lower");
  snprintf(label, sizeof label, "%s_late_p99_us", name);
  lab_metric(label, high, "us", "lower");
  /* A wait may be late; it can't come back a whole tick early. */
  snprintf(label, sizeof label, "%s_not_early", name);
  lab_check(label, early > -1000.0, "ok", early > -1000.0 ? "ok" : "%.0f us", early);
  snprintf(label, sizeof label, "%s_usable", name);
  lab_check(label, median < most_us, "ok", median < most_us ? "ok" : "%.0f us late", median);
}

int main(int argc, char **argv) {
  lab_begin("timer", argc, argv);
  int count = lab_full ? 400 : 60;
  lab_info("qpc_hz", "%lld", (long long)lab_freq.QuadPart);
  timeBeginPeriod(1);
  lab_phase("sleep", 1);
  measure_sleep("sleep_1ms", NULL, 1000, count, 20000);
  measure_sleep("sleep_16ms", NULL, 16000, count / 6, 20000);
  lab_phase("sleep", 0);
  HANDLE precise = CreateWaitableTimerExW(NULL, NULL, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
  lab_check("high_resolution_timer", precise != NULL, "1", "%d", precise != NULL);
  if (precise) measure_sleep("timer_500us", precise, 500, count, 20000);

  int calls = 200000;
  LARGE_INTEGER now;
  double start = lab_us();
  for (int i = 0; i < calls; i++) QueryPerformanceCounter(&now);
  lab_metric("qpc_ns", (lab_us() - start) * 1000.0 / calls, "ns", "lower");

  /* The three clocks agree over a stretch of real time. */
  FILETIME before, after;
  ULONGLONG tick = GetTickCount64();
  GetSystemTimePreciseAsFileTime(&before);
  start = lab_us();
#if defined(__x86_64__) || defined(__i386__)
  unsigned long long cycles = __builtin_ia32_rdtsc();
#endif
  Sleep(lab_full ? 1000 : 200);
  double qpc = lab_us() - start;
#if defined(__x86_64__) || defined(__i386__)
  cycles = __builtin_ia32_rdtsc() - cycles;
  lab_info("tsc_mhz", "%.1f", cycles / qpc);
#endif
  GetSystemTimePreciseAsFileTime(&after);
  double ticks = (GetTickCount64() - tick) * 1000.0;
  double wall = ((((ULONGLONG)after.dwHighDateTime << 32) | after.dwLowDateTime) - (((ULONGLONG)before.dwHighDateTime << 32) | before.dwLowDateTime)) / 10.0;
  int agree = ticks > qpc - 40000 && ticks < qpc + 40000 && wall > qpc - 5000 && wall < qpc + 5000;
  lab_check("clocks_agree", agree, "ok", agree ? "ok" : "qpc %.0f tick %.0f wall %.0f", qpc, ticks, wall);

  HANDLE threads[4];
  for (int i = 0; i < 4; i++) threads[i] = CreateThread(NULL, 0, clock_thread, (void *)(INT_PTR)(lab_full ? 500000 : 100000), 0, NULL);
  WaitForMultipleObjects(4, threads, TRUE, INFINITE);
  lab_check("qpc_never_goes_back", backwards == 0, "0", "%ld", backwards);
  timeEndPeriod(1);
  return lab_end();
}
