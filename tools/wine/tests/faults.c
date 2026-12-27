/* What the program finds when it goes on after a fault that a handler took care of, or that only the emulator saw: the
 * x87 registers and the flags as they were, and critical sections that are taken once. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static BYTE *page;                  /* without access until the handler has run */
static CONTEXT seen;                /* what the handler got */
static UINT handler_flags;
static LONG faults;
static int failed;

#define CHECK(ok, ...) do { if (!(ok)) { failed++; printf( "line %d: ", __LINE__ ); printf( __VA_ARGS__ ); printf( "\n" ); } } while (0)

static LONG CALLBACK handler( EXCEPTION_POINTERS *e )
{
    DWORD old;
    UINT_PTR flags;
    __asm__ volatile( "pushf; pop %0" : "=r"(flags) );
    if (e->ExceptionRecord->ExceptionCode != EXCEPTION_ACCESS_VIOLATION ||
        e->ExceptionRecord->ExceptionInformation[1] - (ULONG_PTR)page >= 65536) return EXCEPTION_CONTINUE_SEARCH;
    handler_flags = flags;
    seen = *e->ContextRecord;
    faults++;
    VirtualProtect( page, 65536, PAGE_READWRITE, &old );
    /* leave other flags and other x87 values behind */
    __asm__ volatile( "fninit; fld1; fldpi; fstp %%st(0); fstp %%st(0); xor %%eax, %%eax; cld" ::: "eax", "cc" );
    return EXCEPTION_CONTINUE_EXECUTION;
}

static void arm(void)
{
    DWORD old;
    VirtualProtect( page, 65536, PAGE_NOACCESS, &old );
}

static void test_x87(void)
{
    double d[3]; int value;
    for (int i = 0; i < 3; i++)
    {
        arm();
        /* one value is popped and one overwritten after the fault, without having been used before */
        __asm__ volatile( "fldpi; fldl2e; fld1; fldz; fldln2; movl (%1), %0; fstp %%st(1); fstp %%st(1); fstpl %2; fstpl %3; fstpl %4"
                          : "=r"(value), "+r"(page), "=m"(d[0]), "=m"(d[1]), "=m"(d[2]) :: "memory" );
        CHECK( d[0] == 0.69314718055994530942 && d[1] == 1.4426950408889634074 && d[2] == 3.14159265358979323846,
               "x87 values after a fault: %g %g %g", d[0], d[1], d[2] );
#ifdef _WIN64
        CHECK( *(ULONG64 *)&seen.FltSave.FloatRegisters[0] == 0xb17217f7d1cf79ac && *(ULONG64 *)&seen.FltSave.FloatRegisters[4] == 0xc90fdaa22168c235,
               "the handler got the registers in another order" );
#else
        CHECK( *(ULONG64 *)&seen.FloatSave.RegisterArea[0] == 0xb17217f7d1cf79ac && *(ULONG64 *)&seen.FloatSave.RegisterArea[40] == 0xc90fdaa22168c235,
               "the handler got the registers in another order" );
#endif
    }
}

static void test_flags(void)
{
    static const UINT mask = 0xcd5;
    for (UINT i = 0; i < 128; i++)
    {
        UINT_PTR want = 0x202, got;
        int value;
        if (i & 1) want |= 1;
        if (i & 2) want |= 4;
        if (i & 4) want |= 0x10;
        if (i & 8) want |= 0x40;
        if (i & 16) want |= 0x80;
        if (i & 32) want |= 0x400;
        if (i & 64) want |= 0x800;
        arm();
        __asm__ volatile( "push %2; popf; mov (%3), %1; pushf; pop %0; cld" : "=&r"(got), "=&r"(value) : "r"(want), "r"(page) : "cc" );
        CHECK( (got & mask) == (want & mask), "flags %#x after a fault, not %#x", (UINT)got & mask, (UINT)want & mask );
        CHECK( (seen.EFlags & mask) == (want & mask), "flags %#x in the handler's context, not %#x", (UINT)seen.EFlags & mask, (UINT)want & mask );
        CHECK( !(handler_flags & 0x400), "the handler runs with the direction flag set" );
    }
    /* the carry flag that AND clears, and the one that ADD sets */
    for (int i = 0; i < 2; i++)
    {
        BYTE and_carry, add_carry;
        int value;
        arm();
        __asm__ volatile( "mov $-1, %%eax; and $7, %%eax; mov (%2), %1; setc %0" : "=&q"(and_carry), "=&r"(value) : "r"(page) : "eax", "cc" );
        arm();
        __asm__ volatile( "mov $-1, %%eax; add $7, %%eax; mov (%2), %1; setc %0" : "=&q"(add_carry), "=&r"(value) : "r"(page) : "eax", "cc" );
        CHECK( !and_carry && add_carry, "carry after a fault: %d after AND, %d after ADD", and_carry, add_carry );
    }
}

/* x87 code that writes to its own page, which the emulator write-protects: no exception, but it starts again there */
static void test_own_page(void)
{
    static const BYTE body[] =
    {
        0xd9, 0xeb, 0xd9, 0xea, 0xd9, 0xe8,                     /* fldpi; fldl2e; fld1 */
#ifdef _WIN64
        0x89, 0x01,                                             /* mov [rcx], eax */
        0xdd, 0x1a, 0xdd, 0x5a, 0x08, 0xdd, 0x5a, 0x10,         /* fstp [rdx]; fstp [rdx+8]; fstp [rdx+16] */
        0xc3
#else
        0x8b, 0x4c, 0x24, 0x04, 0x8b, 0x54, 0x24, 0x08,         /* mov ecx, [esp+4]; mov edx, [esp+8] */
        0x89, 0x01, 0xdd, 0x1a, 0xdd, 0x5a, 0x08, 0xdd, 0x5a, 0x10, 0xc3
#endif
    };
    BYTE *code = VirtualAlloc( NULL, 65536, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE );
    memcpy( code, body, sizeof(body) );
    for (int i = 0; i < 100; i++)
    {
        double d[3] = { 0 };
        ((void (__cdecl *)( void *, void * ))code)( code + 1024, d );
        CHECK( d[0] == 1 && d[1] == 1.4426950408889634074 && d[2] == 3.14159265358979323846,
               "x87 values after a write to the page of the code: %g %g %g", d[0], d[1], d[2] );
        if (failed > 20) break;
    }
}

#ifdef _WIN64
/* Critical sections across the border of two 16K pages with code. The code jumps to the native functions itself, as the
 * trampolines of hooks do that copy the start of an export. */
static DWORD WINAPI sections( void *arg )
{
    static const char *names[] = { "RtlEnterCriticalSection", "RtlLeaveCriticalSection" };
    HMODULE ntdll = GetModuleHandleA( "ntdll.dll" );
    BYTE *code = NULL;
    CRITICAL_SECTION *cs;
    for (ULONG_PTR at = ((ULONG_PTR)ntdll & ~0xffffull) + 0x1000000; !code && at < (ULONG_PTR)ntdll + 0x70000000; at += 0x100000)
        code = VirtualAlloc( (void *)at, 65536, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE );
    if (!code) { printf( "no memory near ntdll, critical sections not tested\n" ); return 0; }
    for (int i = 0; i < 2; i++)
    {
        BYTE *export = (BYTE *)GetProcAddress( ntdll, names[i] ), *p = code + 0x4100 + i * 64;
        if (export[9] != 0xe9) { printf( "%s has another start, critical sections not tested\n", names[i] ); return 0; }
        *p++ = 0xe9;
        *(int *)p = export + 14 + *(int *)(export + 10) - (p + 4);
        /* and once from the page before it */
        memcpy( code + 0x3000 + i * 64, "\xe9", 1 );
        *(int *)(code + 0x3001 + i * 64) = export + 14 + *(int *)(export + 10) - (code + 0x3005 + i * 64);
    }
    for (int offset = 0; offset < 0x20; offset += 4)
    {
        cs = (CRITICAL_SECTION *)(code + 0x4000 - offset);
        InitializeCriticalSection( cs );
        for (int i = 0; i < 2000; i++)
        {
            BYTE *calls = code + (i & 1 ? 0x4100 : 0x3000);
            ((NTSTATUS (WINAPI *)( void * ))calls)( cs );
            if (cs->LockCount || cs->RecursionCount != 1 || cs->OwningThread != ULongToHandle( GetCurrentThreadId() )) return 1;
            ((NTSTATUS (WINAPI *)( void * ))(calls + 64))( cs );
            if (cs->LockCount != -1 || cs->RecursionCount || cs->OwningThread) return 2;
        }
    }
    return 0;
}

static void test_sections(void)
{
    DWORD code = 3;
    HANDLE thread = CreateThread( NULL, 0, sections, NULL, 0, NULL );
    if (WaitForSingleObject( thread, 20000 )) { CHECK( 0, "a thread waits for its own critical section" ); return; }
    GetExitCodeThread( thread, &code );
    CHECK( !code, "a critical section in a page with code is in the wrong state (%lu)", code );
}
#endif

int main(void)
{
    page = VirtualAlloc( NULL, 65536, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE );
    AddVectoredExceptionHandler( 1, handler );
    test_x87();
    test_flags();
    test_own_page();
#ifdef _WIN64
    test_sections();
#endif
    printf( "%ld faults handled, %d checks failed\n", faults, failed );
    fflush( stdout );
    ExitProcess( failed != 0 );
}
