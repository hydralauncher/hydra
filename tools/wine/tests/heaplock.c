/* Threads that load DLLs beside threads that make the process heap grow. The translator hears of both: of the new memory
 * while the heap is locked, and of the DLL. If it used the heap for the second, the two would wait for each other. Java
 * 21 hung like that in about 1 of 100 starts. The heap serves sizes that are often asked for without its lock, so this
 * takes short processes, and paths of many lengths. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>

static char dir[MAX_PATH];

static void path_of( char *path, int i )
{
    int n = sprintf( path, "%s\\", dir );
    memset( path + n, 'a', 4 + i * 8 );
    strcpy( path + n + 4 + i * 8, ".dll" );
}

static DWORD WINAPI grower( void *arg )
{
    HANDLE heap = GetProcessHeap();
    void *blocks[64];
    int i;

    for (;;)
    {
        for (i = 0; i < 64; i++) blocks[i] = HeapAlloc( heap, 0, 60000 + i * 4096 );
        for (i = 63; i >= 0; i--) HeapFree( heap, 0, blocks[i] );
    }
}

static int child(void)
{
    char path[MAX_PATH];
    int i, round;

    for (i = 0; i < 2; i++) CreateThread( NULL, 0, grower, NULL, 0, NULL );
    for (round = 0; round < 8; round++) for (i = 0; i < 12; i++)
    {
        HMODULE module;
        path_of( path, i );
        if (!(module = LoadLibraryA( path ))) TerminateProcess( GetCurrentProcess(), 2 );
        FreeLibrary( module );
    }
    TerminateProcess( GetCurrentProcess(), 0 );
    return 0;
}

int main( int argc, char **argv )
{
    int count = argc > 1 ? atoi( argv[1] ) : 60, i, bad = 0;
    char path[MAX_PATH], self[MAX_PATH], line[2 * MAX_PATH];

    setvbuf( stdout, NULL, _IONBF, 0 );
    if (argc > 2) { strcpy( dir, argv[2] ); return child(); }

    GetTempPathA( MAX_PATH, path );
    sprintf( dir, "%shl%lu", path, GetCurrentProcessId() );
    CreateDirectoryA( dir, NULL );
    GetSystemDirectoryA( self, MAX_PATH ); strcat( self, "\\version.dll" );
    for (i = 0; i < 12; i++) { path_of( path, i ); if (!CopyFileA( self, path, FALSE )) { printf( "FAIL: copy %lu\n", GetLastError() ); return 1; } }
    GetModuleFileNameA( NULL, self, MAX_PATH );
    sprintf( line, "\"%s\" 0 \"%s\"", self, dir );
    for (i = 0; i < count; i++)
    {
        STARTUPINFOA si = { sizeof(si) };
        PROCESS_INFORMATION pi;
        DWORD code = 0;

        if (!CreateProcessA( NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi )) { printf( "FAIL: start %lu\n", GetLastError() ); return 1; }
        if (WaitForSingleObject( pi.hProcess, 20000 )) { printf( "FAIL: process %d hangs\n", i ); bad = 1; }
        else if (GetExitCodeProcess( pi.hProcess, &code ) && code) { printf( "FAIL: process %d ends with %lx\n", i, code ); bad = 1; }
        TerminateProcess( pi.hProcess, 1 ); WaitForSingleObject( pi.hProcess, 5000 );
        if (bad) break;
    }
    for (i = 0; i < 12; i++) { path_of( path, i ); DeleteFileA( path ); }
    RemoveDirectoryA( dir );
    if (!bad) printf( "ok: %d processes\nresult: PASSED\n", count );
    return bad;
}
