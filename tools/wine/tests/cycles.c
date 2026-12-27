/* The processor time of threads and processes, in cycles: it grows while they run and stands still while they don't. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef LONG (WINAPI *query_thread)( HANDLE, int, void *, ULONG, ULONG * );
typedef struct { ULONG64 accumulated, current; } cycle_info;

static LARGE_INTEGER freq;
static ULONG64 rate;  /* cycles per ms */
static volatile LONG run = 1;

static ULONG64 now( void ) { LARGE_INTEGER t; QueryPerformanceCounter( &t ); return t.QuadPart * 1000000 / freq.QuadPart; }
static void spin( DWORD ms ) { ULONG64 end = now() + ms * 1000; while (now() < end); }
static ULONG64 of( HANDLE thread ) { ULONG64 v = ~0ull; return QueryThreadCycleTime( thread, &v ) ? v : ~0ull; }
static ULONG64 of_process( HANDLE process ) { ULONG64 v = ~0ull; return QueryProcessCycleTime( process, &v ) ? v : ~0ull; }

static DWORD WINAPI busy( void *arg ) { while (run) spin( 1 ); return 0; }
static DWORD WINAPI idle( void *arg ) { Sleep( 100000 ); return 0; }
static DWORD WINAPI poll( void *arg )  /* the main thread, from another one */
{
    ULONG64 last = 0, t;
    for (int i = 0; i < 20000; i++) { t = of( arg ); if (t == ~0ull || t < last) return 1; last = t; }
    return 0;
}

static int bad;
static void check( int ok, const char *what, ULONG64 a, ULONG64 b )
{
    printf( "%s %s: %llu, %llu\n", ok ? "ok  " : "FAIL", what, a, b );
    bad |= !ok;
}

int main( int argc, char **argv )
{
    char self[MAX_PATH], line[MAX_PATH + 20];
    STARTUPINFOA si = { sizeof(si) };
    PROCESS_INFORMATION pi;
    HANDLE thread, own, other;
    ULONG64 a, b, c, start;
    ULONG64 times[256];
    ULONG size;
    FILETIME create, end, kernel, user;
    DWORD code;
    cycle_info info[2];
    query_thread query = (query_thread)GetProcAddress( GetModuleHandleA( "ntdll" ), "NtQueryInformationThread" );

    QueryPerformanceFrequency( &freq );
    if (argc > 1) { spin( 400 ); Sleep( 800 ); return 0; }

    a = of( GetCurrentThread() ); start = now(); spin( 200 ); b = of( GetCurrentThread() ); start = now() - start;
    rate = (b - a) * 1000 / start;
    check( rate > 300000 && rate < 6000000, "cycles per ms while running", rate, (b - a) );
    a = of( GetCurrentThread() ); Sleep( 300 ); b = of( GetCurrentThread() );
    check( b - a < 10 * rate, "asleep for 300 ms", b - a, rate );
#if defined(__x86_64__) || defined(__i386__)
    start = now(); a = __rdtsc(); spin( 50 ); a = (__rdtsc() - a) * 1000 / (now() - start);
    check( rate < a + a / 10 && rate > a / 4, "as fast as rdtsc", rate, a );
#endif

    /* the own thread by its real handle, by turns */
    DuplicateHandle( GetCurrentProcess(), GetCurrentThread(), GetCurrentProcess(), &own, 0, FALSE, DUPLICATE_SAME_ACCESS );
    for (int i = c = 0, b = 0; i < 2000; i++) { a = of( i % 2 ? own : GetCurrentThread() ); c += a < b; b = a; }
    check( !c, "times that it went backwards", c, 2000 );

    /* another thread */
    thread = CreateThread( NULL, 0, busy, NULL, 0, NULL ); Sleep( 50 );
    a = of( thread ); Sleep( 200 ); b = of( thread );
    check( b - a > 50 * rate && b - a < 400 * rate, "another thread that runs for 200 ms", b - a, 200 * rate );
    run = 0; WaitForSingleObject( thread, INFINITE ); a = of( thread ); Sleep( 50 );
    check( a >= b && a != ~0ull && of( thread ) == a, "after it ended", a, b );
    GetThreadTimes( thread, &create, &end, &kernel, &user );
    c = ((ULONG64)user.dwHighDateTime << 32 | user.dwLowDateTime) + ((ULONG64)kernel.dwHighDateTime << 32 | kernel.dwLowDateTime);
    check( c > 1000000 && c < 6000000, "its GetThreadTimes in 100 ns", c, 2500000 );
    CloseHandle( thread );
    thread = CreateThread( NULL, 0, idle, NULL, 0, NULL ); Sleep( 50 ); a = of( thread ); Sleep( 200 ); b = of( thread );
    check( a != ~0ull && b - a < 5 * rate, "another thread that sleeps", b - a, a );
    TerminateThread( thread, 0 ); CloseHandle( thread );
    thread = CreateThread( NULL, 0, poll, own, 0, NULL ); start = now();
    while (WaitForSingleObject( thread, 1 )) ;
    start = now() - start; GetExitCodeThread( thread, &code );
    check( !code, "20000 questions from another thread, ns each", start * 1000 / 20000, code );
    start = now(); for (int i = 0; i < 20000; i++) of( GetCurrentThread() ); start = now() - start;
    printf( "ok   a question about the own thread takes %llu ns\n", start * 1000 / 20000 );

    /* another process and its thread */
    GetModuleFileNameA( NULL, self, sizeof(self) ); sprintf( line, "\"%s\" child", self );
    CreateProcessA( self, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi ); Sleep( 900 );
    a = of( pi.hThread ); b = of_process( pi.hProcess );
    check( a > 100 * rate && a != ~0ull && b >= a - rate && b != ~0ull, "a thread of another process, and the process", a, b );
    WaitForSingleObject( pi.hProcess, INFINITE );
    check( of( pi.hThread ) >= a && of( pi.hThread ) != ~0ull, "the thread after its process ended", of( pi.hThread ), a );
    check( of_process( pi.hProcess ) >= b && of_process( pi.hProcess ) != ~0ull, "the process after it ended", of_process( pi.hProcess ), b );
    a = of_process( GetCurrentProcess() );
    check( a > of( GetCurrentThread() ) && a != ~0ull, "the own process", a, of( GetCurrentThread() ) );

    /* what is refused */
    other = OpenThread( SYNCHRONIZE, FALSE, GetCurrentThreadId() );
    SetLastError( 0 ); a = of( other ); check( a == ~0ull && GetLastError() == ERROR_ACCESS_DENIED, "no right to ask", GetLastError(), ERROR_ACCESS_DENIED );
    CloseHandle( other );
    other = OpenThread( THREAD_QUERY_LIMITED_INFORMATION, FALSE, GetCurrentThreadId() );
    a = of( other ); check( a != ~0ull, "the least right", a, 0 ); CloseHandle( other );
    SetLastError( 0 ); a = of( (HANDLE)0xdeadbee0 ); check( a == ~0ull && GetLastError() == ERROR_INVALID_HANDLE, "no handle", GetLastError(), ERROR_INVALID_HANDLE );
    SetLastError( 0 ); a = of( GetCurrentProcess() ); check( a == ~0ull && GetLastError() == ERROR_INVALID_HANDLE, "a process", GetLastError(), ERROR_INVALID_HANDLE );
    check( query( GetCurrentThread(), 23, info, 8, &size ) == 0xc0000004, "a buffer that is too small", 8, 0 );
    check( query( GetCurrentThread(), 23, info, 32, &size ) == 0xc0000004, "a buffer that is too large", 32, 0 );
    size = 0; check( !query( GetCurrentThread(), 23, info, 16, &size ) && size == 16, "the right size", size, 16 );

    /* the time that processors had nothing to do */
    size = sizeof(times); memset( times, 0, sizeof(times) );
    a = QueryIdleProcessorCycleTime( &size, times ); for (ULONG i = b = 0; i < size / 8; i++) b += times[i];
    Sleep( 300 ); QueryIdleProcessorCycleTime( &size, times ); for (ULONG i = c = 0; i < size / 8; i++) c += times[i];
    check( a && b && c >= b && c - b <= 400 * rate * (size / 8), "idle processors", c - b, size / 8 );
    return bad;
}
