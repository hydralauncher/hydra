/* What went wrong now and then: locks across a cache line, code that changes while it runs, code memory that is
 * freed while threads start and end, many threads that start while others end, and stack overflows.
 * Builds for i386 and x86_64. Ends with 0 if all is right.
 * Usage: stress.exe [split|smc|free|starts|stack]...   (default: all) */
#define __USE_MINGW_SETJMP_NON_SEH  /* longjmp() must not unwind a stack that overflowed */
#include <windows.h>
#include <setjmp.h>
#include <stdio.h>
#include <string.h>

#define THREADS 4
static int failures;
#define CHECK(ok, ...) do { if (!(ok)) { InterlockedIncrement( (LONG *)&failures ); printf( "FAILED: " __VA_ARGS__ ); printf( "\n" ); fflush( stdout ); } } while (0)

static void run_threads( LPTHREAD_START_ROUTINE proc, int count )
{
    HANDLE threads[16];
    for (int i = 0; i < count; i++) threads[i] = CreateThread( NULL, 0, proc, (void *)(INT_PTR)i, 0, NULL );
    CHECK( WaitForMultipleObjects( count, threads, TRUE, 60000 ) != WAIT_TIMEOUT, "threads hang" );
    for (int i = 0; i < count; i++) CloseHandle( threads[i] );
}

/* Each counter crosses a 16 byte, a cache line or a page boundary. */
static char *split_mem;
static const int split_offsets[] = { 14, 62, 126, 4094, 16382 };
static DWORD WINAPI split_thread( void *arg )
{
    for (int i = 0; i < 20000; i++)
        for (int k = 0; k < 5; k++)
        {
            int *p = (int *)(split_mem + split_offsets[k]), old, seen;
            if (i & 1) __asm__ volatile( "lock; addl $1,%0" : "+m" (*p) : : "cc" );
            else do
            {
                old = *(volatile int *)p;
                __asm__ volatile( "lock; cmpxchgl %2,%1" : "=a" (seen), "+m" (*p) : "r" (old + 1), "0" (old) : "cc" );
            } while (seen != old);
        }
    return 0;
}
static void test_split(void)
{
    split_mem = VirtualAlloc( NULL, 0x8000, MEM_COMMIT, PAGE_READWRITE );
    run_threads( split_thread, THREADS );
    for (int k = 0; k < 5; k++)
    {
        int n; memcpy( &n, split_mem + split_offsets[k], 4 );
        CHECK( n == THREADS * 20000, "lock at offset %d: %d instead of %d", split_offsets[k], n, THREADS * 20000 );
    }
    VirtualFree( split_mem, 0, MEM_RELEASE );
}

static void put_return( unsigned char *code, int value ) /* mov eax, value; ret */
{
    code[0] = 0xb8; memcpy( code + 1, &value, 4 ); code[5] = 0xc3;
}
/* One page per thread, so that code changes next to code that another thread runs. */
static unsigned char *smc_mem;
static DWORD WINAPI smc_thread( void *arg )
{
    unsigned char *code = smc_mem + (INT_PTR)arg * 0x1000;
    int bad = 0;
    for (int i = 0; i < 4000; i++)
    {
        int value = i * 16 + (int)(INT_PTR)arg;
        put_return( code, value );
        bad += ((int (*)(void))code)() != value;
    }
    CHECK( !bad, "ran old code %d times", bad );
    return 0;
}
static void test_smc(void)
{
    smc_mem = VirtualAlloc( NULL, 0x1000 * THREADS, MEM_COMMIT, PAGE_EXECUTE_READWRITE );
    run_threads( smc_thread, THREADS );
    VirtualFree( smc_mem, 0, MEM_RELEASE );
}

static DWORD WINAPI short_thread( void *arg ) { return 0; }
static DWORD WINAPI free_thread( void *arg )
{
    int bad = 0;
    for (int i = 0; i < 150; i++)
    {
        unsigned char *code = VirtualAlloc( NULL, 0x10000, MEM_COMMIT, PAGE_EXECUTE_READWRITE );
        DWORD old;
        for (int k = 0; k < 8; k++) put_return( code + k * 0x1000, i + k );
        VirtualProtect( code, 0x10000, PAGE_EXECUTE_READ, &old );
        FlushInstructionCache( GetCurrentProcess(), code, 0x10000 );
        for (int k = 0; k < 8; k++) bad += ((int (*)(void))(code + k * 0x1000))() != i + k;
        if ((INT_PTR)arg & 1) { HANDLE t = CreateThread( NULL, 0, short_thread, NULL, 0, NULL ); WaitForSingleObject( t, INFINITE ); CloseHandle( t ); }
        VirtualFree( code, 0, MEM_RELEASE );
    }
    CHECK( !bad, "wrong result from new code %d times", bad );
    return 0;
}
static void test_free(void) { run_threads( free_thread, 8 ); }

/* The translator's memory of a thread that ends goes to one that starts, while code is freed for all threads at once. */
static volatile LONG starting;
static DWORD WINAPI start_thread( void *arg )
{
    HANDLE threads[4];
    for (int i = 0; i < 300; i++)
    {
        for (int k = 0; k < 4; k++) CHECK( (threads[k] = CreateThread( NULL, 0, short_thread, NULL, 0, NULL )) != 0, "no thread, error %lu", GetLastError() );
        WaitForMultipleObjects( 4, threads, TRUE, INFINITE );
        for (int k = 0; k < 4; k++) CloseHandle( threads[k] );
    }
    InterlockedDecrement( &starting );
    return 0;
}
static DWORD WINAPI drop_thread( void *arg )
{
    while (starting)
    {
        unsigned char *code = VirtualAlloc( NULL, 0x1000, MEM_COMMIT, PAGE_EXECUTE_READWRITE );
        put_return( code, 1 );
        ((int (*)(void))code)();
        VirtualFree( code, 0, MEM_RELEASE );
    }
    return 0;
}
static DWORD WINAPI starts_thread( void *arg ) { return (INT_PTR)arg < 6 ? start_thread( arg ) : drop_thread( arg ); }
static void test_starts(void) { starting = 6; run_threads( starts_thread, 8 ); }

static __thread void *recover_sp;
static __thread DWORD seen_code;
static __thread jmp_buf recover;
static void after_overflow(void) { longjmp( recover, 1 ); }
static LONG CALLBACK overflow_handler( EXCEPTION_POINTERS *info )
{
    if (!recover_sp) return EXCEPTION_CONTINUE_SEARCH;
    seen_code = info->ExceptionRecord->ExceptionCode;
#ifdef __i386__
    info->ContextRecord->Esp = ((DWORD)recover_sp & ~15) - 4; info->ContextRecord->Eip = (DWORD)after_overflow;
#else
    info->ContextRecord->Rsp = ((DWORD64)recover_sp & ~15) - 8; info->ContextRecord->Rip = (DWORD64)after_overflow;
#endif
    return EXCEPTION_CONTINUE_EXECUTION;
}
static __attribute__((noinline)) int recurse( volatile int n )
{
    volatile char use[600];
    use[n % 600] = (char)n;
    return recurse( n + 1 ) + use[(n + 1) % 600];
}
static DWORD WINAPI stack_thread( void *arg )
{
    int (*reset)(void) = (void *)GetProcAddress( GetModuleHandleA( "ucrtbase.dll" ), "_resetstkoflw" );
    for (volatile int round = 0; round < 3; round++)
    {
        char low[4096]; /* the frames of the recovery stay clear of this one */
        recover_sp = low; low[0] = 0;
        if (!setjmp( recover )) recurse( 0 );
        recover_sp = NULL;
        CHECK( seen_code == EXCEPTION_STACK_OVERFLOW, "overflow %d gave %08lx", round, seen_code );
        seen_code = 0;
        CHECK( reset && reset(), "_resetstkoflw failed" );
    }
    return 0;
}
static void test_stack(void)
{
    void *handler = AddVectoredExceptionHandler( 1, overflow_handler );
    run_threads( stack_thread, THREADS );
    RemoveVectoredExceptionHandler( handler );
}

int main( int argc, char **argv )
{
    static const struct { const char *name; void (*run)(void); } tests[] =
        { { "split", test_split }, { "smc", test_smc }, { "free", test_free }, { "starts", test_starts }, { "stack", test_stack } };
    for (int i = 0; i < 5; i++)
    {
        int wanted = argc < 2;
        for (int k = 1; k < argc; k++) wanted |= !strcmp( argv[k], tests[i].name );
        if (wanted) tests[i].run();
    }
    return failures ? 1 : 0;
}
