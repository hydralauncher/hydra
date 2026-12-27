/* What x86 guarantees and a translator may lose. Prints a line for each check; "bench" times them. */
#include <windows.h>
#include <emmintrin.h>
#include <setjmp.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static int failures;
static void check(const char *name, int ok, const char *format, ...)
{
    va_list args;
    printf("%s %-28s ", ok ? "ok  " : "FAIL", name);
    va_start(args, format); vprintf(format, args); va_end(args);
    printf("\n"); fflush(stdout);
    failures += !ok;
}
static double now(void) { LARGE_INTEGER t, f; QueryPerformanceCounter(&t); QueryPerformanceFrequency(&f); return t.QuadPart * 1e9 / f.QuadPart; }

/* code that changes, never flushed */
typedef int (*function)(void);
static void emit(unsigned char *code, int value) { code[0] = 0xb8; memcpy(code + 1, &value, 4); code[5] = 0xc3; }
static int stale(unsigned char *code, unsigned char *write_to, int count)
{
    int i, wrong = 0;
    for (i = 0; i < count; i++) { emit(write_to, i * 7); wrong += ((function)code)() != i * 7; }
    return wrong;
}
static volatile LONG turn;
static unsigned char *shared;
static DWORD WINAPI patcher(void *arg)
{
    for (int i = 1; i <= 2000; i++) { while (turn != i * 2 - 1) YieldProcessor(); emit(shared, i); InterlockedExchange(&turn, i * 2); }
    return 0;
}
static void smc(void)
{
    unsigned char *code = VirtualAlloc(NULL, 0x10000, MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    DWORD old; int i, wrong;
    HANDLE thread;

    VirtualAlloc(code, 0x4000, MEM_COMMIT, PAGE_EXECUTE_READWRITE);
    wrong = stale(code, code, 1000);
    check("patched code", !wrong, "%d of 1000 stale", wrong);
    wrong = stale(code + 0x3ff0, code + 0x3ff0, 1000);
    check("patched, last guest page", !wrong, "%d of 1000 stale", wrong);

    /* The neighbours turn into writable data after the code was translated. */
    code = VirtualAlloc(NULL, 0x10000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    emit(code, 1); wrong = ((function)code)() != 1;
    VirtualProtect(code + 0x1000, 0x3000, PAGE_READWRITE, &old);
    wrong += stale(code, code, 1000);
    code[0x1000] = 1;
    check("patched, beside data", !wrong, "%d of 1000 stale", wrong);

    /* A heap that grows: the next page is committed after the code was translated. */
    code = VirtualAlloc(NULL, 0x10000, MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    for (i = wrong = 0; i < 4; i++) {
        VirtualAlloc(code + i * 0x1000, 0x1000, MEM_COMMIT, PAGE_EXECUTE_READWRITE);
        wrong += stale(code, code, 100) + stale(code + i * 0x1000 + 64, code + i * 0x1000 + 64, 100);
        emit(code, 5); ((function)code)();
    }
    check("patched, growing heap", !wrong, "%d of 800 stale", wrong);

    /* One block that patches the instruction behind it: mov byte [rip+1], 7 ; mov eax, imm32 ; ret */
    static const unsigned char inline_patch[] = { 0xc6, 0x05, 0x01, 0, 0, 0, 7, 0xb8, 0, 0, 0, 0, 0xc3 };
    for (i = wrong = 0; i < 100; i++) { memcpy(code + 0x100, inline_patch, sizeof(inline_patch)); wrong += ((function)(code + 0x100))() != 7; }
    check("patches the next instruction", !wrong, "%d of 100 stale", wrong);

    shared = code + 0x200; emit(shared, 0);
    thread = CreateThread(NULL, 0, patcher, NULL, 0, NULL);
    for (i = 1, wrong = 0; i <= 2000; i++) { InterlockedExchange(&turn, i * 2 - 1); while (turn != i * 2) YieldProcessor(); wrong += ((function)shared)() != i; }
    WaitForSingleObject(thread, INFINITE);
    check("patched by another thread", !wrong, "%d of 2000 stale", wrong);
}

/* locked operations across a cache line */
static __declspec(align(64)) char split[256];
static DWORD WINAPI hammer(void *arg)
{
    for (int i = 0; i < 50000; i++) {
        __asm__ volatile("lock incl %0" : "+m"(*(int *)(split + 62)) : : "cc");
        __asm__ volatile("lock incq %0" : "+m"(*(long long *)(split + 124)) : : "cc");
    }
    return 0;
}
static void split_locks(void)
{
    HANDLE threads[4]; int i, a; long long b;
    for (i = 0; i < 4; i++) threads[i] = CreateThread(NULL, 0, hammer, NULL, 0, NULL);
    WaitForMultipleObjects(4, threads, TRUE, INFINITE);
    memcpy(&a, split + 62, 4); memcpy(&b, split + 124, 8);
    check("split locks", a == 200000 && b == 200000, "%d and %lld of 200000", a, b);
}

/* divides; the state at the fault has to be that from before the instruction */
static jmp_buf escape; static DWORD code_seen; static CONTEXT seen;
static LONG CALLBACK handler(EXCEPTION_POINTERS *e)
{
    code_seen = e->ExceptionRecord->ExceptionCode; seen = *e->ContextRecord;
    e->ContextRecord->Rip += *(unsigned char *)e->ContextRecord->Rip == 0x48 ? 3 : *(unsigned char *)e->ContextRecord->Rip == 0x66 ? 3 : 2;
    return EXCEPTION_CONTINUE_EXECUTION;
}
#define DIVIDE(name, insn, hi, lo, by, want_code, want_lo, want_hi) do { \
    unsigned long long a = (lo), d = (hi), c = (by); code_seen = 0; \
    __asm__ volatile(insn : "+a"(a), "+d"(d), "+c"(c) : : "cc"); \
    check(name, code_seen == (want_code) && a == (unsigned long long)(want_lo) && d == (unsigned long long)(want_hi) && \
        (!code_seen || (seen.Rax == (lo) && seen.Rdx == (hi) && seen.Rcx == (by))), "%08lx, rax %llx, rdx %llx", code_seen, a, d); } while (0)
#define OVER EXCEPTION_INT_OVERFLOW
#define ZERO EXCEPTION_INT_DIVIDE_BY_ZERO
static void divides(void)
{
    const unsigned long long min64 = 1ull << 63, m1 = ~0ull;
    void *h = AddVectoredExceptionHandler(1, handler);
    DIVIDE("div8", "divb %%cl", 0, 0x1fe, 2, 0, 0xff, 0);
    DIVIDE("div8 overflow", "divb %%cl", 0, 0x200, 2, OVER, 0x200, 0);
    DIVIDE("div8 zero", "divb %%cl", 0, 0x200, 0, ZERO, 0x200, 0);
    DIVIDE("idiv8", "idivb %%cl", 0, 0xff01, 0x02, 0, 0xff81, 0);
    DIVIDE("idiv8 overflow", "idivb %%cl", 0, 0x100, 2, OVER, 0x100, 0);
    DIVIDE("idiv8 -128", "idivb %%cl", 0, 0xff00, 2, 0, 0x80, 0);
    DIVIDE("div16", "divw %%cx", 1, 0, 2, 0, 0x8000, 0);
    DIVIDE("div16 overflow", "divw %%cx", 2, 0, 2, OVER, 0, 2);
    DIVIDE("idiv16 -32768", "idivw %%cx", 0xffff, 0, 2, 0, 0x8000, 0);
    DIVIDE("idiv16 overflow", "idivw %%cx", 1, 0, 2, OVER, 0, 1);
    DIVIDE("div32", "divl %%ecx", 1, 5, 2, 0, 0x80000002, 1);
    DIVIDE("div32 overflow", "divl %%ecx", 2, 5, 2, OVER, 5, 2);
    DIVIDE("idiv32 min / -1", "idivl %%ecx", 0xffffffff, 0x80000000, 0xffffffff, OVER, 0x80000000, 0xffffffff);
    DIVIDE("idiv32 min / 1", "idivl %%ecx", 0xffffffff, 0x80000000, 1, 0, 0x80000000, 0);
    DIVIDE("idiv32 overflow", "idivl %%ecx", 1, 0, 2, OVER, 0, 1);
    DIVIDE("div64", "divq %%rcx", 1, 4, 2, 0, min64 + 2, 0);
    DIVIDE("div64 overflow", "divq %%rcx", 2, 4, 2, OVER, 4, 2);
    DIVIDE("div64 zero", "divq %%rcx", 2, 4, 0, ZERO, 4, 2);
    DIVIDE("idiv64 min / -1", "idivq %%rcx", m1, min64, m1, OVER, min64, m1);
    DIVIDE("idiv64 long -2^63", "idivq %%rcx", m1, 0, 2, 0, min64, 0);
    DIVIDE("idiv64 long 2^63", "idivq %%rcx", 1, 0, 2, OVER, 0, 1);
    DIVIDE("idiv64 long overflow", "idivq %%rcx", 5, 0, 2, OVER, 0, 5);
    DIVIDE("idiv64 long", "idivq %%rcx", m1, 5, 7, 0, 0xdb6db6db6db6db6full, 0xfffffffffffffffcull);
    RemoveVectoredExceptionHandler(h);
}
static void cdq_divide(void)
{
    /* the usual forms, which need no upper half */
    void *h = AddVectoredExceptionHandler(1, handler); volatile int a = INT_MIN, b = -1; int q = a;
    code_seen = 0; __asm__ volatile("cltd; idivl %1" : "+a"(q) : "c"(b) : "edx", "cc");
    check("cdq; idiv32 min / -1", code_seen == OVER, "%08lx", code_seen);
    code_seen = 0; q = -7; __asm__ volatile("cltd; idivl %1" : "+a"(q) : "c"(b) : "edx", "cc");
    check("cdq; idiv32 -7 / -1", !code_seen && q == 7, "%08lx, %d", code_seen, q);
    RemoveVectoredExceptionHandler(h);
}

static uint32_t bits(__m128 v) { uint32_t u; _mm_store_ss((float *)&u, v); return u; }
static void sse(void)
{
    volatile float zero = 0, one = 1, three = 3, tiny = 1e-40f; unsigned csr = _mm_getcsr(), f; volatile float sink;
    check("0/0 is the negative NaN", bits(_mm_div_ss(_mm_set_ss(zero), _mm_set_ss(zero))) == 0xffc00000, "%08x", bits(_mm_div_ss(_mm_set_ss(zero), _mm_set_ss(zero))));
#define FLAGS(name, expr, want) do { _mm_setcsr(csr & ~0x3f); sink = _mm_cvtss_f32(expr); f = _mm_getcsr() & 0x3f; check(name, f == (want), "%02x, want %02x", f, want); } while (0)
    FLAGS("flags: none", _mm_add_ss(_mm_set_ss(one), _mm_set_ss(one)), 0);
    FLAGS("flags: inexact", _mm_div_ss(_mm_set_ss(one), _mm_set_ss(three)), 0x20);
    FLAGS("flags: divide by zero", _mm_div_ss(_mm_set_ss(one), _mm_set_ss(zero)), 4);
    FLAGS("flags: invalid", _mm_div_ss(_mm_set_ss(zero), _mm_set_ss(zero)), 1);
    _mm_setcsr((csr & ~0x3f) | 0x15); f = _mm_getcsr() & 0x3f;
    check("flags: written and read", f == 0x15, "%02x", f);
    _mm_setcsr((csr & ~0x3f) | 0x8000); /* flush results, but not operands, to zero */
    f = bits(_mm_mul_ss(_mm_set_ss(tiny), _mm_set_ss(1e10f)));
    check("FTZ keeps tiny operands", f != 0, "%08x", f);
    _mm_setcsr((csr & ~0x3f) | 0x40);
    f = bits(_mm_mul_ss(_mm_set_ss(tiny), _mm_set_ss(1e10f)));
    check("DAZ drops tiny operands", f == 0, "%08x", f);
    _mm_setcsr(csr); (void)sink;
}

/* What games ask for many times a frame must not fault or call the server. The limits are far above the good cost. */
static void polls(void)
{
    volatile ULONGLONG sink; char pad[64]; double t; int i;
    DWORD (WINAPI *state)(DWORD, void *) = (void *)GetProcAddress(LoadLibraryA("xinput1_4.dll"), "XInputGetState");
    check("clock page at 0x7ffe0000", *(volatile DWORD *)0x7ffe0320 - GetTickCount() + 100 < 200, "%lu, GetTickCount %lu", *(volatile DWORD *)0x7ffe0320, GetTickCount());
#define COST(name, limit, call) do { t = now(); for (i = 0; i < 20000; i++) call; t = (now() - t) / 20000; check(name, t < limit, "%.0f ns, limit %d", t, limit); } while (0)
    COST("GetTickCount cost", 1000, sink = GetTickCount());
    COST("GetTickCount64 cost", 1000, sink = GetTickCount64());
    check("xinput1_4", state != NULL, "%p", state); if (!state) return;
    state(0, pad);
    COST("empty XInput slot cost", 2000, state(0, pad));
}

static void bench(void)
{
    volatile DWORD sink; volatile int a = 1000003, b = 7; int i, j; double t, best; unsigned char *code;
#define TIME(name, count, body) do { best = 1e30; for (j = 0; j < 7; j++) { t = now(); for (i = 0; i < count; i++) { body; } t = (now() - t) / count; if (t < best) best = t; } printf("bench %-28s %8.2f ns\n", name, best); } while (0)
    TIME("GetCurrentThreadId", 2000000, sink = GetCurrentThreadId());
    HMODULE k = GetModuleHandleA("kernel32"); DWORD (WINAPI *tid)(void) = (void *)GetProcAddress(k, "GetProcessHeap");
    TIME("GetProcessHeap", 2000000, sink = tid());
    CRITICAL_SECTION cs; InitializeCriticalSection(&cs);
    TIME("Enter+LeaveCriticalSection", 1000000, EnterCriticalSection(&cs); LeaveCriticalSection(&cs));
    TIME("idiv32", 5000000, a = a / b + 1000003);
    TIME("div64", 5000000, a = (unsigned)((unsigned long long)a * 12345678901ull / (unsigned)b) | 1);
    TIME("STMXCSR", 2000000, sink = _mm_getcsr());
    TIME("LDMXCSR", 1000000, _mm_setcsr(0x1f80));
    TIME("split lock", 20000, __asm__ volatile("lock incl %0" : "+m"(*(int *)(split + 62)) : : "cc"));
    code = VirtualAlloc(NULL, 0x10000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    TIME("patch and call", 1000, emit(code, i); ((function)code)());
    DWORD old; VirtualProtect(code + 0x1000, 0x3000, PAGE_READWRITE, &old);
    TIME("patch and call, beside data", 1000, emit(code, i); ((function)code)());
    TIME("call, beside data", 1000000, ((function)code)());
    code = VirtualAlloc(NULL, 0x10000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE); emit(code, 1);
    TIME("call", 1000000, ((function)code)());
}

int main(int argc, char **argv)
{
    if (argc > 1) { bench(); return 0; }
    smc(); split_locks(); divides(); cdq_divide(); sse(); polls();
    printf("%s: %d failures\n", failures ? "FAILED" : "PASSED", failures);
    return failures != 0;
}
