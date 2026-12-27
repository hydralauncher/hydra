/* The lab's test protocol. Every program prints line records on stdout:
 *
 *   @lab begin  {"program":..,"arch":..,"nonce":..,"scale":..}
 *   @lab phase  {"name":..,"at":"begin"|"end","qpc_us":..}
 *   @lab check  {"name":..,"ok":..,"got":..,"want":..}
 *   @lab metric {"name":..,"value":..,"unit":..,"better":"lower"|"higher"|"info"}
 *   @lab info   {"name":..,"value":..}
 *   @lab end    {"checks":..,"failed":..,"nonce":..}
 *
 * Exit codes: 0 every check passed, 1 a check failed, 2 bad arguments,
 * 3 the feature isn't there. A run only passes when the exit code, the end
 * record, its nonce and the number of checks all agree, so a program that dies
 * early, or an old log, can't look like a pass. Records are written with one
 * WriteFile each: the host stamps phases as they arrive and compares its clock
 * with the guest's. */
#ifndef LAB_H
#define LAB_H
#define WIN32_LEAN_AND_MEAN
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0A00
#endif
#include <windows.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#if defined(__x86_64__)
#define LAB_ARCH "x86_64"
#elif defined(__i386__)
#define LAB_ARCH "i386"
#else
#define LAB_ARCH "aarch64"
#endif

static char lab_nonce[64] = "none";
static int lab_full __attribute__((unused));
static volatile LONG lab_checks, lab_failed;
static LARGE_INTEGER lab_freq;

static void lab_line(const char *format, ...) {
  char text[2048];
  va_list args;
  va_start(args, format);
  int length = vsnprintf(text, sizeof text - 1, format, args);
  va_end(args);
  if (length < 0) return;
  if (length > (int)sizeof text - 2) length = sizeof text - 2;
  text[length++] = '\n';
  DWORD written;
  WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), text, (DWORD)length, &written, NULL);
}

static inline double lab_us(void) {
  LARGE_INTEGER now;
  QueryPerformanceCounter(&now);
  return (double)now.QuadPart * 1e6 / (double)lab_freq.QuadPart;
}

/* The value after `name`, or NULL. */
static inline const char *lab_option(int argc, char **argv, const char *name) {
  for (int i = 1; i + 1 < argc; i++)
    if (!strcmp(argv[i], name)) return argv[i + 1];
  return NULL;
}

static inline void lab_begin(const char *program, int argc, char **argv) {
  const char *nonce = lab_option(argc, argv, "--nonce");
  const char *scale = lab_option(argc, argv, "--scale");
  QueryPerformanceFrequency(&lab_freq);
  if (nonce) snprintf(lab_nonce, sizeof lab_nonce, "%s", nonce);
  lab_full = scale && !strcmp(scale, "full");
  lab_line("@lab begin {\"program\":\"%s\",\"arch\":\"" LAB_ARCH "\",\"nonce\":\"%s\",\"scale\":\"%s\"}",
           program, lab_nonce, lab_full ? "full" : "quick");
}

static inline void lab_phase(const char *name, int begin) {
  lab_line("@lab phase {\"name\":\"%s\",\"at\":\"%s\",\"qpc_us\":%.1f}", name, begin ? "begin" : "end", lab_us());
}

static inline int lab_check(const char *name, int ok, const char *want, const char *got_format, ...) {
  char got[256];
  va_list args;
  va_start(args, got_format);
  vsnprintf(got, sizeof got, got_format, args);
  va_end(args);
  InterlockedIncrement(&lab_checks);
  if (!ok) InterlockedIncrement(&lab_failed);
  lab_line("@lab check {\"name\":\"%s\",\"ok\":%s,\"got\":\"%s\",\"want\":\"%s\"}", name, ok ? "true" : "false", got, want);
  return ok;
}

static inline int lab_check_u64(const char *name, uint64_t got, uint64_t want) {
  char expected[32];
  snprintf(expected, sizeof expected, "%016llx", (unsigned long long)want);
  return lab_check(name, got == want, expected, "%016llx", (unsigned long long)got);
}

static inline void lab_metric(const char *name, double value, const char *unit, const char *better) {
  lab_line("@lab metric {\"name\":\"%s\",\"value\":%.6g,\"unit\":\"%s\",\"better\":\"%s\"}", name, value, unit, better);
}

static inline void lab_info(const char *name, const char *format, ...) {
  char value[512];
  va_list args;
  va_start(args, format);
  vsnprintf(value, sizeof value, format, args);
  va_end(args);
  for (char *c = value; *c; c++)
    if (*c == '"' || *c == '\\' || (unsigned char)*c < 32) *c = '/';
  lab_line("@lab info {\"name\":\"%s\",\"value\":\"%s\"}", name, value);
}

static inline int lab_end(void) {
  lab_line("@lab end {\"checks\":%ld,\"failed\":%ld,\"nonce\":\"%s\"}", lab_checks, lab_failed, lab_nonce);
  return lab_failed ? 1 : 0;
}

static inline int lab_compare_doubles(const void *a, const void *b) {
  double x = *(const double *)a, y = *(const double *)b;
  return (x > y) - (x < y);
}

static inline double lab_percentile(double *values, int count, double percent) {
  qsort(values, count, sizeof *values, lab_compare_doubles);
  int index = (int)(percent / 100.0 * (count - 1) + 0.5);
  return values[index];
}

/* Times `body`, which must leave its answer in `result`, and checks every
 * iteration's answer. Reports the median, and the first pass on its own:
 * that one includes translating the code. */
#define LAB_KERNEL(label, want, body)                                                      \
  do {                                                                                     \
    double times_[64];                                                                     \
    int rounds_ = lab_full ? 15 : 5, bad_ = 0;                                             \
    uint64_t result = 0, wrong_ = 0;                                                       \
    lab_phase(label, 1);                                                                   \
    for (int round_ = 0; round_ < rounds_; round_++) {                                     \
      double start_ = lab_us();                                                            \
      body;                                                                                \
      times_[round_] = (lab_us() - start_) / 1000.0;                                       \
      if (result != (uint64_t)(want)) bad_++, wrong_ = result;                             \
    }                                                                                      \
    lab_phase(label, 0);                                                                   \
    lab_check_u64(label, bad_ ? wrong_ : result, want);                                    \
    double first_ = times_[0];                                                             \
    lab_metric(label "_ms", lab_percentile(times_ + 1, rounds_ - 1, 50), "ms", "lower");   \
    lab_metric(label "_first_ms", first_, "ms", "info");                                   \
  } while (0)
#endif
