/* Critical sections as translated code uses them: the state after each call, recursion, contention between threads,
 * condition variables on top of them, and the cost of an uncontended enter and leave.
 * Exit code 1 if a check fails. critsec.exe [threads=8] [rounds=200000] */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>

static int failed;
static void check( const char *what, long long got, long long want )
{
    if (got != want) { printf( "FAILED %s: %lld, expected %lld\n", what, got, want ); failed = 1; }
}

static CRITICAL_SECTION cs, cs2; static CONDITION_VARIABLE cv;
static volatile LONG stop; static long long shared, shared2; static int rounds, turn;

static DWORD WINAPI contend( void *arg )
{
    int i, n = (int)(INT_PTR)arg;
    for (i = 0; i < rounds; i++)
    {
        EnterCriticalSection( &cs );
        if (cs.OwningThread != (HANDLE)(ULONG_PTR)GetCurrentThreadId() || cs.RecursionCount != 1) InterlockedIncrement( &stop );
        shared++;
        if (!(i & 15)) { EnterCriticalSection( &cs ); shared++; if (cs.RecursionCount != 2) InterlockedIncrement( &stop ); LeaveCriticalSection( &cs ); shared--; }
        if (!(i & 63) && TryEnterCriticalSection( &cs2 )) { shared2++; LeaveCriticalSection( &cs2 ); }
        if (!(i & 1023)) Sleep( 0 );
        LeaveCriticalSection( &cs );
        if ((i & 7) == n) { EnterCriticalSection( &cs2 ); shared2++; LeaveCriticalSection( &cs2 ); }
    }
    return 0;
}

/* Threads take turns under a critical section and a condition variable. */
static int turns, players;
static DWORD WINAPI player( void *arg )
{
    int me = (int)(INT_PTR)arg;
    EnterCriticalSection( &cs );
    while (turn < turns)
    {
        if (turn % players == me) { turn++; WakeAllConditionVariable( &cv ); }
        else SleepConditionVariableCS( &cv, &cs, INFINITE );
    }
    LeaveCriticalSection( &cs );
    WakeAllConditionVariable( &cv );
    return 0;
}

static DWORD WINAPI holder( void *arg )
{
    EnterCriticalSection( &cs );
    SetEvent( arg );
    Sleep( 200 );
    LeaveCriticalSection( &cs );    /* a thread waits: the slow way out */
    return 0;
}

#ifdef _WIN64
/* What overlays and copy protection do: the start of ntdll's export is replaced by a jump to a function of the program,
 * which goes on at a copy of the replaced instructions. Every call has to pass through it, also from code that was
 * translated before, and no call may after it is taken out. */
static volatile LONG hooked_calls; static void *go_on;
static __attribute__((naked)) void hook(void)
{
    __asm__( "lock incl hooked_calls(%rip)\n jmp *go_on(%rip)" );
}
static void hooks( const char *name, NTSTATUS (WINAPI *call)( CRITICAL_SECTION * ) )
{
    static const unsigned char thunk[] = { 0x48, 0x8b, 0xc4, 0x48, 0x89, 0x58, 0x20, 0x55, 0x5d, 0xe9 };
    unsigned char *export = (unsigned char *)GetProcAddress( GetModuleHandleA( "ntdll" ), name ), saved[14], *copy; DWORD old; int rel; LONG before;
    char what[96];
    if (memcmp( export, thunk, sizeof(thunk) )) { printf( "%s does not start as expected, hook not tested\n", name ); return; }
    memcpy( saved, export, 14 ); memcpy( &rel, export + 10, 4 );
    copy = VirtualAlloc( NULL, 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE );
    memcpy( copy, export, 9 ); memcpy( copy + 9, "\xff\x25\x00\x00\x00\x00", 6 );           /* the four instructions; jmp [rip] */
    *(void **)(copy + 15) = export + 14 + rel;
    go_on = copy;
    for (int i = 0; i < 1000; i++) { EnterCriticalSection( &cs ); LeaveCriticalSection( &cs ); }  /* translated before the hook */
    VirtualProtect( export, 14, PAGE_EXECUTE_READWRITE, &old );
    export[0] = 0x48; export[1] = 0xb8; *(void **)(export + 2) = hook; export[10] = 0xff; export[11] = 0xe0; /* mov rax, hook; jmp rax */
    VirtualProtect( export, 14, old, &old ); FlushInstructionCache( GetCurrentProcess(), export, 14 );
    before = hooked_calls;
    for (int i = 0; i < 1000; i++) { EnterCriticalSection( &cs ); LeaveCriticalSection( &cs ); }
    snprintf( what, sizeof(what), "calls through the hook of %s", name ); check( what, hooked_calls - before, 1000 );
    EnterCriticalSection( &cs ); EnterCriticalSection( &cs );
    snprintf( what, sizeof(what), "%s hooked: RecursionCount", name ); check( what, cs.RecursionCount, 2 );
    LeaveCriticalSection( &cs ); LeaveCriticalSection( &cs );
    snprintf( what, sizeof(what), "%s hooked: LockCount", name ); check( what, cs.LockCount, -1 );
    VirtualProtect( export, 14, PAGE_EXECUTE_READWRITE, &old ); memcpy( export, saved, 14 ); VirtualProtect( export, 14, old, &old );
    FlushInstructionCache( GetCurrentProcess(), export, 14 );
    before = hooked_calls;
    for (int i = 0; i < 1000; i++) { EnterCriticalSection( &cs ); LeaveCriticalSection( &cs ); }
    snprintf( what, sizeof(what), "calls through the removed hook of %s", name ); check( what, hooked_calls - before, 0 );
    snprintf( what, sizeof(what), "%s unhooked: LockCount", name ); check( what, cs.LockCount, -1 );
}
#endif

int main( int argc, char **argv )
{
    int threads = argc > 1 ? atoi( argv[1] ) : 8, i; HANDLE h[64], ev; LARGE_INTEGER f, a, b; double best = 1e9;
    DWORD tid = GetCurrentThreadId();
    rounds = argc > 2 ? atoi( argv[2] ) : 200000;
    if (threads > 64) threads = 64;
    setvbuf( stdout, NULL, _IONBF, 0 );
    InitializeCriticalSection( &cs ); InitializeCriticalSectionAndSpinCount( &cs2, 4000 ); InitializeConditionVariable( &cv );

    check( "free: LockCount", cs.LockCount, -1 ); check( "free: RecursionCount", cs.RecursionCount, 0 ); check( "free: owner", (ULONG_PTR)cs.OwningThread, 0 );
    EnterCriticalSection( &cs );
    check( "entered: LockCount", cs.LockCount, 0 ); check( "entered: RecursionCount", cs.RecursionCount, 1 ); check( "entered: owner", (ULONG_PTR)cs.OwningThread, tid );
    EnterCriticalSection( &cs );
    check( "twice: LockCount", cs.LockCount, 1 ); check( "twice: RecursionCount", cs.RecursionCount, 2 ); check( "twice: owner", (ULONG_PTR)cs.OwningThread, tid );
    check( "try while owned", TryEnterCriticalSection( &cs ), 1 );
    check( "three times: RecursionCount", cs.RecursionCount, 3 );
    LeaveCriticalSection( &cs ); LeaveCriticalSection( &cs );
    check( "once again: LockCount", cs.LockCount, 0 ); check( "once again: RecursionCount", cs.RecursionCount, 1 ); check( "once again: owner", (ULONG_PTR)cs.OwningThread, tid );
    LeaveCriticalSection( &cs );
    check( "left: LockCount", cs.LockCount, -1 ); check( "left: RecursionCount", cs.RecursionCount, 0 ); check( "left: owner", (ULONG_PTR)cs.OwningThread, 0 );
    SetLastError( 1234 ); EnterCriticalSection( &cs ); LeaveCriticalSection( &cs ); check( "last error kept", GetLastError(), 1234 );

    {
        LARGE_INTEGER q, q2; BOOL (WINAPI *rtl_freq)( LARGE_INTEGER * ) = (void *)GetProcAddress( GetModuleHandleA( "ntdll" ), "RtlQueryPerformanceFrequency" );
        q.QuadPart = 0; check( "QueryPerformanceFrequency", QueryPerformanceFrequency( &q ), 1 );
        q2.QuadPart = 0; check( "RtlQueryPerformanceFrequency", rtl_freq( &q2 ), 1 );
        check( "frequency", q2.QuadPart, q.QuadPart ); check( "frequency is 10 MHz", q.QuadPart, 10000000 );
    }

#ifdef _WIN64
    hooks( "RtlEnterCriticalSection", NULL ); hooks( "RtlLeaveCriticalSection", NULL );
#endif

    /* Another thread holds it, then leaves while this one waits. */
    ev = CreateEventA( NULL, FALSE, FALSE, NULL );
    h[0] = CreateThread( NULL, 0, holder, ev, 0, NULL ); WaitForSingleObject( ev, INFINITE );
    check( "try while another owns", TryEnterCriticalSection( &cs ), 0 );
    EnterCriticalSection( &cs );
    check( "after waiting: RecursionCount", cs.RecursionCount, 1 ); check( "after waiting: owner", (ULONG_PTR)cs.OwningThread, tid );
    LeaveCriticalSection( &cs ); WaitForSingleObject( h[0], INFINITE ); CloseHandle( h[0] );
    check( "after waiting, left: LockCount", cs.LockCount, -1 );

    for (i = 0; i < threads; i++) h[i] = CreateThread( NULL, 0, contend, (void *)(INT_PTR)(i & 7), 0, NULL );
    WaitForMultipleObjects( threads, h, TRUE, INFINITE ); for (i = 0; i < threads; i++) CloseHandle( h[i] );
    check( "contended counter", shared, (long long)threads * rounds );
    check( "owner or count wrong inside", stop, 0 );
    check( "contended: LockCount at the end", cs.LockCount, -1 ); check( "contended: RecursionCount at the end", cs.RecursionCount, 0 );
    check( "second section: LockCount at the end", cs2.LockCount, -1 );

    players = threads < 6 ? threads : 6; turns = 20000;
    for (i = 0; i < players; i++) h[i] = CreateThread( NULL, 0, player, (void *)(INT_PTR)i, 0, NULL );
    WaitForMultipleObjects( players, h, TRUE, INFINITE ); for (i = 0; i < players; i++) CloseHandle( h[i] );
    check( "turns under a condition variable", turn, turns );
    check( "after the turns: LockCount", cs.LockCount, -1 );

    QueryPerformanceFrequency( &f );
    for (int r = 0; r < 11; r++)
    {
        double t; float x = 1.0f;
        QueryPerformanceCounter( &a );
        for (i = 0; i < 2000000; i++) { EnterCriticalSection( &cs ); shared++; LeaveCriticalSection( &cs ); }
        QueryPerformanceCounter( &b );
        t = (b.QuadPart - a.QuadPart) * 1e9 / f.QuadPart / 2000000; if (t < best) best = t;
    }
    printf( "enter and leave                  min %6.2f ns\n", best );
    {
        volatile float x = 1.0f; best = 1e9;
        for (int r = 0; r < 11; r++)
        {
            double t;
            QueryPerformanceCounter( &a );
            for (i = 0; i < 2000000; i++) { x = x * 1.0000001f + 0.5f; EnterCriticalSection( &cs ); shared++; LeaveCriticalSection( &cs ); }
            QueryPerformanceCounter( &b );
            t = (b.QuadPart - a.QuadPart) * 1e9 / f.QuadPart / 2000000; if (t < best) best = t;
        }
        printf( "float math, enter and leave      min %6.2f ns\n", best );
    }
    printf( failed ? "FAILED\n" : "all checks passed\n" );
    return failed;
}
