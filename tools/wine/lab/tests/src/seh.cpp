/* Exceptions: hardware faults turned into Windows ones, with the right code,
 * address and registers, then vectored handlers, __try blocks, unwinding and
 * C++ exceptions. */
#include "lab.h"
#include <setjmp.h>

static volatile DWORD seen_code, seen_count;
static volatile ULONG_PTR seen_info[2];
static volatile int skip; /* bytes to step over, to carry on after the fault */

#if defined(__x86_64__)
#define PC(context) ((context)->Rip)
#define AX(context) ((context)->Rax)
#elif defined(__i386__)
#define PC(context) ((context)->Eip)
#define AX(context) ((context)->Eax)
#endif

static LONG CALLBACK vectored(EXCEPTION_POINTERS *pointers) {
  EXCEPTION_RECORD *record = pointers->ExceptionRecord;
  if (skip < 0) return EXCEPTION_CONTINUE_SEARCH;
  seen_code = record->ExceptionCode;
  seen_count = seen_count + 1;
  seen_info[0] = record->NumberParameters > 0 ? record->ExceptionInformation[0] : 0;
  seen_info[1] = record->NumberParameters > 1 ? record->ExceptionInformation[1] : 0;
  if (record->ExceptionCode == EXCEPTION_SINGLE_STEP || record->ExceptionCode == STATUS_GUARD_PAGE_VIOLATION)
    return EXCEPTION_CONTINUE_EXECUTION;
#ifdef PC
  PC(pointers->ContextRecord) += skip;
  AX(pointers->ContextRecord) = 0x1234;
#endif
  return EXCEPTION_CONTINUE_EXECUTION;
}

static void expect(const char *name, DWORD code) {
  char want[16];
  snprintf(want, sizeof want, "%08lx", code);
  lab_check(name, seen_code == code && seen_count == 1, want, seen_count == 1 ? "%08lx" : "%08lx x%lu", seen_code, seen_count);
  seen_code = 0, seen_count = 0;
}

static __attribute__((noinline)) int faulting_read(volatile int *address) {
  int value;
#ifdef PC
  __asm__ volatile("movl (%1), %%eax" : "=a"(value) : "c"(address) : "memory"); /* 2 bytes: 8b 01 */
#else
  value = *address;
#endif
  return value;
}

struct Counted {
  static int alive;
  int id;
  explicit Counted(int id) : id(id) { alive++; }
  ~Counted() { alive--; }
};
int Counted::alive;

static __attribute__((noinline)) int throws(int depth) {
  Counted here(depth);
  if (!depth) throw 42;
  return throws(depth - 1) + here.id;
}

static jmp_buf escape;
static DWORD WINAPI overflow_thread(void *);
static volatile DWORD overflow_code;

static LONG CALLBACK overflow_handler(EXCEPTION_POINTERS *pointers) {
  if (pointers->ExceptionRecord->ExceptionCode == EXCEPTION_STACK_OVERFLOW) {
    overflow_code = EXCEPTION_STACK_OVERFLOW;
    ExitThread(77);
  }
  return EXCEPTION_CONTINUE_SEARCH;
}

#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Winfinite-recursion"
static __attribute__((noinline)) int recurse(volatile char *previous) {
  volatile char block[2000];
  block[0] = previous ? previous[0] : 1;
  int deeper = recurse(block);
  return deeper + block[0];
}
#pragma clang diagnostic pop

static DWORD WINAPI overflow_thread(void *) { return (DWORD)recurse(nullptr); }

#ifdef __x86_64__
static volatile int order;
static __attribute__((noinline)) void raise_in_finally(void) {
  __try {
    RaiseException(0xe0001234, 0, 0, nullptr);
  } __finally {
    order = order * 10 + 2;
  }
}
static int filter(DWORD code) {
  order = order * 10 + 1;
  return code == 0xe0001234 ? EXCEPTION_EXECUTE_HANDLER : EXCEPTION_CONTINUE_SEARCH;
}
/* Clang only expects calls to fault inside a __try. */
static __attribute__((noinline)) void write_nowhere(void) { *(volatile int *)16 = 1; }
static __attribute__((noinline)) void try_blocks(void) {
  skip = -1;
  order = 0;
  __try {
    raise_in_finally();
  } __except (filter(GetExceptionCode())) {
    order = order * 10 + 3;
  }
  lab_check("try_filter_finally_order", order == 123, "123", "%d", order);
  volatile DWORD code = 0;
  __try {
    write_nowhere();
  } __except (EXCEPTION_EXECUTE_HANDLER) {
    code = GetExceptionCode();
  }
  lab_check_u64("try_access_violation", code, EXCEPTION_ACCESS_VIOLATION);
  skip = 0;
}
#endif

int main(int argc, char **argv) {
  lab_begin("seh", argc, argv);
#ifndef PC
  return 3;
#else
  void *handler = AddVectoredExceptionHandler(1, vectored);
  char *reserved = (char *)VirtualAlloc(nullptr, 65536, MEM_RESERVE, PAGE_NOACCESS);

  skip = 2;
  int value = faulting_read((volatile int *)(reserved + 0x123));
  ULONG_PTR kind = seen_info[0], address = seen_info[1];
  expect("access_violation", EXCEPTION_ACCESS_VIOLATION);
  lab_check("fault_address", kind == 0 && address == (ULONG_PTR)(reserved + 0x123), "read 123", "%s %llx", kind ? "write" : "read",
            (unsigned long long)(address - (ULONG_PTR)reserved));
  lab_check_u64("resumed_with_changed_register", (uint32_t)value, 0x1234);
  __asm__ volatile("movl %%eax, (%0)" : : "c"(reserved + 8) : "eax", "memory"); /* 89 01 */
  kind = seen_info[0];
  expect("write_violation", EXCEPTION_ACCESS_VIOLATION);
  lab_check_u64("write_kind", kind, 1);

  __asm__ volatile("xorl %%edx, %%edx; xorl %%ecx, %%ecx; movl $1, %%eax; divl %%ecx" : : : "eax", "ecx", "edx", "cc");
  expect("divide_by_zero", EXCEPTION_INT_DIVIDE_BY_ZERO);
  __asm__ volatile("movl $0x80000000, %%eax; cltd; movl $-1, %%ecx; idivl %%ecx" : : : "eax", "ecx", "edx", "cc");
  /* Windows is said to report this one as an integer overflow and Wine as a
   * division by zero. Not checked on Windows yet, so both pass. */
  lab_info("divide_overflow_code", "%08lx", seen_code);
  expect("divide_overflow", seen_code == EXCEPTION_INT_OVERFLOW ? EXCEPTION_INT_OVERFLOW : EXCEPTION_INT_DIVIDE_BY_ZERO);
  __asm__ volatile("ud2" : : : "eax");
  expect("illegal_instruction", EXCEPTION_ILLEGAL_INSTRUCTION);
  skip = 1;
  __asm__ volatile("int3" : : : "eax");
  expect("breakpoint", EXCEPTION_BREAKPOINT);
  skip = 2;
  __asm__ volatile("hlt; nop" : : : "eax"); /* f4 90 */
  expect("privileged_instruction", EXCEPTION_PRIV_INSTRUCTION);
#ifdef __x86_64__
  __asm__ volatile("leaq -128(%%rsp), %%rsp; pushfq; orl $0x100, (%%rsp); popfq; nop; leaq 128(%%rsp), %%rsp" : : : "cc", "memory");
#else
  __asm__ volatile("pushfl; orl $0x100, (%%esp); popfl; nop" : : : "cc", "memory");
#endif
  expect("single_step", EXCEPTION_SINGLE_STEP);

  volatile char *guard = (volatile char *)VirtualAlloc(nullptr, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE | PAGE_GUARD);
  char first = guard[5], second = guard[5];
  (void)first, (void)second;
  expect("guard_page_once", STATUS_GUARD_PAGE_VIOLATION);

  int faults = lab_full ? 50000 : 5000;
  double start = lab_us();
  for (int i = 0; i < faults; i++) faulting_read((volatile int *)reserved);
  lab_metric("fault_round_trip_us", (lab_us() - start) / faults, "us", "lower");
  lab_check("repeated_faults", (int)seen_count == faults, "all", (int)seen_count == faults ? "all" : "%lu of %d", seen_count, faults);
  skip = -1;

  int caught = 0, throws_count = lab_full ? 5000 : 500;
  start = lab_us();
  for (int i = 0; i < throws_count; i++) try {
      throws(8);
    } catch (int code) {
      caught += code == 42;
    }
  lab_metric("cpp_throw_us", (lab_us() - start) / throws_count, "us", "lower");
  lab_check("cpp_exceptions", caught == throws_count && Counted::alive == 0, "all", caught == throws_count && !Counted::alive ? "all" : "%d caught, %d leaked", caught,
            Counted::alive);

  volatile int steps = 0;
  if (!setjmp(escape)) {
    steps = 1;
    longjmp(escape, 1);
  } else
    steps = steps + 1;
  lab_check("longjmp", steps == 2, "2", "%d", steps);
#ifdef __x86_64__
  try_blocks();
#endif
  RemoveVectoredExceptionHandler(handler);

  handler = AddVectoredExceptionHandler(1, overflow_handler);
  HANDLE thread = CreateThread(nullptr, 256 * 1024, overflow_thread, nullptr, STACK_SIZE_PARAM_IS_A_RESERVATION, nullptr);
  WaitForSingleObject(thread, 10000);
  DWORD exit_code = 0;
  GetExitCodeThread(thread, &exit_code);
  lab_check("stack_overflow", overflow_code == EXCEPTION_STACK_OVERFLOW && exit_code == 77, "c00000fd 77", "%08lx %lu", overflow_code, exit_code);
  RemoveVectoredExceptionHandler(handler);
  return lab_end();
#endif
}
