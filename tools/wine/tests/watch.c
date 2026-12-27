/* What programs are told about changes in a directory: names, order, folders below, and how soon. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static WCHAR root[MAX_PATH], text[8192];
static char buffer[65536];
static HANDLE dir;
static OVERLAPPED ov;
static int failed;

static const WCHAR *p( const WCHAR *name ) { static WCHAR b[4][MAX_PATH]; static int i; WCHAR *r = b[i++ & 3]; swprintf( r, MAX_PATH, L"%s\\%s", root, name ); return r; }
static void put( const WCHAR *name, DWORD how ) { HANDLE h = CreateFileW( p( name ), GENERIC_WRITE, 7, NULL, how, 0, NULL ); DWORD n; if (how == OPEN_EXISTING) SetFilePointer( h, 0, NULL, FILE_END ); WriteFile( h, "x", 1, &n, NULL ); CloseHandle( h ); }
static BOOL ask( BOOL subtree, DWORD filter ) { ResetEvent( ov.hEvent ); return ReadDirectoryChangesW( dir, buffer, sizeof(buffer), subtree, filter, NULL, &ov, NULL ); }

static void watch( BOOL subtree, DWORD filter )
{
    dir = CreateFileW( root, FILE_LIST_DIRECTORY, 7, NULL, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED, NULL );
    if (!ask( subtree, filter )) { printf( "FAILED: ReadDirectoryChangesW %lu\n", GetLastError() ); exit( 1 ); }
}

/* reads until nothing comes for half a second; the same line twice in a row counts once */
static void check( const char *what, BOOL subtree, DWORD filter, const WCHAR *want )
{
    static const WCHAR *names[] = { L"?", L"+", L"-", L"*", L"<", L">" };
    WCHAR last[300] = L"", line[300]; DWORD n; char *q;

    text[0] = 0;
    while (!WaitForSingleObject( ov.hEvent, 500 ))
    {
        if (!GetOverlappedResult( dir, &ov, &n, FALSE )) { wcscat( text, L"error " ); break; }
        if (!n) wcscat( text, L"overflow " );
        for (q = buffer; n; )
        {
            FILE_NOTIFY_INFORMATION *f = (FILE_NOTIFY_INFORMATION *)q;
            swprintf( line, 300, L"%s%.*s ", names[f->Action], (int)f->FileNameLength / 2, f->FileName );
            if (wcscmp( line, last ) && wcslen( text ) < 7800) wcscat( text, line );
            wcscpy( last, line );
            if (!f->NextEntryOffset) break;
            q += f->NextEntryOffset;
        }
        if (!ask( subtree, filter )) break;
    }
    if (want && wcscmp( text, want )) { failed++; printf( "FAILED: %s: \"%ls\", not \"%ls\"\n", what, text, want ); }
    else printf( "ok: %s\n", what );
    fflush( stdout );
}
static void done(void) { CancelIo( dir ); CloseHandle( dir ); }

int main(void)
{
    const DWORD names = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME, all = names | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE;
    LARGE_INTEGER f, a, b, c; double sum = 0, most = 0; HANDLE h; int i, got, seen[500] = {0}; WCHAR name[40]; DWORD n;

    GetTempPathW( MAX_PATH, root ); swprintf( root + wcslen( root ), 40, L"watch%lu", GetCurrentProcessId() );
    CreateDirectoryW( root, NULL ); ov.hEvent = CreateEventW( NULL, TRUE, FALSE, NULL ); QueryPerformanceFrequency( &f );
    put( L"old", CREATE_NEW ); CreateDirectoryW( p( L"sub" ), NULL );

    QueryPerformanceCounter( &a ); watch( FALSE, all ); QueryPerformanceCounter( &b ); done();
    watch( FALSE, all ); QueryPerformanceCounter( &c );
    printf( "first watch %.1f ms, second %.1f ms\n", (b.QuadPart - a.QuadPart) * 1e3 / f.QuadPart, (c.QuadPart - b.QuadPart) * 1e3 / f.QuadPart );

    put( L"new", CREATE_NEW );                                   check( "new file", FALSE, all, L"+new *new " );
    put( L"new", OPEN_EXISTING );                                check( "write", FALSE, all, L"*new " );
    put( L"old", OPEN_EXISTING );                                check( "write to an older file", FALSE, all, L"*old " );
    MoveFileW( p( L"new" ), p( L"new2" ) );                      check( "rename", FALSE, names, L"<new >new2 " );
    MoveFileW( p( L"new2" ), p( L"new" ) );                      check( "rename back", FALSE, names, L"<new2 >new " );
    DeleteFileW( p( L"new" ) );                                  check( "delete", FALSE, all, L"-new " );
    put( L"new", CREATE_NEW );                                   check( "the same name again", FALSE, all, L"+new *new " );
    put( L"tmp", CREATE_NEW );                                   check( "temporary file", FALSE, all, L"+tmp *tmp " );
    MoveFileExW( p( L"tmp" ), p( L"new" ), MOVEFILE_REPLACE_EXISTING ); check( "replace", FALSE, names, NULL ); printf( "    %ls\n", text );
    CreateDirectoryW( p( L"d" ), NULL );                         check( "new folder", FALSE, names, L"+d " );
    RemoveDirectoryW( p( L"d" ) );                               check( "folder removed", FALSE, names, L"-d " );
    put( L"sub\\deep", CREATE_NEW );                             check( "below, not asked for", FALSE, names, L"" );
    done();

    watch( TRUE, names );
    put( L"sub\\deep2", CREATE_NEW );                            check( "below", TRUE, names, L"+sub\\deep2 " );
    put( L"sub\\deep2", OPEN_EXISTING );                         check( "write, not asked for", TRUE, names, L"" );
    MoveFileW( p( L"sub\\deep2" ), p( L"up" ) );                 check( "move up", TRUE, names, NULL ); printf( "    %ls\n", text );
    put( L"\x00e9\x4e2d", CREATE_NEW );                          check( "other letters", TRUE, names, L"+\x00e9\x4e2d " );
    for (i = 0; i < 500; i++) { swprintf( name, 40, L"sub\\n%d", i ); put( name, CREATE_NEW ); }
    for (got = 0; !WaitForSingleObject( ov.hEvent, 1000 ); ask( TRUE, names ))
    {
        char *q = buffer; if (!GetOverlappedResult( dir, &ov, &n, FALSE ) || !n) { got = -1; break; }
        for (;; q += ((FILE_NOTIFY_INFORMATION *)q)->NextEntryOffset) { FILE_NOTIFY_INFORMATION *e = (FILE_NOTIFY_INFORMATION *)q; if (e->Action == FILE_ACTION_ADDED) { got++; memcpy( name, e->FileName, e->FileNameLength ); name[e->FileNameLength / 2] = 0; seen[_wtoi( name + 5 )]++; } if (!((FILE_NOTIFY_INFORMATION *)q)->NextEntryOffset) break; }
    }
    for (i = 0; i < 500; i++) if (seen[i] != 1) printf( "    file %d told %d times\n", i, seen[i] );
    printf( "%s 500 files at once: %d\n", got == 500 ? "ok:" : (failed++, "FAILED:"), got );
    done();

    h = FindFirstChangeNotificationW( root, FALSE, FILE_NOTIFY_CHANGE_FILE_NAME );
    if (!WaitForSingleObject( h, 300 )) { failed++; puts( "FAILED: FindFirstChangeNotification told of nothing" ); }
    for (i = 0; i < 20; i++)
    {
        swprintf( name, 40, L"t%d", i ); QueryPerformanceCounter( &a ); put( name, CREATE_NEW );
        if (WaitForSingleObject( h, 3000 )) { failed++; puts( "FAILED: FindFirstChangeNotification" ); break; }
        QueryPerformanceCounter( &b ); sum += b.QuadPart - a.QuadPart; if (b.QuadPart - a.QuadPart > most) most = b.QuadPart - a.QuadPart;
        FindNextChangeNotification( h );
        while (!WaitForSingleObject( h, 100 )) FindNextChangeNotification( h );
    }
    if (i) printf( "FindFirstChangeNotification after %.1f ms on average, %.1f at most\n", sum / i * 1e3 / f.QuadPart, most * 1e3 / f.QuadPart );
    FindCloseChangeNotification( h );

    /* many watches, each closed while its question is open */
    for (i = 0; i < 100; i++) { watch( TRUE, all ); put( L"old", OPEN_EXISTING ); done(); }
    puts( "ok: 100 watches closed" );

    { WCHAR cmd[MAX_PATH + 40]; swprintf( cmd, MAX_PATH + 40, L"cmd /c rd /s /q \"%s\"", root ); _wsystem( cmd ); }
    printf( "%d failed\n", failed );
    return failed != 0;
}
