/* A crash in native code during a unix call: the program must get c0000005 as the result and go on,
 * and Wine must say so in its normal log. A bad pointer in a system call gives the same status, silently.
 * nativefault.exe missing|read|quiet|many */
#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef LONG (WINAPI *unix_call)( UINT64 handle, unsigned int code, void *args );
typedef LONG (WINAPI *query)( HANDLE process, void *address, int class, void *buffer, SIZE_T size, SIZE_T *ret );
typedef LONG (WINAPI *create_event)( HANDLE *handle, ACCESS_MASK access, void *attr, int type, BOOLEAN state );

int main( int argc, char **argv )
{
    HMODULE ntdll = GetModuleHandleA( "ntdll" );
    unix_call call = *(unix_call *)GetProcAddress( ntdll, "__wine_unix_call_dispatcher" );
    const char *what = argc > 1 ? argv[1] : "missing";
    void *none[1] = { NULL };
    UINT64 crypt32 = 0;
    LONG status = 0;

    if (!strcmp( what, "quiet" )) /* also through a function of the system library */
    {
        create_event event = (create_event)GetProcAddress( ntdll, "NtCreateEvent" );
        LONG (WINAPI *info)( int, void *, ULONG, ULONG * ) = (void *)GetProcAddress( ntdll, "NtQuerySystemInformation" );

        status = event( (HANDLE *)8, EVENT_ALL_ACCESS, NULL, 0, 0 );
        printf( "event %08lx\n", status );
        status = info( 0, (void *)8, 64, NULL );
    }
    else if (!strcmp( what, "read" ))
    {
        query virtual_query = (query)GetProcAddress( ntdll, "NtQueryVirtualMemory" );

        status = virtual_query( GetCurrentProcess(), LoadLibraryA( "crypt32" ), 1000 /* MemoryWineLoadUnixLib */,
                                &crypt32, sizeof(crypt32), NULL );
        if (status || !crypt32) { printf( "no unix library: %08lx\n", status ); return 2; }
        status = call( crypt32, 2 /* open_cert_store */, (void *)8 );
    }
    else for (int i = 0; i < (strcmp( what, "many" ) ? 1 : 100); i++) status = call( (UINT64)(ULONG_PTR)none, 0, NULL );

    printf( "%s: %08lx, still running\n", what, status );
    return status != (LONG)0xc0000005;
}
