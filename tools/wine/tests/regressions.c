/* Bugs of Wine that patches from Proton-GE fix, each on its own.
 * regressions.exe [alert] [job] [windows] [paint] [heap] [srw] [masks]: default all */
#include <winsock2.h>
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static volatile LONG stop;

/* a wake that races the timeout of WaitOnAddress must not end the thread's next wait */
static LONG value;
static DWORD WINAPI waker( void *arg ) { while (!stop) WakeByAddressSingle( &value ); return 0; }

static int alert( void )
{
    LONG (WINAPI *wait)( void *, const LARGE_INTEGER * ) = (void *)GetProcAddress( GetModuleHandleA( "ntdll" ), "NtWaitForAlertByThreadId" );
    LARGE_INTEGER ms = { .QuadPart = -10000 };
    int stale = 0, woken = 0, rounds = 0;
    LONG same = 0;
    DWORD start = GetTickCount();
    HANDLE thread;

    stop = 0;
    thread = CreateThread( NULL, 0, waker, NULL, 0, NULL );
    for (; GetTickCount() - start < 4000; rounds++)
    {
        for (int i = 0; i < 20; i++) woken += WaitOnAddress( &value, &same, sizeof(value), 0 );
        if (wait( NULL, &ms ) == 0x101 /* STATUS_ALERTED */) stale++;
    }
    stop = 1; WaitForSingleObject( thread, INFINITE );
    printf( "alert: %d rounds, %d wakes, %d of them left for the next wait\n", rounds, woken, stale );
    return stale || !woken;
}

/* a process that closes the last handle of the job that kills it */
static int in_job( void )
{
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION info = { 0 };
    HANDLE job = CreateJobObjectA( NULL, NULL );

    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if (!SetInformationJobObject( job, JobObjectExtendedLimitInformation, &info, sizeof(info) )) return 3;
    if (!AssignProcessToJobObject( job, GetCurrentProcess() )) return 4;
    for (int i = 0; i < 500; i++) CreateEventA( NULL, FALSE, FALSE, NULL ); /* a table that is worth freeing */
    CloseHandle( job );
    return 5; /* it should not get here */
}

static int job( void )
{
    char name[MAX_PATH], line[MAX_PATH + 16];
    int bad = 0;

    GetModuleFileNameA( NULL, name, sizeof(name) );
    sprintf( line, "\"%s\" in-job", name );
    for (int i = 0; i < 20; i++)
    {
        STARTUPINFOA si = { sizeof(si) };
        PROCESS_INFORMATION pi;
        DWORD code = 99;

        if (!CreateProcessA( name, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi )) { bad++; break; }
        if (WaitForSingleObject( pi.hProcess, 20000 )) bad++;
        GetExitCodeProcess( pi.hProcess, &code );
        if (code) { printf( "job: exit code %lu\n", code ); bad++; }
        CloseHandle( pi.hProcess ); CloseHandle( pi.hThread );
    }
    printf( "job: 20 processes ended by their own job, %d wrong\n", bad );
    return bad != 0;
}

/* a window that is being created or destroyed has no siblings */
static HWND other;
static int asked;
static LRESULT CALLBACK proc( HWND hwnd, UINT msg, WPARAM wp, LPARAM lp )
{
    if (msg == WM_NCCREATE || msg == WM_NCDESTROY)
    {
        FindWindowExA( NULL, hwnd, "regressions", NULL );
        GetWindow( hwnd, GW_HWNDNEXT ); GetWindow( hwnd, GW_HWNDLAST );
        if (other) SetWindowPos( other, hwnd, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE );
        asked++;
    }
    return DefWindowProcA( hwnd, msg, wp, lp );
}
static BOOL CALLBACK find_other( HWND hwnd, LPARAM found ) { if (hwnd == other) *(int *)found = 1; return TRUE; }

static int windows( void )
{
    WNDCLASSA cls = { .lpfnWndProc = proc, .hInstance = GetModuleHandleA( NULL ), .lpszClassName = "regressions" };
    int found = 0;
    HWND hwnd;

    other = NULL;
    RegisterClassA( &cls );
    other = CreateWindowA( "regressions", "", WS_POPUP, 0, 0, 10, 10, NULL, NULL, NULL, NULL );
    for (int i = 0; i < 50; i++)
    {
        hwnd = CreateWindowA( "regressions", "", WS_POPUP, 0, 0, 10, 10, NULL, NULL, NULL, NULL );
        DestroyWindow( hwnd );
    }
    EnumWindows( find_other, (LPARAM)&found );
    DestroyWindow( other );
    printf( "windows: asked %d times, the other window is %s\n", asked, found ? "still listed" : "lost" );
    return !found || asked < 100;
}

/* a child window whose thread is busy must not hold up the program that draws its parent */
static HWND parent;
static HANDLE created;
static DWORD WINAPI busy( void *arg )
{
    HWND child = CreateWindowA( "regressions", "", WS_CHILD | WS_VISIBLE | WS_BORDER, 0, 0, 50, 50, parent, NULL, NULL, NULL );
    MSG msg;

    while (PeekMessageA( &msg, NULL, 0, 0, PM_REMOVE )) DispatchMessageA( &msg );
    SetEvent( created );
    Sleep( 6000 );
    DestroyWindow( child );
    return 0;
}

static int paint( void )
{
    WNDCLASSA cls = { .lpfnWndProc = DefWindowProcA, .hInstance = GetModuleHandleA( NULL ), .hbrBackground = (HBRUSH)(COLOR_WINDOW + 1), .lpszClassName = "regressions" };
    DWORD start, took;
    HANDLE thread;
    MSG msg;

    UnregisterClassA( "regressions", cls.hInstance );
    RegisterClassA( &cls );
    parent = CreateWindowA( "regressions", "", WS_POPUP | WS_VISIBLE, 0, 0, 100, 100, NULL, NULL, NULL, NULL );
    created = CreateEventA( NULL, TRUE, FALSE, NULL );
    thread = CreateThread( NULL, 0, busy, NULL, 0, NULL );
    while (MsgWaitForMultipleObjects( 1, &created, FALSE, INFINITE, QS_ALLINPUT ) == 1)
        while (PeekMessageA( &msg, NULL, 0, 0, PM_REMOVE )) DispatchMessageA( &msg );
    start = GetTickCount();
    RedrawWindow( parent, NULL, NULL, RDW_INVALIDATE | RDW_FRAME | RDW_ERASE | RDW_ERASENOW | RDW_ALLCHILDREN );
    took = GetTickCount() - start;
    while (MsgWaitForMultipleObjects( 1, &thread, FALSE, INFINITE, QS_ALLINPUT ) == 1)
        while (PeekMessageA( &msg, NULL, 0, 0, PM_REMOVE )) DispatchMessageA( &msg );
    DestroyWindow( parent );
    printf( "paint: %lu ms with a child window whose thread sleeps for 6000\n", took );
    return took > 2500;
}

/* one block in use must not keep the rest of its group from being used again */
static SIZE_T committed( void )
{
    MEMORY_BASIC_INFORMATION info;
    SIZE_T total = 0;
    for (BYTE *p = NULL; VirtualQuery( p, &info, sizeof(info) ); p = (BYTE *)info.BaseAddress + info.RegionSize)
        if (info.State == MEM_COMMIT && info.Type == MEM_PRIVATE) total += info.RegionSize;
    return total;
}

static void *volatile slots[1024];
static volatile LONG damaged;
static DWORD WINAPI heap_user( void *arg )
{
    unsigned int seed = (UINT_PTR)arg * 7919 + 1;
    while (!stop)
    {
        unsigned int size, *p, *old;
        seed = seed * 1664525 + 1013904223;
        size = 16 + (seed >> 8) % 200;
        if (!(p = malloc( size ))) { InterlockedIncrement( &damaged ); continue; }
        p[0] = size; memset( p + 1, size, size - 4 );
        /* most blocks are freed by another thread */
        if (!(old = InterlockedExchangePointer( &slots[(seed >> 20) % 1024], p ))) continue;
        for (unsigned int i = 4; i < old[0] && i < 216; i++) if (((BYTE *)old)[i] != (BYTE)old[0]) { InterlockedIncrement( &damaged ); break; }
        free( old );
    }
    return 0;
}

static int heap( void )
{
    static void *blocks[6400];
    HANDLE threads[8];
    SIZE_T before = 0, grown;

    for (int round = 0; round < 60; round++)
    {
        for (int i = 0; i < 6400; i++) blocks[i] = malloc( 64 );
        for (int i = 0; i < 6400; i++) if (i % 32) free( blocks[i] ); /* 200 of them stay */
        if (round == 9) before = committed();
    }
    grown = committed() - before;
    stop = 0;
    for (int i = 0; i < 8; i++) threads[i] = CreateThread( NULL, 0, heap_user, (void *)(UINT_PTR)i, 0, NULL );
    Sleep( 5000 ); stop = 1;
    WaitForMultipleObjects( 8, threads, TRUE, INFINITE );
    printf( "heap: %Iu KB more after 50 rounds that keep 800 KB, %ld damaged blocks with 8 threads\n", grown >> 10, damaged );
    return damaged || grown > 8 << 20;
}

/* readers must still wake a writer */
static SRWLOCK lock = SRWLOCK_INIT;
static volatile LONG readers, writers, wrong, writes;
static DWORD WINAPI reader( void *arg )
{
    while (!stop)
    {
        AcquireSRWLockShared( &lock ); InterlockedIncrement( &readers );
        if (writers) wrong = 1;
        InterlockedDecrement( &readers ); ReleaseSRWLockShared( &lock );
    }
    return 0;
}
static DWORD WINAPI writer( void *arg )
{
    for (int i = 0; i < 20000; i++)
    {
        AcquireSRWLockExclusive( &lock ); writers = 1;
        if (readers) wrong = 1;
        writes++; writers = 0; ReleaseSRWLockExclusive( &lock );
    }
    return 0;
}

static int srw( void )
{
    HANDLE r[4], w[4];
    DWORD late;

    stop = 0;
    for (int i = 0; i < 4; i++) { r[i] = CreateThread( NULL, 0, reader, NULL, 0, NULL ); w[i] = CreateThread( NULL, 0, writer, NULL, 0, NULL ); }
    late = WaitForMultipleObjects( 4, w, TRUE, 40000 );
    stop = 1; WaitForMultipleObjects( 4, r, TRUE, 5000 );
    printf( "srw: %ld of 80000 writes, %s\n", writes, late ? "a writer never woke" : wrong ? "together with readers" : "never with a reader" );
    return late || wrong || writes != 80000;
}

/* a thread that is killed inside a unix call must not block the signals of the others: they could not be suspended */
static volatile LONG kills_ready, turns;
static DWORD WINAPI unix_calls( void *arg ) { char name[256]; for (kills_ready = 1; ; ) gethostname( name, sizeof(name) ); return 0; }
static DWORD WINAPI spin( void *arg ) { while (!stop) turns++; return 0; }

static int masks( void )
{
    int bad = 0, i;
    HANDLE spinner;
    WSADATA wsa;

    WSAStartup( MAKEWORD(2, 2), &wsa );
    stop = 0;
    spinner = CreateThread( NULL, 0, spin, NULL, 0, NULL );
    for (i = 0; i < 100 && bad < 3; i++)
    {
        HANDLE victim;
        LONG before;

        kills_ready = 0;
        victim = CreateThread( NULL, 0, unix_calls, NULL, 0, NULL );
        while (!kills_ready) Sleep( 0 );
        Sleep( i % 3 );
        TerminateThread( victim, 0 );
        WaitForSingleObject( victim, INFINITE );
        CloseHandle( victim );

        SuspendThread( spinner );
        Sleep( 20 );
        before = turns;
        Sleep( 10 );
        if (turns != before) bad++;
        ResumeThread( spinner );
    }
    stop = 1;
    if (!bad) WaitForSingleObject( spinner, 5000 );
    printf( "masks: %d threads killed in a unix call, %d times another one could not be suspended\n", i, bad );
    fflush( stdout );
    return bad;
}

int main( int argc, char **argv )
{
    static const struct { const char *name; int (*run)( void ); } parts[] = { { "alert", alert }, { "job", job }, { "windows", windows }, { "paint", paint }, { "heap", heap }, { "srw", srw }, { "masks", masks } };
    int bad = 0;

    if (argc > 1 && !strcmp( argv[1], "in-job" )) return in_job();
    for (int i = 0; i < 7; i++)
    {
        int wanted = argc < 2;
        for (int k = 1; k < argc; k++) wanted |= !strcmp( argv[k], parts[i].name );
        if (wanted && parts[i].run()) { printf( "FAIL %s\n", parts[i].name ); bad++; }
        fflush( stdout );
    }
    return bad;
}
