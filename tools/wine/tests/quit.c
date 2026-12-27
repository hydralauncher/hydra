/* A launcher and its helper, two programs that both own a window: quit.exe <launcher> <helper> starts both and waits for
 * them to end. EpicGamesLauncher and EpicWebHelper belong together, other names don't. Their windows are never shown. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static int window( const char *ready )
{
    MSG msg;

    if (!CreateWindowA( "static", "quit", WS_OVERLAPPEDWINDOW, 0, 0, 100, 100, NULL, NULL, NULL, NULL )) return 9;
    PeekMessageA( &msg, NULL, 0, 0, PM_NOREMOVE );
    SetEvent( OpenEventA( EVENT_MODIFY_STATE, FALSE, ready ) );
    while (GetMessageA( &msg, NULL, 0, 0 ) > 0) DispatchMessageA( &msg );
    return 9;
}

int main( int argc, char **argv )
{
    char dir[MAX_PATH], self[MAX_PATH], path[2][MAX_PATH], line[MAX_PATH + 20];
    static const char *ready[] = { "hydra-ready0", "hydra-ready1" };
    HANDLE process[2], up[2];
    int together, got;

    if (!strcmp( argv[1], "window" )) return window( argv[2] );
    together = !strncmp( argv[1], "Epic", 4 );
    GetModuleFileNameA( NULL, self, sizeof(self) );
    GetTempPathA( sizeof(dir), dir );
    for (int i = 0; i < 2; i++)
    {
        STARTUPINFOA si = { sizeof(si) };
        PROCESS_INFORMATION pi;
        up[i] = CreateEventA( NULL, TRUE, FALSE, ready[i] );
        sprintf( path[i], "%s%s.exe", dir, argv[1 + i] );
        sprintf( line, "\"%s\" window %s", path[i], ready[i] );
        CopyFileA( self, path[i], FALSE );
        if (!CreateProcessA( path[i], line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi )) return 1;
        process[i] = pi.hProcess;
    }
    if (WaitForMultipleObjects( 2, up, TRUE, 20000 )) { printf( "no window\n" ); return 1; }
    printf( "ready\n" ); fflush( stdout );
    got = WaitForSingleObject( process[0], 20000 ) ? 0 : 1;  /* quit.m asks the first one to quit */
    if (!WaitForSingleObject( process[1], 3000 )) got |= 2;
    printf( "%s %s, %s %s%s\n", argv[1], got & 1 ? "ended" : "runs", argv[2], got & 2 ? "ended" : "runs", got == (together ? 3 : 1) ? "" : "  FAIL" );
    for (int i = 0; i < 2; i++) { TerminateProcess( process[i], 1 ); WaitForSingleObject( process[i], 5000 ); DeleteFileA( path[i] ); }
    return got != (together ? 3 : 1);
}
