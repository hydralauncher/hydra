/* What programs rely on when they use semaphores and events. Run it with WINE_FAST_SYNC=0 too: both
 * ways have to agree. "sync child <handle...>" is the part in a second process.
 * "sync damage" waits for the address of the memory that the objects are in, and then writes garbage there. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>
#include <winternl.h>

/* a name that other copies of this test don't use; the second process has it from the environment */
static const WCHAR *name( const char *what )
{
    static __thread WCHAR buffer[2][64];
    static __thread int next;
    char owner[16] = "";
    if (!GetEnvironmentVariableA( "SYNC_OWNER", owner, sizeof(owner) ))
    {
        snprintf( owner, sizeof(owner), "%lu", GetCurrentProcessId() );
        SetEnvironmentVariableA( "SYNC_OWNER", owner );
    }
    next ^= 1;
    swprintf( buffer[next], 64, L"hydra %hs %hs", what, owner );
    return buffer[next];
}

static int failures;
#define CHECK(x) do { if (!(x)) { printf( "line %d: %s (error %lu)\n", __LINE__, #x, GetLastError() ); failures++; } } while (0)

NTSYSAPI NTSTATUS NTAPI NtQuerySemaphore( HANDLE, int, void *, ULONG, ULONG * );

static int count_of( HANDLE sem )
{
    LONG info[2];
    return NtQuerySemaphore( sem, 0, info, sizeof(info), NULL ) ? -1 : info[0];
}

struct waiter { HANDLE object, thread; DWORD timeout, result; BOOL alertable; LONG started, done;     HANDLE before;  /* wait for this first: the first wait of a thread asks the server for its entry, which takes time */
};

static DWORD WINAPI wait_proc( void *arg )
{
    struct waiter *w = arg;
    if (w->before) WaitForSingleObject( w->before, 1 );
    InterlockedExchange( &w->started, 1 );
    w->result = WaitForSingleObjectEx( w->object, w->timeout, w->alertable );
    InterlockedExchange( &w->done, 1 );
    return 0;
}

/* A thread that is killed while it starts keeps the loader lock, and no other thread can start after that. */
static void wait_started( struct waiter *w )
{
    while (!InterlockedCompareExchange( &w->started, 0, 0 )) Sleep( 1 );
}

static void start( struct waiter *w, HANDLE object, DWORD timeout )
{
    memset( w, 0, sizeof(*w) );
    w->object = object;
    w->timeout = timeout;
    w->thread = CreateThread( NULL, 0, wait_proc, w, 0, NULL );
    wait_started( w );
    Sleep( 40 );  /* let it wait, so that the order of waiters is known */
}

static DWORD finish( struct waiter *w )
{
    DWORD ret = WaitForSingleObject( w->thread, 3000 ) ? 0xdead : w->result;
    CloseHandle( w->thread );
    return ret;
}

static void CALLBACK apc( ULONG_PTR arg ) { ++*(int *)arg; }

static void test_basic(void)
{
    HANDLE sem = CreateSemaphoreW( NULL, 1, 3, NULL ), ev, dup;
    LONG prev = -1;
    int i, k, ms, best;
    LARGE_INTEGER start, end, freq;

    QueryPerformanceFrequency( &freq );
    CHECK( WaitForSingleObject( sem, INFINITE ) == WAIT_OBJECT_0 );
    CHECK( WaitForSingleObject( sem, 0 ) == WAIT_TIMEOUT );
    CHECK( ReleaseSemaphore( sem, 2, &prev ) && prev == 0 );
    CHECK( !ReleaseSemaphore( sem, 2, &prev ) && GetLastError() == ERROR_TOO_MANY_POSTS );
    CHECK( count_of( sem ) == 2 );
    CHECK( ReleaseSemaphore( sem, 1, &prev ) && prev == 2 );
    CHECK( !ReleaseSemaphore( sem, 0x7fffffff, NULL ) );
    CHECK( !SetEvent( sem ) && GetLastError() == ERROR_INVALID_HANDLE );
    CloseHandle( sem );
    CHECK( !ReleaseSemaphore( sem, 1, NULL ) && GetLastError() == ERROR_INVALID_HANDLE );
    CHECK( WaitForSingleObject( sem, 0 ) == WAIT_FAILED && GetLastError() == ERROR_INVALID_HANDLE );

    ev = CreateEventW( NULL, FALSE, TRUE, NULL );
    CHECK( WaitForSingleObject( ev, 0 ) == WAIT_OBJECT_0 );
    CHECK( WaitForSingleObject( ev, 0 ) == WAIT_TIMEOUT );
    SetEvent( ev ); SetEvent( ev );
    CHECK( WaitForSingleObject( ev, 0 ) == WAIT_OBJECT_0 );
    CHECK( WaitForSingleObject( ev, 0 ) == WAIT_TIMEOUT );
    SetEvent( ev ); ResetEvent( ev );
    CHECK( WaitForSingleObject( ev, 0 ) == WAIT_TIMEOUT );
    CHECK( !ReleaseSemaphore( ev, 1, NULL ) );
    for (k = 0, best = 100000; k < 5 && best >= 260; k++)  /* a busy machine may take longer */
    {
        QueryPerformanceCounter( &start );
        for (i = 0; i < 20; i++) CHECK( WaitForSingleObject( ev, 10 ) == WAIT_TIMEOUT );
        QueryPerformanceCounter( &end );
        ms = (end.QuadPart - start.QuadPart) * 1000 / freq.QuadPart;
        CHECK( ms >= 199 );
        if (ms < best) best = ms;
    }
    if (best >= 260) { printf( "20 waits of 10 ms took %d ms\n", best ); failures++; }

    /* a handle without the right to signal */
    CHECK( DuplicateHandle( GetCurrentProcess(), ev, GetCurrentProcess(), &dup, SYNCHRONIZE, FALSE, 0 ) );
    CHECK( !SetEvent( dup ) && GetLastError() == ERROR_ACCESS_DENIED );
    SetEvent( ev );
    CHECK( WaitForSingleObject( dup, 0 ) == WAIT_OBJECT_0 );
    CHECK( DuplicateHandle( GetCurrentProcess(), ev, GetCurrentProcess(), &ev, SYNCHRONIZE, FALSE, DUPLICATE_CLOSE_SOURCE ) );
    CHECK( !SetEvent( ev ) && GetLastError() == ERROR_ACCESS_DENIED );
    CloseHandle( ev ); CloseHandle( dup );

    ev = CreateEventW( NULL, TRUE, FALSE, NULL );
    SetEvent( ev );
    CHECK( WaitForSingleObject( ev, 0 ) == WAIT_OBJECT_0 && WaitForSingleObject( ev, INFINITE ) == WAIT_OBJECT_0 );
    ResetEvent( ev );
    CHECK( WaitForSingleObject( ev, 0 ) == WAIT_TIMEOUT );
    CloseHandle( ev );
}

/* A signal goes to the thread that waits, not to the one that signals and then waits itself. */
static void test_handoff(void)
{
    struct waiter w[4];
    HANDLE ev = CreateEventW( NULL, FALSE, FALSE, NULL ), sem = CreateSemaphoreW( NULL, 0, 10, NULL );
    HANDLE never = CreateEventW( NULL, FALSE, FALSE, NULL );
    int i, taken = 0;

    for (i = 0; i < 200; i++)
    {
        HANDLE object = i & 1 ? ev : sem;
        memset( w, 0, sizeof(w[0]) );
        w[0].object = object; w[0].timeout = 3000;
        if (i < 20) w[0].before = never;
        w[0].thread = CreateThread( NULL, 0, wait_proc, w, 0, NULL );
        while (i < 20 && !w[0].started) Sleep( 1 );
        Sleep( i < 20 ? 10 : 2 );
        if (i & 1) SetEvent( ev ); else ReleaseSemaphore( sem, 1, NULL );
        if (WaitForSingleObject( object, 0 ) == WAIT_OBJECT_0)
        {
            /* only right if the thread did not wait yet, which is rare 10 ms after it started */
            if (i < 20) taken++;
            if (i & 1) SetEvent( ev ); else ReleaseSemaphore( sem, 1, NULL );
        }
        CHECK( finish( &w[0] ) == WAIT_OBJECT_0 );
    }
    if (taken > 5) { printf( "took the signal of the waiter %d times of 20\n", taken ); failures++; }

    for (i = 0; i < 4; i++) start( &w[i], sem, 3000 );
    ReleaseSemaphore( sem, 2, NULL );
    Sleep( 80 );
    CHECK( w[0].done && w[1].done && !w[2].done && !w[3].done );  /* in order */
    ReleaseSemaphore( sem, 3, NULL );
    for (i = 0; i < 4; i++) CHECK( finish( &w[i] ) == WAIT_OBJECT_0 );
    CHECK( count_of( sem ) == 1 );

    /* PulseEvent releases who waits and leaves the event reset */
    for (i = 0; i < 2; i++) start( &w[i], ev, 3000 );
    PulseEvent( ev );
    Sleep( 80 );
    CHECK( w[0].done + w[1].done == 1 );
    PulseEvent( ev );
    for (i = 0; i < 2; i++) CHECK( finish( &w[i] ) == WAIT_OBJECT_0 );
    PulseEvent( ev );
    CHECK( WaitForSingleObject( ev, 0 ) == WAIT_TIMEOUT );
    CloseHandle( ev );
    ev = CreateEventW( NULL, TRUE, FALSE, NULL );
    for (i = 0; i < 3; i++) start( &w[i], ev, 3000 );
    PulseEvent( ev );
    for (i = 0; i < 3; i++) CHECK( finish( &w[i] ) == WAIT_OBJECT_0 );
    CHECK( WaitForSingleObject( ev, 0 ) == WAIT_TIMEOUT );
    CloseHandle( ev ); CloseHandle( sem );
}

static void test_giving_up(void)
{
    struct waiter w[3];
    HANDLE sem = CreateSemaphoreW( NULL, 0, 1000, NULL );
    int i;

    /* the first of three times out, then a killed one: neither may keep a signal */
    start( &w[0], sem, 60 ); start( &w[1], sem, INFINITE ); start( &w[2], sem, 3000 );
    CHECK( finish( &w[0] ) == WAIT_TIMEOUT );
    TerminateThread( w[1].thread, 0 );
    CHECK( WaitForSingleObject( w[1].thread, 3000 ) == WAIT_OBJECT_0 );
    Sleep( 50 );
    ReleaseSemaphore( sem, 1, NULL );
    CHECK( finish( &w[2] ) == WAIT_OBJECT_0 );
    CHECK( count_of( sem ) == 0 );

    for (i = 0; i < 200; i++) WaitForSingleObject( sem, 1 );  /* more than there are tickets */
    ReleaseSemaphore( sem, 5, NULL );
    CHECK( count_of( sem ) == 5 );
    for (i = 0; i < 5; i++) CHECK( WaitForSingleObject( sem, 0 ) == WAIT_OBJECT_0 );
    CHECK( WaitForSingleObject( sem, 0 ) == WAIT_TIMEOUT );
    CloseHandle( w[1].thread );
    CloseHandle( sem );
}

static void test_server_waits(void)
{
    HANDLE sem = CreateSemaphoreW( NULL, 0, 10, NULL ), ev = CreateEventW( NULL, FALSE, FALSE, NULL ), both[2] = { sem, ev };
    struct waiter w[2];
    int calls = 0;

    SetEvent( ev );
    CHECK( WaitForMultipleObjects( 2, both, TRUE, 20 ) == WAIT_TIMEOUT );  /* takes neither */
    ReleaseSemaphore( sem, 1, NULL );
    CHECK( WaitForMultipleObjects( 2, both, TRUE, 1000 ) == WAIT_OBJECT_0 );
    CHECK( WaitForSingleObject( ev, 0 ) == WAIT_TIMEOUT && count_of( sem ) == 0 );
    SetEvent( ev );
    CHECK( WaitForMultipleObjects( 2, both, FALSE, 1000 ) == WAIT_OBJECT_0 + 1 );

    /* an APC ends an alertable wait, unless the object is signaled */
    QueueUserAPC( apc, GetCurrentThread(), (ULONG_PTR)&calls );
    SetEvent( ev );
    CHECK( WaitForSingleObjectEx( ev, 1000, TRUE ) == WAIT_OBJECT_0 && !calls );
    CHECK( WaitForSingleObjectEx( ev, 1000, TRUE ) == WAIT_IO_COMPLETION && calls == 1 );

    /* one waiter in the server and one outside of it */
    memset( w, 0, sizeof(w) );
    start( &w[0], sem, 3000 );
    w[1].object = sem; w[1].timeout = 3000; w[1].alertable = TRUE;
    w[1].thread = CreateThread( NULL, 0, wait_proc, &w[1], 0, NULL );
    Sleep( 40 );
    ReleaseSemaphore( sem, 1, NULL );
    ReleaseSemaphore( sem, 1, NULL );
    CHECK( finish( &w[0] ) == WAIT_OBJECT_0 && finish( &w[1] ) == WAIT_OBJECT_0 );
    CHECK( count_of( sem ) == 0 );

    start( &w[0], ev, 3000 );
    ReleaseSemaphore( sem, 1, NULL );
    CHECK( SignalObjectAndWait( ev, sem, 1000, FALSE ) == WAIT_OBJECT_0 );
    CHECK( finish( &w[0] ) == WAIT_OBJECT_0 );

    /* a suspended thread does not take the signal; it gets it when it goes on */
    start( &w[0], sem, 3000 );
    SuspendThread( w[0].thread );
    ReleaseSemaphore( sem, 1, NULL );
    Sleep( 40 );
    CHECK( !w[0].done );
    ResumeThread( w[0].thread );
    CHECK( finish( &w[0] ) == WAIT_OBJECT_0 );
    CloseHandle( sem ); CloseHandle( ev );
}

/* The handle may be closed as soon as the signal is given, and its memory used again. */
static void test_reuse(void)
{
    int i, k;

    for (i = 0; i < 3000; i++)
    {
        HANDLE other[3], sem = CreateSemaphoreW( NULL, 0, 1, NULL );
        struct waiter w = { .object = sem, .timeout = 5000 };
        w.thread = CreateThread( NULL, 0, wait_proc, &w, 0, NULL );
        if (i & 1) SwitchToThread();
        if (i % 7 == 0) Sleep( 1 );
        ReleaseSemaphore( sem, 1, NULL );
        if (i & 2)
        {
            /* wait until it is inside, else the thread could find the handle closed */
            while (!w.done && count_of( sem ) == 1) SwitchToThread();
            CloseHandle( sem );
        }
        for (k = 0; k < 3; k++) other[k] = CreateSemaphoreW( NULL, 0, 1, NULL );
        if (finish( &w ) != WAIT_OBJECT_0) { CHECK( !"lost a signal" ); break; }
        for (k = 0; k < 3; k++) { CHECK( WaitForSingleObject( other[k], 0 ) == WAIT_TIMEOUT ); CloseHandle( other[k] ); }
        if (!(i & 2)) CloseHandle( sem );
    }
}

/* A thread that is suspended or killed does not take a signal from the next one, from the moment on that
 * SuspendThread returns, or that the killed thread's handle is signaled. */
static void test_stopped(void)
{
    HANDLE sem = CreateSemaphoreW( NULL, 0, 10, NULL );
    int i;

    for (i = 0; i < 600; i++)
    {
        struct waiter w[2];
        int k, kill = i & 1;

        memset( w, 0, sizeof(w) );
        for (k = 0; k < 2; k++)
        {
            w[k].object = sem; w[k].timeout = i & 2 ? 5000 : INFINITE;
            w[k].thread = CreateThread( NULL, 0, wait_proc, &w[k], 0, NULL );
            wait_started( &w[k] );
            Sleep( 3 );
        }
        if (kill)
        {
            TerminateThread( w[0].thread, 0 );
            WaitForSingleObject( w[0].thread, 5000 );
        }
        else SuspendThread( w[0].thread );
        ReleaseSemaphore( sem, 1, NULL );
        if (WaitForSingleObject( w[1].thread, 3000 ))
        {
            printf( "round %d: the next thread did not get the signal\n", i );
            failures++;
            ReleaseSemaphore( sem, 1, NULL );
            WaitForSingleObject( w[1].thread, 3000 );
        }
        if (!kill)
        {
            CHECK( !w[0].done );
            ResumeThread( w[0].thread );
            ReleaseSemaphore( sem, 1, NULL );
            CHECK( finish( &w[0] ) == WAIT_OBJECT_0 );
        }
        else CloseHandle( w[0].thread );
        CloseHandle( w[1].thread );
        CHECK( count_of( sem ) == 0 );
        if (failures > 10) break;
    }
    CloseHandle( sem );
}

static LONG stop_suspending;

/* as a garbage collector does: stop the threads, look at them, let them go on */
static DWORD WINAPI suspender( void *arg )
{
    HANDLE *threads = arg;
    int i, n = 0;
    while (!stop_suspending)
    {
        CONTEXT context = { .ContextFlags = CONTEXT_CONTROL };
        for (i = 0; i < 8; i++) SuspendThread( threads[i] );
        for (i = 0; i < 8; i++) GetThreadContext( threads[i], &context );
        for (i = 0; i < 8; i++) ResumeThread( threads[i] );
        n++;
        Sleep( 1 );
    }
    return n;
}

static HANDLE stress_sem, stress_full, stress_ev;
static LONG produced, consumed, inside, broken;

static DWORD WINAPI producer( void *arg )
{
    int i;
    for (i = 0; i < 20000; i++)
    {
        WaitForSingleObject( stress_full, INFINITE );
        WaitForSingleObject( stress_ev, INFINITE );  /* used as a lock */
        if (InterlockedIncrement( &inside ) != 1) broken++;
        InterlockedDecrement( &inside );
        SetEvent( stress_ev );
        InterlockedIncrement( &produced );
        ReleaseSemaphore( stress_sem, 1, NULL );
    }
    return 0;
}

static DWORD WINAPI consumer( void *arg )
{
    int i = 0;
    while (i < 20000)
    {
        DWORD ret = (size_t)arg ? WaitForSingleObject( stress_sem, INFINITE )
                                : WaitForSingleObjectEx( stress_sem, i % 5, i & 1 );  /* gives up often, both ways */
        if (ret != WAIT_OBJECT_0) continue;
        i++;
        InterlockedIncrement( &consumed );
        ReleaseSemaphore( stress_full, 1, NULL );
    }
    return 0;
}

static void test_stress(void)
{
    HANDLE threads[8], stopper;
    DWORD stops;
    int i;

    produced = consumed = inside = 0;
    stress_sem = CreateSemaphoreW( NULL, 0, 16, NULL );
    stress_full = CreateSemaphoreW( NULL, 16, 16, NULL );
    stress_ev = CreateEventW( NULL, FALSE, TRUE, NULL );
    for (i = 0; i < 8; i++) threads[i] = CreateThread( NULL, 0, i & 1 ? consumer : producer, (void *)(size_t)(i & 2), 0, NULL );
    stopper = CreateThread( NULL, 0, suspender, threads, 0, NULL );
    CHECK( WaitForMultipleObjects( 8, threads, TRUE, 90000 ) == WAIT_OBJECT_0 );
    stop_suspending = 1;
    WaitForSingleObject( stopper, 5000 );
    GetExitCodeThread( stopper, &stops );
    CHECK( produced == 80000 && consumed == 80000 && !broken );
    if (broken) printf( "%d times two threads had the lock\n", (int)broken );
    CHECK( count_of( stress_sem ) == 0 && count_of( stress_full ) == 16 );
    printf( "stress: %ld made, %ld used, stopped %lu times\n", produced, consumed, stops );
}

static void test_process( const char *self )
{
    SECURITY_ATTRIBUTES sa = { sizeof(sa), NULL, TRUE };
    HANDLE sem = CreateSemaphoreW( &sa, 0, 10, NULL ), back = CreateEventW( &sa, FALSE, FALSE, NULL );
    HANDLE named = CreateEventW( NULL, FALSE, FALSE, name( "sync test" ) );
    PROCESS_INFORMATION pi;
    STARTUPINFOA si = { sizeof(si) };
    char cmd[600];
    DWORD code = 99;
    int i;

    snprintf( cmd, sizeof(cmd), "\"%s\" child %u %u", self, (unsigned)(size_t)sem, (unsigned)(size_t)back );
    if (!CreateProcessA( NULL, cmd, NULL, NULL, TRUE, 0, NULL, NULL, &si, &pi )) { CHECK( !"child" ); return; }
    for (i = 0; i < 500; i++)
    {
        ReleaseSemaphore( sem, 1, NULL );
        if (WaitForSingleObject( back, 5000 ) != WAIT_OBJECT_0) { CHECK( !"no answer from the child" ); break; }
    }
    CHECK( WaitForSingleObject( named, 5000 ) == WAIT_OBJECT_0 );
    CHECK( WaitForSingleObject( pi.hProcess, 5000 ) == WAIT_OBJECT_0 );
    GetExitCodeProcess( pi.hProcess, &code );
    CHECK( code == 0 );
    CHECK( count_of( sem ) == 0 );
}

/* The process that made an object is killed while its threads wait for it and signal it. */
static DWORD WINAPI victim_thread( void *arg )
{
    HANDLE *h = arg;
    unsigned int i;
    for (i = GetCurrentThreadId();; i++)
        switch (i % 5)
        {
        case 0: ReleaseSemaphore( h[0], 1, NULL ); break;
        case 1: WaitForSingleObject( h[0], i % 3 ); break;
        case 2: SetEvent( h[1] ); break;
        case 3: WaitForSingleObject( h[1], INFINITE ); break;
        case 4: WaitForMultipleObjects( 2, h, FALSE, 1 ); break;
        }
}

static int victim(void)
{
    HANDLE h[2] = { CreateSemaphoreW( NULL, 0, 5, name( "victim 0" ) ), CreateEventW( NULL, FALSE, FALSE, name( "victim 1" ) ) };
    int i;
    for (i = 0; i < 6; i++) CreateThread( NULL, 0, victim_thread, h, 0, NULL );
    SetEvent( OpenEventW( EVENT_MODIFY_STATE, FALSE, name( "victim ready" ) ) );
    Sleep( INFINITE );
    return 0;
}

static void test_killed_process( const char *self )
{
    HANDLE ready = CreateEventW( NULL, FALSE, FALSE, name( "victim ready" ) );
    char cmd[600];
    int i, k;

    snprintf( cmd, sizeof(cmd), "\"%s\" victim", self );
    for (i = 0; i < 15; i++)
    {
        STARTUPINFOA si = { sizeof(si) };
        PROCESS_INFORMATION pi;
        HANDLE sem, ev, moved, thief;
        struct waiter w[2];

        if (!CreateProcessA( NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi )) { CHECK( !"victim" ); return; }
        CHECK( WaitForSingleObject( ready, 10000 ) == WAIT_OBJECT_0 );
        sem = OpenSemaphoreW( SEMAPHORE_ALL_ACCESS, FALSE, name( "victim 0" ) );
        ev = OpenEventW( EVENT_ALL_ACCESS, FALSE, name( "victim 1" ) );
        CHECK( sem && ev );
        for (k = 0; k < 40 + i * 7; k++) { ReleaseSemaphore( sem, 1, NULL ); WaitForSingleObject( ev, k & 1 ); SetEvent( ev ); WaitForSingleObject( sem, k & 1 ); }
        /* take one of its handles away; the number is free for the next object there */
        if (i & 1)
        {
            thief = CreateSemaphoreW( NULL, 2, 2, NULL );
            CHECK( DuplicateHandle( GetCurrentProcess(), thief, pi.hProcess, &moved, 0, FALSE, DUPLICATE_SAME_ACCESS ) );
            CloseHandle( thief );
            CHECK( DuplicateHandle( pi.hProcess, moved, GetCurrentProcess(), &thief, 0, FALSE, DUPLICATE_SAME_ACCESS | DUPLICATE_CLOSE_SOURCE ) );
            CHECK( count_of( thief ) == 2 );
            CloseHandle( thief );
        }
        start( &w[0], ev, 5000 );
        TerminateProcess( pi.hProcess, 3 );
        CHECK( WaitForSingleObject( pi.hProcess, 5000 ) == WAIT_OBJECT_0 );
        SetEvent( ev );
        CHECK( finish( &w[0] ) == WAIT_OBJECT_0 );
        /* what is left works as before */
        ResetEvent( ev );
        CHECK( WaitForSingleObject( ev, 0 ) == WAIT_TIMEOUT );
        SetEvent( ev );
        CHECK( WaitForSingleObject( ev, 0 ) == WAIT_OBJECT_0 && WaitForSingleObject( ev, 0 ) == WAIT_TIMEOUT );
        while (WaitForSingleObject( sem, 0 ) == WAIT_OBJECT_0) {}
        CHECK( count_of( sem ) == 0 );
        CHECK( ReleaseSemaphore( sem, 5, NULL ) && !ReleaseSemaphore( sem, 1, NULL ) && count_of( sem ) == 5 );
        start( &w[1], ev, 5000 );
        SetEvent( ev );
        CHECK( finish( &w[1] ) == WAIT_OBJECT_0 );
        CloseHandle( sem ); CloseHandle( ev ); CloseHandle( pi.hProcess ); CloseHandle( pi.hThread );
        CHECK( !OpenSemaphoreW( SEMAPHORE_ALL_ACCESS, FALSE, name( "victim 0" ) ) );
        if (failures > 10) break;
    }
    CloseHandle( ready );
}

/* Writes garbage where the state of this process's objects is, while its threads and two other processes use them.
 * Only this process may suffer. */
#define DAMAGED 16
static HANDLE damaged[DAMAGED];
static volatile LONG damage_stop;

static void use_damaged( HANDLE *h, unsigned int i )
{
    HANDLE one = h[i % DAMAGED];
    switch (i / DAMAGED % 6)
    {
    case 0: ReleaseSemaphore( one, 1 + i % 3, NULL ); break;
    case 1: SetEvent( one ); break;
    case 2: WaitForSingleObject( one, i % 3 ); break;
    case 3: WaitForMultipleObjects( DAMAGED / 2, h + i % 8, i & 1, 1 ); break;
    case 4: ResetEvent( one ); count_of( one ); break;
    case 5: PulseEvent( one ); break;
    }
}

static DWORD WINAPI use_thread( void *arg )
{
    unsigned int i;
    for (i = GetCurrentThreadId() * 7919; !damage_stop; i += 7) use_damaged( damaged, i );
    return 0;
}

static int damage( const char *self, const char *seconds )
{
    SECURITY_ATTRIBUTES sa = { sizeof(sa), NULL, TRUE };
    unsigned long long address = 0;
    unsigned int i, x = 12345, end, *memory;
    PROCESS_INFORMATION pi;
    char cmd[600];

    for (i = 0; i < DAMAGED; i++) damaged[i] = i & 1 ? CreateSemaphoreW( &sa, 1, 100, NULL ) : CreateEventW( &sa, i & 2, FALSE, NULL );
    for (i = 0; i < 6; i++) CreateThread( NULL, 0, use_thread, NULL, 0, NULL );
    for (i = 0; i < 2; i++)
    {
        STARTUPINFOA si = { sizeof(si) };
        int n = snprintf( cmd, sizeof(cmd), "\"%s\" use %s", self, seconds ), k;
        for (k = 0; k < DAMAGED; k++) n += snprintf( cmd + n, sizeof(cmd) - n, " %u", (unsigned)(size_t)damaged[k] );
        if (!CreateProcessA( NULL, cmd, NULL, NULL, TRUE, 0, NULL, NULL, &si, &pi )) return 1;
    }
    printf( "ready\n" );
    if (scanf( "%llx", &address ) != 1 || !address) return 1;
    memory = (unsigned int *)(size_t)address;
    printf( "writing to %p, first type %u\n", memory, memory[5] );
    end = GetTickCount() + atoi( seconds ) * 1000;
    while ((int)(end - GetTickCount()) > 0)
    {
        unsigned int at;
        x ^= x << 13; x ^= x >> 17; x ^= x << 5;
        /* the first 64 objects, or the waits of the first 32 threads */
        at = x & 0x100 ? (x >> 10) % (64 * 16) : 65536 * 16 + (x >> 10) % (32 * 16);
        switch (x & 7)
        {
        case 0: memory[at] = x; break;
        case 1: memory[at] = 0; break;
        case 2: memory[at] = ~0u; break;
        case 3: memory[at] ^= 1u << (x >> 27); break;
        case 4: memory[at]++; break;
        case 5: memory[at] = x & 3; break;
        case 6: if (!(x >> 22)) memset( memory, x >> 9, 64 * 64 ); break;
        case 7: if (!(x >> 20)) Sleep( 1 ); break;
        }
    }
    TerminateProcess( GetCurrentProcess(), 0 );
    return 1;
}

static int use( int argc, char **argv )
{
    unsigned int i = GetCurrentProcessId() * 7919, count = 0, end = GetTickCount() + atoi( argv[2] ) * 1000 + 1500;
    HANDLE h[DAMAGED], own = CreateSemaphoreW( NULL, 0, 10, NULL );

    for (i = 0; i < DAMAGED; i++) h[i] = (HANDLE)(size_t)atoi( argv[3 + i] );
    for (; (int)(end - GetTickCount()) > 0; i += 7, count++)
    {
        use_damaged( h, i );
        ReleaseSemaphore( own, 1, NULL );
        if (WaitForMultipleObjects( 1, &own, FALSE, 5000 ) != WAIT_OBJECT_0 || count_of( own )) { printf( "use FAILED\n" ); return 1; }
    }
    /* the process that made them is gone, and they work */
    for (i = 0; i < DAMAGED; i++)
    {
        if (i & 1) continue;
        SetEvent( h[i] );
        if (WaitForSingleObject( h[i], 0 ) == WAIT_FAILED) { printf( "use FAILED: event %u\n", i ); return 1; }
    }
    printf( "use ok, %u rounds\n", count );
    return 0;
}

int main( int argc, char **argv )
{
    setvbuf( stdout, NULL, _IONBF, 0 );
    if (argc == 2 && !strcmp( argv[1], "victim" )) return victim();
    if (argc == 3 && !strcmp( argv[1], "damage" )) return damage( argv[0], argv[2] );
    if (argc == 3 + DAMAGED && !strcmp( argv[1], "use" )) return use( argc, argv );
    if (argc == 4)
    {
        HANDLE sem = (HANDLE)(size_t)atoi( argv[2] ), back = (HANDLE)(size_t)atoi( argv[3] );
        HANDLE named = OpenEventW( EVENT_MODIFY_STATE, FALSE, name( "sync test" ) );
        int i;
        for (i = 0; i < 500; i++)
        {
            if (WaitForSingleObject( sem, 5000 ) != WAIT_OBJECT_0) return 1;
            SetEvent( back );
        }
        return SetEvent( named ) ? 0 : 2;
    }
    test_basic(); puts( "basic" );
    test_handoff(); puts( "handoff" );
    test_giving_up(); puts( "giving up" );
    test_server_waits(); puts( "waits in the server" );
    test_stopped(); puts( "stopped threads" );
    test_reuse(); puts( "reuse" );
    test_process( argv[0] ); puts( "second process" );
    test_killed_process( argv[0] ); puts( "killed process" );
    test_stress();
    puts( failures ? "sync FAILED" : "sync ok" );
    return !!failures;
}
