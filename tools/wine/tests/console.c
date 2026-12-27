/* Exercises what a console program needs from the runtime and prints one
 * "ok"/"FAIL" line per check. The exit code is the number of failures. */
#define _WIN32_WINNT 0x0A00
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <math.h>
#if defined(__i386__) || defined(__x86_64__)
#include <cpuid.h>
#include <emmintrin.h>
#endif

static int failures;
#define CHECK(name, cond, ...) do { int ok_ = !!(cond); failures += !ok_; \
    printf("%-4s %-18s ", ok_ ? "ok" : "FAIL", name); printf(__VA_ARGS__); putchar('\n'); } while (0)

static const char *machine(USHORT m)
{
    switch (m) {
    case 0: return "none";
    case 0x14c: return "i386";
    case 0x8664: return "x86_64";
    case 0xaa64: return "arm64";
    default: return "?";
    }
}

static void arch(void)
{
    USHORT process = 0xffff, native = 0xffff;
    SYSTEM_INFO si, nsi;
    IMAGE_NT_HEADERS *nt = (void *)((char *)GetModuleHandleW(NULL) + ((IMAGE_DOS_HEADER *)GetModuleHandleW(NULL))->e_lfanew);
#if defined(__i386__)
    USHORT want = 0x14c;
#elif defined(__x86_64__)
    USHORT want = 0x8664;
#else
    USHORT want = 0xaa64;
#endif
    IsWow64Process2(GetCurrentProcess(), &process, &native);
    GetSystemInfo(&si); GetNativeSystemInfo(&nsi);
    CHECK("arch", nt->FileHeader.Machine == want && native == 0xaa64,
          "exe=%s wow64=%s host=%s pointers=%d page=%lu cpus=%lu arch=%u/%u", machine(nt->FileHeader.Machine),
          machine(process), machine(native), (int)sizeof(void *) * 8, si.dwPageSize, si.dwNumberOfProcessors,
          si.wProcessorArchitecture, nsi.wProcessorArchitecture);
#if defined(__i386__) || defined(__x86_64__)
    unsigned a, b, c, d, i; char vendor[13] = {0}, brand[49] = {0};
    __cpuid(0, a, b, c, d); memcpy(vendor, &b, 4); memcpy(vendor + 4, &d, 4); memcpy(vendor + 8, &c, 4);
    for (i = 0; i < 3; i++) __cpuid(0x80000002 + i, *(unsigned *)(brand + i * 16), *(unsigned *)(brand + i * 16 + 4),
                                    *(unsigned *)(brand + i * 16 + 8), *(unsigned *)(brand + i * 16 + 12));
    __cpuid(1, a, b, c, d);
    CHECK("cpuid", vendor[0], "%s / %s sse4.2=%d aes=%d avx=%d hypervisor=%d", vendor, brand,
          c >> 20 & 1, c >> 25 & 1, c >> 28 & 1, c >> 31);
#endif
}

/* threads, TLS and atomics */
static __declspec(thread) int tls_value = 7;
static volatile LONG locked_count; static volatile LONG64 locked64; static LONG plain; static CRITICAL_SECTION cs;
static DWORD WINAPI worker(void *arg)
{
    int i, id = (int)(INT_PTR)arg;
    if (tls_value != 7) return 1;
    tls_value = id;
    for (i = 0; i < 100000; i++) {
        InterlockedIncrement(&locked_count);
        InterlockedAdd64(&locked64, 0x100000001LL);
        if (!(i % 10)) { EnterCriticalSection(&cs); plain++; LeaveCriticalSection(&cs); }
        if (!(i % 25000)) Sleep(0);
    }
    return tls_value == id ? 0 : 2;
}

static void threads(void)
{
    enum { N = 16 };
    HANDLE t[N]; DWORD code, bad = 0; int i;
    InitializeCriticalSection(&cs);
    for (i = 0; i < N; i++) t[i] = CreateThread(NULL, 0, worker, (void *)(INT_PTR)(i + 100), 0, NULL);
    for (i = 0; i < N; i++) { WaitForSingleObject(t[i], INFINITE); GetExitCodeThread(t[i], &code); bad += code != 0; CloseHandle(t[i]); }
    CHECK("threads", !bad && locked_count == N * 100000 && locked64 == N * 100000 * 0x100000001LL && plain == N * 10000,
          "%d threads, atomic32=%ld atomic64=%llx locked=%ld bad=%lu", N, locked_count, (long long)locked64, plain, bad);
}

/* x86 guarantees that plain stores are seen in order; ARM does not */
static volatile LONG mp_data[64 * 1024], mp_flag; static volatile LONG mp_bad;
static DWORD WINAPI mp_reader(void *arg)
{
    LONG seen = 0, f;
    while (seen < 3000000) {
        f = mp_flag;
        if (mp_data[(f * 97) & 65535] < f) InterlockedIncrement(&mp_bad);
        seen = f;
    }
    return 0;
}

static void ordering(void)
{
#if defined(__i386__) || defined(__x86_64__)
    HANDLE t[3]; LONG i;
    for (i = 0; i < 3; i++) t[i] = CreateThread(NULL, 0, mp_reader, NULL, 0, NULL);
    for (i = 1; i <= 3000000; i++) { mp_data[(i * 97) & 65535] = i; mp_flag = i; }
    WaitForMultipleObjects(3, t, TRUE, INFINITE);
    CHECK("memory order", !mp_bad, "3000000 plain-store messages, %ld out of order", mp_bad);
#endif
}

/* exceptions */
static volatile LONG veh_code;
/* clang only guards calls inside __try, so the faults need functions of their own */
static volatile int sink; /* keeps the results used */
static __attribute__((noinline)) int fault(int kind)
{
    volatile int zero = 0;
    switch (kind) {
    case 0: return *(volatile int *)0x1234;
    case 1: *(volatile int *)0x5678 = 1; break;
    case 2:
#if defined(__aarch64__)
        RaiseException(EXCEPTION_INT_DIVIDE_BY_ZERO, 0, 0, NULL); /* sdiv does not trap */
#endif
        return 5 / zero;
    case 3: RaiseException(0xE0001234, 0, 0, NULL); break;
    case 4: __builtin_trap();
    case 5: *(volatile int *)GetModuleHandleW(NULL) = 1; break;
    }
    return 0;
}

static __attribute__((noinline)) int seh(int kind, DWORD *code, ULONG_PTR *addr)
{
#if defined(__x86_64__) || defined(__aarch64__)
    EXCEPTION_POINTERS *p = NULL;
    *code = 0; *addr = 0;
    __try {
        sink = fault(kind);
    } __except (p = GetExceptionInformation(), *code = p->ExceptionRecord->ExceptionCode,
                *addr = p->ExceptionRecord->NumberParameters > 1 ? p->ExceptionRecord->ExceptionInformation[1] : 0,
                EXCEPTION_EXECUTE_HANDLER) { return 1; }
#endif
    return 0;
}

static LONG WINAPI veh(EXCEPTION_POINTERS *p)
{
    if (p->ExceptionRecord->ExceptionCode != EXCEPTION_ACCESS_VIOLATION || p->ExceptionRecord->ExceptionInformation[1] != 0x4321)
        return EXCEPTION_CONTINUE_SEARCH;
    veh_code++;
#if defined(__i386__)
    p->ContextRecord->Eax = (DWORD)(DWORD_PTR)&failures; /* the faulting load goes through eax */
#elif defined(__x86_64__)
    p->ContextRecord->Rax = (DWORD64)&failures;
#else
    p->ContextRecord->X0 = (DWORD64)&failures;
#endif
    return EXCEPTION_CONTINUE_EXECUTION;
}

#if defined(__x86_64__) || defined(__i386__)
#if defined(__x86_64__)
#define REG(c, n) (c)->R##n
#define LEA "leaq 1f(%%rip),%%r8; movq %%r8,%0; "
#define DIV_CLOBBER , "r8"
#else
#define REG(c, n) (c)->E##n
#define LEA "movl $1f,%0; "
#define DIV_CLOBBER
#endif
static volatile ULONG_PTR divide_ip;
static int divide_faults, divide_exact;

/* Repairs the divisor and runs the divide again. */
static LONG WINAPI divide_veh(EXCEPTION_POINTERS *p)
{
    if (p->ExceptionRecord->ExceptionCode != EXCEPTION_INT_DIVIDE_BY_ZERO) return EXCEPTION_CONTINUE_SEARCH;
    divide_faults++;
    divide_exact += (ULONG_PTR)p->ExceptionRecord->ExceptionAddress == divide_ip
                    && REG(p->ContextRecord, ip) == divide_ip && REG(p->ContextRecord, ax) == 100
                    && REG(p->ContextRecord, dx) == 0 && REG(p->ContextRecord, cx) == 0;
    REG(p->ContextRecord, cx) = 7;
    return EXCEPTION_CONTINUE_EXECUTION;
}

static void divides(void)
{
    void *h = AddVectoredExceptionHandler(1, divide_veh);
    int right = 0, forms = 0;
    ULONG_PTR a, d, c;
#define DIVIDE(insn, quotient, remainder) \
    a = 100; d = c = 0; \
    __asm__ volatile(LEA "1: " insn : "=m"(divide_ip), "+a"(a), "+d"(d), "+c"(c) :: "cc" DIV_CLOBBER); \
    forms++; right += a == (quotient) && d == (remainder);
    DIVIDE("divb %%cl", 14 | 2 << 8, 0) DIVIDE("idivb %%cl", 14 | 2 << 8, 0)
    DIVIDE("divw %%cx", 14, 2) DIVIDE("idivw %%cx", 14, 2)
    DIVIDE("divl %%ecx", 14, 2) DIVIDE("idivl %%ecx", 14, 2)
#if defined(__x86_64__)
    DIVIDE("divq %%rcx", 14, 2) DIVIDE("idivq %%rcx", 14, 2)
#endif
    RemoveVectoredExceptionHandler(h);
    CHECK("divide forms", divide_faults == forms && divide_exact == forms && right == forms,
          "%d forms, %d faults, %d with exact state, %d right after resuming", forms, divide_faults, divide_exact, right);
}
#else
static void divides(void) {}
#endif

static void exceptions(void)
{
    DWORD code; ULONG_PTR addr; void *h; int value = -1;
#if defined(__x86_64__) || defined(__aarch64__)
    static const struct { const char *name; DWORD code; ULONG_PTR addr; } want[] = {
        { "seh read fault", 0xC0000005, 0x1234 }, { "seh write fault", 0xC0000005, 0x5678 },
        { "seh divide", 0xC0000094, 0 }, { "seh raise", 0xE0001234, 0 },
    };
    int i, hit;
    for (i = 0; i < 4; i++) { hit = seh(i, &code, &addr); CHECK(want[i].name, hit && code == want[i].code && addr == want[i].addr, "code=%08lx addr=%p", code, (void *)addr); }
    hit = seh(4, &code, &addr); CHECK("seh trap", hit && code, "code=%08lx", code);
    hit = seh(5, &code, &addr); CHECK("seh read-only", hit && code == 0xC0000005 && addr == (ULONG_PTR)GetModuleHandleW(NULL), "code=%08lx addr=%p", code, (void *)addr);
    for (i = 0; i < 20000; i++) if (!seh(i & 3, &code, &addr) || code != want[i & 3].code) break;
    CHECK("seh repeat", i == 20000, "%d exceptions", i);
#endif
    divides();
    h = AddVectoredExceptionHandler(1, veh);
#if defined(__i386__)
    __asm__ volatile("movl $0x4321,%%eax; movl (%%eax),%0" : "=r"(value) :: "eax");
#elif defined(__x86_64__)
    __asm__ volatile("movl $0x4321,%%eax; movl (%%rax),%0" : "=r"(value) :: "rax");
#else
    __asm__ volatile("mov x0,#0x4321; ldr %w0,[x0]" : "=r"(value) :: "x0");
#endif
    RemoveVectoredExceptionHandler(h);
    CHECK("veh resume", veh_code == 1 && value == failures, "handler fixed the register and resumed");
}

static void files(void)
{
    WCHAR dir[MAX_PATH], path[MAX_PATH]; HANDLE f, m; DWORD n = 0, i; char *view; static char buf[300000], back[300000];
    WIN32_FIND_DATAW fd; LARGE_INTEGER size;
    for (i = 0; i < sizeof(buf); i++) buf[i] = (char)(i * 31 + (i >> 9));
    GetTempPathW(MAX_PATH, dir); GetTempFileNameW(dir, L"hyd", 0, path);
    f = CreateFileW(path, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(f, buf, sizeof(buf), &n, NULL); SetFilePointer(f, 0, NULL, FILE_BEGIN);
    ReadFile(f, back, sizeof(back), &n, NULL); GetFileSizeEx(f, &size);
    CHECK("file io", n == sizeof(buf) && size.QuadPart == sizeof(buf) && !memcmp(buf, back, sizeof(buf)), "%lu bytes in %ls", n, dir);
    m = CreateFileMappingW(f, NULL, PAGE_READWRITE, 0, 0, NULL); view = MapViewOfFile(m, FILE_MAP_WRITE, 0, 65536, 5000);
    if (view) { view[4097] = 'Z'; FlushViewOfFile(view, 0); UnmapViewOfFile(view); }
    SetFilePointer(f, 65536 + 4097, NULL, FILE_BEGIN); ReadFile(f, back, 1, &n, NULL);
    CHECK("file mapping", view && back[0] == 'Z', "wrote through a view at offset 64K");
    CloseHandle(m); CloseHandle(f);
    f = FindFirstFileW(path, &fd); CHECK("find file", f != INVALID_HANDLE_VALUE && fd.nFileSizeLow == sizeof(buf), "%ls", fd.cFileName); FindClose(f);
    CHECK("delete file", DeleteFileW(path) && GetFileAttributesW(path) == INVALID_FILE_ATTRIBUTES, "gone");
}

static void memory(void)
{
    volatile BYTE *kusd = (BYTE *)0x7ffe0000; DWORD old; int (*fn)(void); BYTE *code; MEMORY_BASIC_INFORMATION mbi; int i, sum = 0;
    CHECK("shared data", *(ULONG *)(kusd + 0x26c) == 10 && *(WCHAR *)(kusd + 0x30) == 'C',
          "NtMajorVersion=%lu root=%ls tick=%lu", *(ULONG *)(kusd + 0x26c), (WCHAR *)(kusd + 0x30), GetTickCount());
    code = VirtualAlloc(NULL, 0x3000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    VirtualProtect(code + 0x1000, 0x1000, PAGE_READONLY, &old); VirtualQuery(code + 0x1000, &mbi, sizeof(mbi));
    code[0xfff] = code[0x2000] = 1;
    CHECK("4K protection", mbi.RegionSize == 0x1000 && mbi.Protect == PAGE_READONLY, "a read-only 4K page between writable ones");
    VirtualFree(code, 0, MEM_RELEASE);
    /* a program that writes code, runs it, and patches it */
    code = VirtualAlloc(NULL, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE); fn = (void *)code;
    for (i = 1; i <= 100; i++) {
#if defined(__aarch64__)
        ((DWORD *)code)[0] = 0x52800000 | i << 5; ((DWORD *)code)[1] = 0xd65f03c0; FlushInstructionCache(GetCurrentProcess(), code, 8);
#else
        code[0] = 0xb8; *(int *)(code + 1) = i; code[5] = 0xc3;
#endif
        sum += fn();
    }
    CHECK("self-modifying", sum == 5050, "100 rewrites, sum=%d", sum);
    VirtualFree(code, 0, MEM_RELEASE);
}

static void math(void)
{
    volatile double x = 2.0; volatile long double lx = 2.0L; double s = 0; int i;
    for (i = 1; i < 1000000; i++) s += 1.0 / ((double)i * i);
    CHECK("floating point", fabs(s - 1.6449330668) < 1e-9 && fabs(sqrt(x) - 1.41421356237) < 1e-9 && fabs((double)(lx / 3.0L) - 0.6666666666666666) < 1e-15,
          "sum=%.10f sqrt2=%.11f x87=%.15f", s, sqrt(x), (double)(lx / 3.0L));
#if defined(__i386__) || defined(__x86_64__)
    __m128i v = _mm_add_epi32(_mm_set_epi32(4, 3, 2, 1), _mm_set1_epi32(10)); int out[4]; _mm_storeu_si128((__m128i *)out, v);
    CHECK("sse2", out[0] == 11 && out[3] == 14, "%d %d %d %d", out[0], out[1], out[2], out[3]);
#endif
}

/* the handler of a stack overflow runs, on what is left of the stack */
static LONG CALLBACK overflow_handler(EXCEPTION_POINTERS *e)
{
    if (e->ExceptionRecord->ExceptionCode == EXCEPTION_STACK_OVERFLOW) ExitThread(77);
    return EXCEPTION_CONTINUE_SEARCH;
}
#pragma clang diagnostic ignored "-Winfinite-recursion"
static __attribute__((noinline)) int recurse(volatile char *previous)
{
    volatile char block[2000]; block[0] = previous ? previous[0] : 1;
    return recurse(block) + block[0];
}
static DWORD WINAPI overflow_thread(void *arg) { return recurse(NULL); }
static DWORD overflow(void)
{
    void *handler = AddVectoredExceptionHandler(1, overflow_handler); DWORD code = 0;
    HANDLE t = CreateThread(NULL, 0, overflow_thread, NULL, 0, NULL);
    WaitForSingleObject(t, 20000); GetExitCodeThread(t, &code); CloseHandle(t); RemoveVectoredExceptionHandler(handler);
    return code;
}

int main(void)
{
    LARGE_INTEGER f, a, b;
    setvbuf(stdout, NULL, _IONBF, 0);
    QueryPerformanceFrequency(&f); QueryPerformanceCounter(&a);
    arch(); memory(); math(); files(); threads(); ordering(); exceptions();
    { DWORD code = overflow(); CHECK("stack overflow", code == 77, "handler ran, exit code %lu", code); }
    QueryPerformanceCounter(&b);
    printf("%s: %d failures, %lld ms\n", failures ? "FAILED" : "PASSED", failures, (long long)((b.QuadPart - a.QuadPart) * 1000 / f.QuadPart));
    return failures;
}
