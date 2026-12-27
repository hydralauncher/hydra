/* Wine must name an unhandled exception in its normal log before the program's own crash filter runs,
 * and stay silent about exceptions that the program handles.
 * unhandled.exe call|read|overflow|lock|handled: the filter ends the program with 7. In "handled" the program has
 * the filter too, but handles its exceptions itself. "lock" crashes while another thread holds the loader lock. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static void (* volatile missing)( int );
static char * volatile bad = (char *)16;

static LONG WINAPI filter( EXCEPTION_POINTERS *ptrs )
{
    printf( "filter: %08lx\n", ptrs->ExceptionRecord->ExceptionCode ); fflush( stdout );
    TerminateProcess( GetCurrentProcess(), 7 );
    return EXCEPTION_EXECUTE_HANDLER;
}

static LONG WINAPI skip( EXCEPTION_POINTERS *ptrs )
{
    return ptrs->ExceptionRecord->ExceptionCode == 0xe0000001 ? EXCEPTION_CONTINUE_EXECUTION : EXCEPTION_CONTINUE_SEARCH;
}

static __attribute__((noinline)) int deep( int n ) { volatile char room[4000]; room[n % 4000] = 1; return deep( n + 1 ) + room[n % 4000]; }

static HANDLE ready;
static DWORD WINAPI holder( void *arg )
{
    LONG (WINAPI *lock)( ULONG, ULONG *, ULONG_PTR * ) = (void *)GetProcAddress( GetModuleHandleA( "ntdll" ), "LdrLockLoaderLock" );
    ULONG_PTR cookie; ULONG result;
    lock( 0, &result, &cookie ); SetEvent( ready ); Sleep( INFINITE );
    return 0;
}

static DWORD WINAPI worker( void *arg )
{
    const char *what = arg;

    if (!strcmp( what, "read" )) return *bad;
    if (!strcmp( what, "overflow" )) return deep( 0 );
    missing( 1 );
    return 0;
}

int main( int argc, char **argv )
{
    char *what = argc > 1 ? argv[1] : "call";

    SetUnhandledExceptionFilter( filter );
    if (!strcmp( what, "handled" ))
    {
        AddVectoredExceptionHandler( 1, skip );
        for (int i = 0; i < 10; i++) RaiseException( 0xe0000001, 0, 0, NULL );
        printf( "handled\n" );
        return 7;
    }
    if (!strcmp( what, "lock" ))
    {
        ready = CreateEventA( NULL, FALSE, FALSE, NULL );
        CreateThread( NULL, 0, holder, NULL, 0, NULL );
        WaitForSingleObject( ready, INFINITE );
        missing( 1 ); /* here, a new thread would wait for the lock */
    }
    WaitForSingleObject( CreateThread( NULL, 0, worker, what, 0, NULL ), INFINITE );
    printf( "no crash\n" );
    return 1;
}
