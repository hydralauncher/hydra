/* tsoinside: the memory ordering of x86 must hold in code that native code calls back into, and after long native
 * work. A writer stores to a, then to b, on two cache lines; a reader that sees the new b must see the new a. Unlike
 * the runtime's ordering test, each round runs INSIDE the callback: a window procedure, an APC, an exception handler,
 * a window enumeration, a fiber, and directly after a unix call that copies megabytes.
 * Usage: tsoinside.exe [seconds per case]. Exit 1 when a case saw a wrong order or did too few rounds.
 * FEX_TSOENABLED=0 is the check that the test can fail at all. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>

#define SLOTS 256
struct line { volatile LONG v; LONG pad[63]; };
static struct line a[SLOTS], b[SLOTS];
static volatile LONG ready[2], stop, bad, rounds;
static __thread int me;
static __thread LONG n;
static __thread HWND wnd;
static __thread void *fiber_main, *fiber_other;
static __thread HANDLE file;
static char big[4 << 20];

static void round_inside(void)
{
    int i;
    n++;
    InterlockedExchange( &ready[me], n );
    while (ready[!me] < n) if (stop) return;
    if (!me) for (i = 0; i < SLOTS; i++) { a[i].v = n; b[i].v = n; }
    else for (i = SLOTS - 1; i >= 0; i--)
    {
        LONG y = b[i].v, x = a[i].v;
        if (y == n && x != n) InterlockedIncrement( &bad );
    }
    if (!me) rounds = n;
}

static LRESULT CALLBACK wndproc( HWND w, UINT m, WPARAM wp, LPARAM lp )
{
    if (m == WM_USER) { round_inside(); return 0; }
    return DefWindowProcA( w, m, wp, lp );
}
static void CALLBACK apc( ULONG_PTR p ) { round_inside(); }
static LONG CALLBACK handler( EXCEPTION_POINTERS *e )
{
    if (e->ExceptionRecord->ExceptionCode != 0xe0001234) return EXCEPTION_CONTINUE_SEARCH;
    round_inside();
    return EXCEPTION_CONTINUE_EXECUTION;
}
static BOOL CALLBACK enum_proc( HWND w, LPARAM p ) { round_inside(); return FALSE; }
static void CALLBACK fiber( void *arg ) { for (;;) { round_inside(); SwitchToFiber( fiber_main ); } }

static void make_window(void) { if (!wnd) wnd = CreateWindowA( "tsoinside", "", 0, 0, 0, 1, 1, HWND_MESSAGE, NULL, NULL, NULL ); }
static void direct(void) { round_inside(); }
static void in_wndproc(void) { make_window(); SendMessageA( wnd, WM_USER, 0, 0 ); }
static void in_apc(void) { QueueUserAPC( apc, GetCurrentThread(), 0 ); SleepEx( 0, TRUE ); }
static void in_handler(void) { RaiseException( 0xe0001234, 0, 0, NULL ); }
static __thread HWND top;
static void in_enum(void)
{
    if (!top) top = CreateWindowA( "tsoinside", "", WS_POPUP, 0, 0, 1, 1, NULL, NULL, NULL, NULL );
    EnumThreadWindows( GetCurrentThreadId(), enum_proc, 0 );
}
static void in_fiber(void)
{
    if (!fiber_main) { fiber_main = ConvertThreadToFiber( NULL ); fiber_other = CreateFiber( 0, fiber, NULL ); }
    SwitchToFiber( fiber_other );
}
static void after_copy(void)
{
    DWORD done; char name[MAX_PATH], dir[MAX_PATH];
    if (!file)
    {
        GetTempPathA( sizeof(dir), dir ); GetTempFileNameA( dir, "tso", 0, name );
        file = CreateFileA( name, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_FLAG_DELETE_ON_CLOSE, NULL );
    }
    SetFilePointer( file, 0, NULL, FILE_BEGIN );
    WriteFile( file, big, sizeof(big), &done, NULL );
    round_inside();
}

static void (*volatile how)(void);
static DWORD WINAPI run( void *arg )
{
    me = (int)(INT_PTR)arg; n = 0; wnd = NULL; top = NULL; fiber_main = NULL; file = NULL;
    while (!stop) how();
    if (file) CloseHandle( file );
    return 0;
}

int main( int argc, char **argv )
{
    static const struct { const char *name; void (*func)(void); } cases[] =
    {
        { "direct", direct }, { "in a window procedure", in_wndproc }, { "in an APC", in_apc },
        { "in an exception handler", in_handler }, { "in a window enumeration", in_enum }, { "in a fiber", in_fiber },
        { "after a 4 MB write", after_copy },
    };
    DWORD ms = argc > 1 ? atof( argv[1] ) * 1000 : 1000; int i, failed = 0;
    WNDCLASSA cls = { 0, wndproc, 0, 0, 0, 0, 0, 0, 0, "tsoinside" };
    HANDLE threads[2];
    RegisterClassA( &cls );
    AddVectoredExceptionHandler( 1, handler );
    for (i = 0; i < (int)(sizeof(cases) / sizeof(*cases)); i++)
    {
        how = cases[i].func; stop = bad = rounds = ready[0] = ready[1] = 0;
        memset( a, 0, sizeof(a) ); memset( b, 0, sizeof(b) );
        threads[0] = CreateThread( NULL, 0, run, (void *)0, 0, NULL );
        threads[1] = CreateThread( NULL, 0, run, (void *)1, 0, NULL );
        Sleep( ms );
        stop = 1; WaitForMultipleObjects( 2, threads, TRUE, INFINITE );
        printf( "%-26s %8ld rounds, %ld out of order\n", cases[i].name, rounds, bad ); fflush( stdout );
        failed |= bad || rounds < 10;
    }
    return failed;
}
