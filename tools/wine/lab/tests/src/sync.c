/* Kernel objects and locks between threads: what esync, msync and ntsync are
 * for, and where a wineserver round trip hurts. */
#include "lab.h"

static HANDLE ping, pong;
static int trips;
static SRWLOCK lock = SRWLOCK_INIT;
static CONDITION_VARIABLE changed = CONDITION_VARIABLE_INIT;
static int ball;

static DWORD WINAPI event_partner(void *unused) {
  (void)unused;
  for (int i = 0; i < trips; i++) SignalObjectAndWait(pong, ping, INFINITE, FALSE);
  return 0;
}

static DWORD WINAPI condition_partner(void *unused) {
  (void)unused;
  for (int i = 0; i < trips; i++) {
    AcquireSRWLockExclusive(&lock);
    while (ball != 1) SleepConditionVariableSRW(&changed, &lock, INFINITE, 0);
    ball = 0;
    ReleaseSRWLockExclusive(&lock);
    WakeConditionVariable(&changed);
  }
  return 0;
}

int main(int argc, char **argv) {
  lab_begin("sync", argc, argv);
  trips = lab_full ? 30000 : 4000;
  ping = CreateEventW(NULL, FALSE, FALSE, NULL);
  pong = CreateEventW(NULL, FALSE, FALSE, NULL);

  HANDLE thread = CreateThread(NULL, 0, event_partner, NULL, 0, NULL);
  lab_phase("events", 1);
  double start = lab_us();
  int completed = 0;
  for (; completed < trips; completed++) {
    if (WaitForSingleObject(pong, 5000) != WAIT_OBJECT_0) break;
    SetEvent(ping);
  }
  double spent = lab_us() - start;
  lab_phase("events", 0);
  lab_check("event_round_trips", completed == trips, "all", completed == trips ? "all" : "%d of %d", completed, trips);
  WaitForSingleObject(thread, 1000);
  lab_metric("event_round_trip_us", spent / trips, "us", "lower");

  thread = CreateThread(NULL, 0, condition_partner, NULL, 0, NULL);
  start = lab_us();
  for (completed = 0; completed < trips; completed++) {
    AcquireSRWLockExclusive(&lock);
    BOOL woken = TRUE;
    while (ball != 0 && woken) woken = SleepConditionVariableSRW(&changed, &lock, 5000, 0);
    ball = 1;
    ReleaseSRWLockExclusive(&lock);
    WakeConditionVariable(&changed);
    if (!woken) break;
  }
  lab_check("condition_round_trips", completed == trips, "all", completed == trips ? "all" : "%d of %d", completed, trips);
  lab_metric("condition_round_trip_us", (lab_us() - start) / trips, "us", "lower");
  WaitForSingleObject(thread, 1000);

  HANDLE mutex = CreateMutexW(NULL, FALSE, NULL), semaphore = CreateSemaphoreW(NULL, 0, 4, NULL);
  int calls = lab_full ? 100000 : 20000, right = 0;
  start = lab_us();
  for (int i = 0; i < calls; i++) right += WaitForSingleObject(mutex, INFINITE) == WAIT_OBJECT_0 && ReleaseMutex(mutex);
  lab_metric("mutex_us", (lab_us() - start) / calls, "us", "lower");
  lab_check("mutex", right == calls, "all", right == calls ? "all" : "%d of %d", right, calls);
  lab_check_u64("mutex_not_owned", ReleaseMutex(mutex) ? 0 : GetLastError(), ERROR_NOT_OWNER);
  LONG before = -1;
  int released = ReleaseSemaphore(semaphore, 3, &before) && before == 0;
  int over = !ReleaseSemaphore(semaphore, 2, NULL) && GetLastError() == ERROR_TOO_MANY_POSTS;
  lab_check("semaphore_limit", released && over, "1 1", "%d %d", released, over);

  HANDLE many[64];
  for (int i = 0; i < 64; i++) many[i] = CreateEventW(NULL, FALSE, FALSE, NULL);
  SetEvent(many[41]), SetEvent(many[17]);
  DWORD first = WaitForMultipleObjects(64, many, FALSE, 1000), second = WaitForMultipleObjects(64, many, FALSE, 1000);
  DWORD none = WaitForMultipleObjects(64, many, FALSE, 0);
  lab_check("wait_any_order", first == 17 && second == 41 && none == WAIT_TIMEOUT, "17 41 258", "%lu %lu %lu", first, second, none);
  /* A starved wineserver can take milliseconds for each, so time is the limit. */
  int polls = 0, most = lab_full ? 50000 : 10000;
  start = lab_us();
  for (; polls < most && lab_us() - start < 5e6; polls++) none |= WaitForMultipleObjects(64, many, FALSE, 0);
  lab_metric("wait_64_us", (lab_us() - start) / polls, "us", "lower");
  return lab_end();
}
