/* Keeps 200 threads alive at once. FEX's statistics had room for 34 on macOS, then the next thread hung. */
#include <stdio.h>
#include <windows.h>

#define COUNT 200

static HANDLE all_run, leave;
static LONG running;

static DWORD WINAPI worker( void *arg )
{
    if (InterlockedIncrement( &running ) == COUNT) SetEvent( all_run );
    WaitForSingleObject( leave, INFINITE );
    return 0;
}

int main(void)
{
    HANDLE threads[COUNT];
    int i, ok;

    all_run = CreateEventA( NULL, TRUE, FALSE, NULL );
    leave = CreateEventA( NULL, TRUE, FALSE, NULL );
    for (i = 0; i < COUNT; i++)
        if (!(threads[i] = CreateThread( NULL, 65536, worker, NULL, 0, NULL ))) return 1;
    ok = WaitForSingleObject( all_run, 20000 ) == WAIT_OBJECT_0;
    printf( "%ld of %d threads run\n", running, COUNT );
    fflush( stdout );
    if (!ok) TerminateProcess( GetCurrentProcess(), 2 );
    SetEvent( leave );
    for (i = 0; i < COUNT; i++)
        if (WaitForSingleObject( threads[i], 20000 )) TerminateProcess( GetCurrentProcess(), 3 );
    puts( "threads ok" );
    return 0;
}
